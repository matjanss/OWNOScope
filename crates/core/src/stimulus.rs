//! The sources a frequency sweep can set: the test generator of `tools/siggen`, a
//! Siglent SDG, a JDS6600 and the computer's sound output.
//!
//! Only the test generator has been tried on hardware. The commands of the two bench
//! generators are from their makers' and users' descriptions of the protocols.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::generator::{self, Generator};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Kind {
    /// The ESP32 running `tools/siggen`.
    #[default]
    TestGenerator,
    Siglent,
    Jds6600,
    /// The computer's sound output.
    Sound,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::TestGenerator, Kind::Siglent, Kind::Jds6600, Kind::Sound];

    pub fn label(self) -> &'static str {
        match self {
            Kind::TestGenerator => "Test generator",
            Kind::Siglent => "Siglent SDG",
            Kind::Jds6600 => "JDS6600",
            Kind::Sound => "Sound output",
        }
    }

    /// What goes in the field for where it is, and how it is connected.
    pub fn port_help(self) -> (&'static str, &'static str) {
        match self {
            Kind::TestGenerator => ("find it", "Its serial port. CH1 of the generator (GPIO25) to the input"),
            Kind::Siglent => (
                "address",
                "Its network address, such as 192.168.1.20, or on Linux its USB device, such as /dev/usbtmc0. \
                 Channel 1 to the input. Not yet tried with one",
            ),
            Kind::Jds6600 => ("serial port", "Its serial port. Channel 1 to the input. Not yet tried with one"),
            Kind::Sound => (
                "default output",
                "A cable from the headphone or line output to the input, both sides alike. On Linux an ALSA \
                 device name may be given. Turn the system's volume to a level the circuit can take",
            ),
        }
    }

    /// The frequencies it can give.
    pub fn range(self, sine: bool) -> (f64, f64) {
        match self {
            // The DAC's sine generator.
            Kind::TestGenerator if sine => (130.0, 100e3),
            Kind::TestGenerator => (5.0, 10e6),
            Kind::Siglent => (5.0, 10e6),
            Kind::Jds6600 => (5.0, 10e6),
            Kind::Sound => (20.0, 20e3),
        }
    }

    /// It always makes a sine.
    pub fn sine_only(self) -> bool {
        self == Kind::Sound
    }

    /// The unit of its level, and the levels it takes.
    pub fn level(self) -> (&'static str, std::ops::RangeInclusive<f64>) {
        match self {
            Kind::Sound => ("% of full", 1.0..=100.0),
            Kind::TestGenerator => ("Vpp", 0.4..=3.3),
            Kind::Siglent | Kind::Jds6600 => ("Vpp", 0.01..=20.0),
        }
    }

    pub fn default_level(self) -> f64 {
        match self {
            Kind::Sound => 50.0,
            Kind::TestGenerator => 3.3,
            Kind::Siglent | Kind::Jds6600 => 2.0,
        }
    }

    /// Seconds from setting a frequency until it surely comes out.
    pub fn settle(self) -> f64 {
        match self {
            Kind::TestGenerator => 0.0,
            Kind::Siglent | Kind::Jds6600 => 0.2,
            Kind::Sound => 0.8,
        }
    }
}

/// A level for the frequencies from `from` hertz on.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Band {
    pub from: f64,
    pub level: f64,
}

/// The level at a frequency: that of the highest band at or below it, else `base`.
pub fn level_at(base: f64, bands: &[Band], hz: f64) -> f64 {
    bands.iter().filter(|b| b.from <= hz).max_by(|a, b| a.from.total_cmp(&b.from)).map_or(base, |b| b.level)
}

/// A source that can be set.
pub trait Stimulus {
    /// Put out `hz` at `level`, in the unit of its kind. Returns the frequency set.
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String>;
    fn off(&mut self) -> Result<(), String>;
}

/// Open the source at `port`, which may be empty where it can be found. With `both`
/// the test generator puts the same on its second output, to try the sweep without
/// anything to test.
pub fn open(kind: Kind, port: &str, both: bool) -> Result<Box<dyn Stimulus>, String> {
    let port = port.trim();
    Ok(match kind {
        Kind::TestGenerator => {
            let path = if port.is_empty() { generator::find_port()? } else { port.to_string() };
            Box::new(TestGenerator { generator: Generator::open(&path)?, both })
        }
        Kind::Siglent => Box::new(Siglent::new(scpi_link(port)?)?),
        Kind::Jds6600 => {
            if port.is_empty() {
                return Err("give the generator's serial port".into());
            }
            let serial = serialport::new(port, 115_200)
                .timeout(Duration::from_millis(50))
                .open()
                .map_err(|e| format!("could not open {port}: {e}"))?;
            Box::new(Jds6600::new(serial)?)
        }
        Kind::Sound => Box::new(Sound::new(port)?),
    })
}

struct TestGenerator<P> {
    generator: Generator<P>,
    both: bool,
}

/// The attenuation of the DAC's sine nearest a level: it halves in four steps.
fn attenuation(level: f64) -> u32 {
    let down = 20.0 * (3.3 / level.max(0.01)).log10();
    ((down / 6.0).round().clamp(0.0, 3.0) as u32) * 6
}

impl<P: Read + Write> Stimulus for TestGenerator<P> {
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String> {
        // A square wave has one level only.
        let command = match sine {
            true => {
                let atten = attenuation(level);
                if self.both {
                    self.generator.command(&format!("sine 2 {hz:.0} atten={atten}"))?;
                }
                format!("sine 1 {hz:.0} atten={atten}")
            }
            // `pair` starts both together; two squares would sit anyhow.
            false if self.both => format!("pair {hz:.0}"),
            false => format!("square 1 {hz:.0}"),
        };
        generator::field(&self.generator.command(&command)?, "hz")
    }

    fn off(&mut self) -> Result<(), String> {
        self.generator.command("off").map(drop)
    }
}

/// How long a bench generator may take to answer.
const ANSWER: Duration = Duration::from_secs(3);

trait Link: Read + Write {}
impl<T: Read + Write> Link for T {}

/// A SCPI connection: the network socket of the generator, or its USB device file.
fn scpi_link(address: &str) -> Result<Box<dyn Link>, String> {
    let address = match address {
        "" if cfg!(target_os = "linux") => "/dev/usbtmc0",
        "" => return Err("give the generator's network address".into()),
        a => a,
    };
    if address.starts_with('/') {
        let file = std::fs::OpenOptions::new().read(true).write(true).open(address);
        return Ok(Box::new(file.map_err(|e| format!("could not open {address}: {e}"))?));
    }
    // 5025 is the port Siglent listens on for plain commands.
    let with_port = if address.contains(':') { address.to_string() } else { format!("{address}:5025") };
    let found = with_port.to_socket_addrs().map_err(|e| format!("{address}: {e}"))?.next();
    let found = found.ok_or_else(|| format!("no such address: {address}"))?;
    let stream = TcpStream::connect_timeout(&found, ANSWER).map_err(|e| format!("could not reach {address}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_millis(100))).map_err(|e| e.to_string())?;
    Ok(Box::new(stream))
}

/// Read until a line is complete.
fn read_line(link: &mut dyn Link) -> Result<String, String> {
    let (start, mut got) = (Instant::now(), Vec::new());
    let mut chunk = [0u8; 512];
    while start.elapsed() < ANSWER {
        match link.read(&mut chunk) {
            Ok(0) => std::thread::sleep(Duration::from_millis(10)),
            Ok(n) => {
                got.extend_from_slice(&chunk[..n]);
                if let Some(end) = got.iter().position(|&b| b == b'\n') {
                    return Ok(String::from_utf8_lossy(&got[..end]).trim().to_string());
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("the generator did not answer".into())
}

struct Siglent<L: ?Sized + Link>(Box<L>);

impl<L: ?Sized + Link> Siglent<L> {
    fn send(&mut self, command: &str) -> Result<(), String>
    where
        L: Sized,
    {
        self.0.write_all(format!("{command}\n").as_bytes()).map_err(|e| format!("generator: {e}"))
    }
}

impl Siglent<Box<dyn Link>> {
    fn new(link: Box<dyn Link>) -> Result<Self, String> {
        let mut me = Siglent(Box::new(link));
        me.send("*IDN?")?;
        let name = read_line(&mut *me.0)?;
        if !name.to_uppercase().contains("SDG") {
            return Err(format!("this is not a Siglent SDG: it says \"{name}\""));
        }
        Ok(me)
    }
}

/// The frequency in an answer to `C1:BSWV?`, such as `...,FRQ,1000HZ,...`.
fn siglent_frequency(answer: &str) -> Result<f64, String> {
    let mut words = answer.split([',', ' ']);
    words
        .find(|w| *w == "FRQ")
        .and_then(|_| words.next())
        .and_then(|v| v.trim_end_matches(['H', 'Z', 'h', 'z']).parse().ok())
        .ok_or_else(|| format!("no frequency in the generator's answer \"{answer}\""))
}

impl Stimulus for Siglent<Box<dyn Link>> {
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String> {
        let wave = if sine { "SINE" } else { "SQUARE" };
        self.send(&format!("C1:BSWV WVTP,{wave},FRQ,{hz},AMP,{level},OFST,0"))?;
        self.send("C1:OUTP ON")?;
        // The answer also says that the commands before it have been taken.
        self.send("C1:BSWV?")?;
        siglent_frequency(&read_line(&mut *self.0)?)
    }

    fn off(&mut self) -> Result<(), String> {
        self.send("C1:OUTP OFF")
    }
}

/// The JDS6600 (and its relatives): lines such as `:w23=100000,0.`, answered by
/// `:ok`.
struct Jds6600<L: Link>(L);

impl<L: Link> Jds6600<L> {
    fn new(link: L) -> Result<Self, String> {
        let mut me = Jds6600(link);
        // Register 0 holds the model.
        let answer = me.exchange(":r00=0.")?;
        if !answer.starts_with(":r00=") {
            return Err(format!("this does not answer like a JDS6600: \"{answer}\""));
        }
        Ok(me)
    }

    fn exchange(&mut self, command: &str) -> Result<String, String> {
        self.0.write_all(format!("{command}\r\n").as_bytes()).map_err(|e| format!("generator: {e}"))?;
        read_line(&mut self.0)
    }

    fn write(&mut self, command: &str) -> Result<(), String> {
        match self.exchange(command)? {
            answer if answer == ":ok" => Ok(()),
            answer => Err(format!("the generator answered \"{answer}\" to \"{command}\"")),
        }
    }
}

impl<L: Link> Stimulus for Jds6600<L> {
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String> {
        // Channel 1: waveform (0 sine, 1 square), amplitude in millivolts, offset
        // (1000 is none), frequency in hundredths of a hertz.
        self.write(&format!(":w21={}.", if sine { 0 } else { 1 }))?;
        self.write(&format!(":w25={:.0}.", level * 1000.0))?;
        self.write(":w27=1000.")?;
        let hundredths = (hz * 100.0).round();
        self.write(&format!(":w23={hundredths:.0},0."))?;
        // Which outputs are on: CH1, and not CH2.
        self.write(":w20=1,0.")?;
        Ok(hundredths / 100.0)
    }

    fn off(&mut self) -> Result<(), String> {
        self.write(":w20=0,0.")
    }
}

/// Samples a second of the sound made.
const SOUND_RATE: u32 = 48_000;
/// Seconds a sound file lasts: longer than any point of a sweep takes.
const SOUND_SECONDS: u32 = 90;

/// Stereo 16-bit samples of a sine, `from` samples into it.
fn sine_samples(hz: f64, percent: f64, from: u64, frames: usize, phase: &mut f64) -> Vec<u8> {
    let peak = 32767.0 * (percent / 100.0).clamp(0.0, 1.0);
    let step = hz / SOUND_RATE as f64;
    let mut out = Vec::with_capacity(frames * 4);
    for i in 0..frames {
        // Soft at the very start, so that nothing clicks.
        let rise = ((from + i as u64) as f64 / 240.0).min(1.0);
        let v = ((std::f64::consts::TAU * *phase).sin() * peak * rise).round() as i16;
        out.extend(v.to_le_bytes());
        out.extend(v.to_le_bytes());
        *phase = (*phase + step).fract();
    }
    out
}

/// A whole sound file of a sine.
fn sine_file(hz: f64, percent: f64, seconds: u32) -> Vec<u8> {
    let frames = (SOUND_RATE * seconds) as usize;
    let data = frames as u32 * 4;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(SOUND_RATE.to_le_bytes());
    out.extend((SOUND_RATE * 4).to_le_bytes());
    out.extend(4u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    out.extend(sine_samples(hz, percent, 0, frames, &mut 0.0));
    out
}

/// The sound output, through the system's own player. On Linux one `aplay` runs and
/// is fed; elsewhere each frequency is a file played by `afplay`, PowerShell or, on
/// FreeBSD, `play` (from `sox`).
struct Sound {
    player: Option<Child>,
    /// Frequency in millihertz and level in thousandths of a percent, for the thread
    /// that feeds `aplay`.
    wanted: Arc<[AtomicU64; 2]>,
    device: String,
}

impl Sound {
    fn new(device: &str) -> Result<Sound, String> {
        Ok(Sound { player: None, wanted: Default::default(), device: device.to_string() })
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.player.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Start `aplay` and a thread that writes it a sine for as long as it runs.
    fn feed(&mut self) -> Result<(), String> {
        let mut command = Command::new("aplay");
        let rate = SOUND_RATE.to_string();
        command.args(["-q", "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", &rate, "--buffer-time=100000"]);
        if !self.device.is_empty() {
            command.args(["-D", &self.device]);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("could not start aplay: {e}"))?;
        // A device that cannot be opened shows at once.
        std::thread::sleep(Duration::from_millis(200));
        if let Ok(Some(status)) = child.try_wait() {
            let mut why = String::new();
            if let Some(mut e) = child.stderr.take() {
                let _ = e.read_to_string(&mut why);
            }
            return Err(format!("aplay ended ({status}): {}", why.trim()));
        }
        let mut pipe = child.stdin.take().ok_or("aplay takes no input")?;
        let wanted = self.wanted.clone();
        std::thread::spawn(move || {
            let (mut phase, mut at) = (0.0, 0);
            loop {
                let [hz, level] = [0, 1].map(|i| wanted[i].load(Ordering::Relaxed) as f64 / 1000.0);
                // Ten milliseconds at a time; the pipe holds the thread back.
                let samples = sine_samples(hz, level, at, 480, &mut phase);
                at += 480;
                if pipe.write_all(&samples).is_err() {
                    break;
                }
            }
        });
        self.player = Some(child);
        Ok(())
    }

    fn play_file(&mut self, hz: f64, percent: f64) -> Result<(), String> {
        self.stop();
        let path = std::env::temp_dir().join(format!("ownoscope-tone-{}.wav", std::process::id()));
        std::fs::write(&path, sine_file(hz, percent, SOUND_SECONDS)).map_err(|e| e.to_string())?;
        let mut command = if cfg!(target_os = "windows") {
            let mut c = Command::new("powershell");
            let script = format!("(New-Object Media.SoundPlayer '{}').PlaySync()", path.display());
            c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
            c
        } else if cfg!(target_os = "freebsd") {
            let mut c = Command::new("play");
            c.arg("-q").arg(&path);
            c
        } else {
            let mut c = Command::new("afplay");
            c.arg(&path);
            c
        };
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        self.player = Some(command.spawn().map_err(|e| format!("could not start the sound player: {e}"))?);
        Ok(())
    }
}

impl Stimulus for Sound {
    fn set(&mut self, hz: f64, _sine: bool, level: f64) -> Result<f64, String> {
        self.wanted[0].store((hz * 1000.0).round() as u64, Ordering::Relaxed);
        self.wanted[1].store((level * 1000.0).round() as u64, Ordering::Relaxed);
        if cfg!(target_os = "linux") {
            if self.player.as_mut().is_none_or(|p| !matches!(p.try_wait(), Ok(None))) {
                self.stop();
                self.feed()?;
            }
        } else {
            self.play_file(hz, level)?;
        }
        Ok(hz)
    }

    fn off(&mut self) -> Result<(), String> {
        self.stop();
        Ok(())
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Keeps what is written and answers each line that asks for it.
    struct Fake {
        sent: Arc<Mutex<Vec<String>>>,
        replies: VecDeque<&'static str>,
        pending: Vec<u8>,
        /// Only lines ending in `?` are answered, as SCPI has it.
        asks: bool,
    }

    impl Fake {
        fn new(replies: &[&'static str], asks: bool) -> (Fake, Arc<Mutex<Vec<String>>>) {
            let sent: Arc<Mutex<Vec<String>>> = Default::default();
            let replies = replies.iter().copied().collect();
            (Fake { sent: sent.clone(), replies, pending: Vec::new(), asks }, sent)
        }
    }

    impl Read for Fake {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.pending.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let n = self.pending.len().min(7).min(buffer.len());
            buffer[..n].copy_from_slice(&self.pending[..n]);
            self.pending.drain(..n);
            Ok(n)
        }
    }

    impl Write for Fake {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            let line = String::from_utf8_lossy(data).into_owned();
            if !self.asks || line.trim_end().ends_with('?') {
                self.pending.extend(self.replies.pop_front().unwrap_or_default().bytes());
            }
            self.sent.lock().unwrap().push(line);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_siglent_is_set_and_asked_what_it_does() {
        let (fake, sent) = Fake::new(
            &[
                "Siglent Technologies,SDG1032X,SDG1XXXX,1.01\n",
                "C1:BSWV WVTP,SINE,FRQ,1000.5HZ,PERI,0.000999S,AMP,2V,OFST,0V\n",
            ],
            true,
        );
        let mut g = Siglent::new(Box::new(fake)).unwrap();
        assert_eq!(g.set(1000.5, true, 2.0).unwrap(), 1000.5);
        g.off().unwrap();
        assert_eq!(
            *sent.lock().unwrap(),
            ["*IDN?\n", "C1:BSWV WVTP,SINE,FRQ,1000.5,AMP,2,OFST,0\n", "C1:OUTP ON\n", "C1:BSWV?\n", "C1:OUTP OFF\n"]
        );
        let (other, _) = Fake::new(&["ACME,Multimeter,1\n"], true);
        assert!(Siglent::new(Box::new(other)).err().unwrap().contains("not a Siglent"));
        assert!(siglent_frequency("C1:BSWV WVTP,DC,OFST,0V").is_err());
    }

    #[test]
    fn a_jds6600_gets_its_registers() {
        let (fake, sent) =
            Fake::new(&[":r00=60.\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n"], false);
        let mut g = Jds6600::new(fake).unwrap();
        assert_eq!(g.set(257.864, false, 1.5).unwrap(), 257.86);
        g.off().unwrap();
        let sent: Vec<String> = sent.lock().unwrap().iter().map(|l| l.trim_end().to_string()).collect();
        assert_eq!(sent, [":r00=0.", ":w21=1.", ":w25=1500.", ":w27=1000.", ":w23=25786,0.", ":w20=1,0.", ":w20=0,0."]);
        let (silent, _) = Fake::new(&["hello\r\n"], false);
        assert!(Jds6600::new(silent).is_err());
    }

    #[test]
    fn the_test_generator_takes_the_nearest_attenuation() {
        assert_eq!([3.3, 2.0, 1.6, 0.9, 0.4, 0.01].map(attenuation), [0, 6, 6, 12, 18, 18]);
    }

    #[test]
    fn levels_follow_their_bands() {
        let bands = [Band { from: 10e3, level: 0.5 }, Band { from: 1e3, level: 1.0 }];
        assert_eq!([100.0, 1e3, 5e3, 10e3, 1e6].map(|hz| level_at(2.0, &bands, hz)), [2.0, 1.0, 1.0, 0.5, 0.5]);
        assert_eq!(level_at(2.0, &[], 1e3), 2.0);
    }

    #[test]
    fn a_sound_file_holds_the_sine_asked_for() {
        let f = sine_file(1000.0, 50.0, 1);
        assert_eq!(f.len(), 44 + 48_000 * 4);
        let left: Vec<i16> = f[44..].chunks(4).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        let top = left.iter().copied().max().unwrap();
        assert!((top as i32 - 16384).abs() < 20, "{top}");
        // Rising through zero once a period, after the soft start.
        let ups = left.windows(2).skip(480).filter(|w| w[0] < 0 && w[1] >= 0).count();
        assert!((988..=990).contains(&ups), "{ups}");
        assert_eq!(left[0], 0);
    }

    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "needs aplay; plays into ALSA's null device, so nothing is heard"]
    fn aplay_is_fed_and_stopped() {
        let mut s = Sound::new("null").unwrap();
        assert_eq!(s.set(440.0, true, 10.0).unwrap(), 440.0);
        std::thread::sleep(Duration::from_millis(300));
        assert!(matches!(s.player.as_mut().unwrap().try_wait(), Ok(None)));
        s.off().unwrap();
        assert!(Sound::new("nosuchdevice").unwrap().set(440.0, true, 1.0).is_err());
    }
}

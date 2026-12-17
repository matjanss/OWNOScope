//! The sources a frequency sweep can set: the test generator of `tools/siggen`, a
//! Siglent SDG, a JDS6600 and the computer's sound output.
//!
//! The generators themselves are in the instrument layer (`generators`); the sound
//! output is here.

use crate::settings::MAX_CHANNELS;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use ownoscope_instruments::generators::jds6600::Jds6600;
use ownoscope_instruments::generators::siggen;
use ownoscope_instruments::generators::siglent::Siglent;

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
            Kind::TestGenerator => "Test generator (ESP32)",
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

/// A source that can be set (the generators are the instrument layer's).
pub use ownoscope_instruments::generators::Source as Stimulus;

/// Open the source at `port`, which may be empty where it can be found. With `both`
/// the test generator puts the same on its second output, to try the sweep without
/// anything to test.
pub fn open(kind: Kind, port: &str, both: bool) -> Result<Box<dyn Stimulus>, String> {
    let port = port.trim();
    Ok(match kind {
        Kind::TestGenerator => Box::new(siggen::Swept { generator: siggen::Generator::open(port)?, both }),
        Kind::Siglent => Box::new(Siglent::open(port)?),
        Kind::Jds6600 => Box::new(Jds6600::open(port)?),
        Kind::Sound => Box::new(Sound::new(port)?),
    })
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
    wanted: Arc<[AtomicU64; MAX_CHANNELS]>,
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

    #[test]
    #[ignore = "needs the test generator (tools/siggen) on its serial port"]
    fn the_test_generator_is_opened_as_a_sweep_s_source() {
        let mut g = open(Kind::TestGenerator, "", true).unwrap();
        assert_eq!(g.set(1000.0, false, 3.3).unwrap(), 1000.0);
        let hz = g.set(2000.0, true, 1.6).unwrap();
        assert!((1000.0..=3000.0).contains(&hz), "{hz}");
        g.off().unwrap();
        assert!(open(Kind::Siglent, "127.0.0.1:1", false).err().unwrap().contains("refused the connection"));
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

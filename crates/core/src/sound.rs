//! The computer's sound input as a signal source: a recording program of the system is
//! started and its samples taken as they come. Left is CH1, right CH2; a sample at
//! full scale reads as 1 V, which says nothing about the voltage at the socket.

pub mod scope;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use ownoscope_instruments::lock::Locked;
use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Samples a second of the recording programs, which are only the way out when the
/// system's sound library cannot be used.
pub const RATE: f64 = 48_000.0;
/// Seconds of sound kept.
const KEPT: f64 = 12.0;

/// Which sound input, and at what rate. Empty: the system's usual one.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Choice {
    pub device: String,
    pub rate: u32,
}

impl Default for Choice {
    fn default() -> Self {
        Choice { device: String::new(), rate: RATE as u32 }
    }
}

impl Choice {
    /// Keep to what the sound library takes.
    pub fn sanitize(&mut self) {
        self.device = self.device.trim().to_string();
        self.rate = if self.rate == 0 { RATE as u32 } else { self.rate.clamp(8_000, 384_000) };
    }
}

/// What has been recorded: the newest samples, and how many there have been in all.
#[derive(Default)]
struct Ring {
    samples: VecDeque<[f32; 2]>,
    total: u64,
}

pub struct Recorder {
    how: How,
    ring: Arc<Mutex<Ring>>,
    rate: f64,
}

/// What does the recording.
enum How {
    /// The system's sound library, any device and rate.
    Library { _stream: cpal::Stream, failed: Arc<Mutex<Option<String>>> },
    /// A program of the system, at 48 kHz.
    Program(Child),
}

/// The programs that can record on this system, with their arguments, the first that
/// starts being used. All write raw 16 bit stereo to their standard output.
fn programs() -> Vec<(&'static str, Vec<String>)> {
    let rate = format!("{RATE:.0}");
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    // Sound comes in pieces, and a capture can only follow a new one: left to itself a
    // recorder hands over about eight a second.
    let sox =
        ["-q", "--buffer", "4096", "-t", "raw", "-b", "16", "-e", "signed-integer", "-L", "-c", "2", "-r", &rate, "-"];
    if cfg!(target_os = "linux") {
        let mut alsa = words(&["-q", "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", &rate]);
        // A piece every 20 ms, with room for ten.
        alsa.extend(words(&["--period-time=20000", "--buffer-time=200000"]));
        // Another input than the system's usual one.
        if let Ok(device) = std::env::var("OWNOSCOPE_SOUND_DEVICE") {
            alsa.extend(["-D".into(), device]);
        }
        vec![("arecord", alsa)]
    } else if cfg!(target_os = "macos") {
        let ffmpeg = words(&[
            "-loglevel",
            "quiet",
            "-f",
            "avfoundation",
            "-i",
            ":0",
            "-f",
            "s16le",
            "-ac",
            "2",
            "-ar",
            &rate,
            "-",
        ]);
        vec![("rec", words(&sox)), ("ffmpeg", ffmpeg)]
    } else if cfg!(target_os = "freebsd") {
        // The sound system is OSS; `sox` reads its devices.
        let device = std::env::var("OWNOSCOPE_SOUND_DEVICE").unwrap_or_else(|_| "/dev/dsp".into());
        let mut oss = words(&["-q", "--buffer", "4096", "-t", "oss", "-r", &rate, "-c", "2", &device]);
        oss.extend(words(&sox[3..]));
        vec![("sox", oss)]
    } else {
        let mut from_default = words(&["-q", "--buffer", "4096", "-t", "waveaudio", "-d"]);
        from_default.extend(words(&sox[3..]));
        vec![("sox", from_default)]
    }
}

impl Recorder {
    /// Record from the input chosen. The system's library is used; where it cannot be and
    /// the usual input at the usual rate is wanted, a recording program of the system.
    pub fn start(choice: &Choice) -> Result<Recorder, String> {
        match Recorder::library(choice) {
            Ok(recorder) => Ok(recorder),
            Err(e) if choice.device.is_empty() && f64::from(choice.rate) == RATE => {
                Recorder::program().map_err(|p| format!("{e}; {p}"))
            }
            Err(e) => Err(e),
        }
    }

    /// Samples a second.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    fn library(choice: &Choice) -> Result<Recorder, String> {
        let device = find_input(&choice.device)?;
        let rate = choice.rate;
        let configs: Vec<_> = device
            .supported_input_configs()
            .map_err(|e| format!("could not open the sound input: {e}"))?
            .filter(|c| (c.min_sample_rate()..=c.max_sample_rate()).contains(&rate))
            .collect();
        // Two channels if there are, in the finest form.
        let formats = [SampleFormat::F32, SampleFormat::I32, SampleFormat::I24, SampleFormat::I16];
        let best = configs
            .iter()
            .filter_map(|c| Some((c, formats.iter().position(|&f| f == c.sample_format())?)))
            .min_by_key(|(c, f)| (c.channels() < 2, c.channels(), *f))
            .map(|(c, _)| c)
            .ok_or_else(|| format!("the sound input does not take {rate} samples a second"))?;
        let config =
            cpal::StreamConfig { channels: best.channels(), sample_rate: rate, buffer_size: cpal::BufferSize::Default };
        let ring = Arc::new(Mutex::new(Ring::default()));
        let failed = Arc::new(Mutex::new(None));
        let most = (KEPT * f64::from(rate)) as usize;
        let built = match best.sample_format() {
            SampleFormat::F32 => listen::<f32>(&device, config, &ring, &failed, most),
            SampleFormat::I32 => listen::<i32>(&device, config, &ring, &failed, most),
            SampleFormat::I24 => listen::<cpal::I24>(&device, config, &ring, &failed, most),
            _ => listen::<i16>(&device, config, &ring, &failed, most),
        };
        let stream = built.map_err(|e| format!("could not open the sound input: {e}"))?;
        stream.play().map_err(|e| format!("could not start the sound input: {e}"))?;
        Ok(Recorder { how: How::Library { _stream: stream, failed }, ring, rate: f64::from(rate) })
    }

    fn program() -> Result<Recorder, String> {
        let mut tried = Vec::new();
        for (program, arguments) in programs() {
            let mut command = Command::new(program);
            command.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
            match command.spawn() {
                Ok(mut child) => {
                    let ring = Arc::new(Mutex::new(Ring::default()));
                    let output = child.stdout.take().ok_or("the recorder has no output")?;
                    let into = ring.clone();
                    thread::spawn(move || take(output, &into));
                    return Ok(Recorder { how: How::Program(child), ring, rate: RATE });
                }
                Err(e) => tried.push(format!("{program}: {e}")),
            }
        }
        Err(format!("no recording program could be started ({})", tried.join("; ")))
    }

    /// Whether the recorder still runs.
    pub fn alive(&mut self) -> bool {
        match &mut self.how {
            How::Program(child) => matches!(child.try_wait(), Ok(None)),
            How::Library { failed, .. } => failed.locked().is_none(),
        }
    }

    /// Why the library's stream stopped, if it did.
    pub fn failure(&self) -> Option<String> {
        match &self.how {
            How::Library { failed, .. } => failed.locked().clone(),
            How::Program(_) => None,
        }
    }

    /// Every sample from number `from` on, and the number after the last: fewer than
    /// asked for (the first come later) when the oldest were let go.
    pub fn since(&self, from: u64) -> (Vec<[f32; 2]>, u64) {
        let ring = self.ring.locked();
        let first = ring.total - ring.samples.len() as u64;
        let skip = from.saturating_sub(first).min(ring.samples.len() as u64) as usize;
        (ring.samples.range(skip..).copied().collect(), ring.total)
    }

    /// The newest `n` samples or all there are, and how many have come in all.
    pub fn newest(&self, n: usize) -> (Vec<[f32; 2]>, u64) {
        let ring = self.ring.locked();
        let from = ring.samples.len().saturating_sub(n);
        (ring.samples.range(from..).copied().collect(), ring.total)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // Lets go of the microphone (the library's stream does that itself).
        if let How::Program(child) = &mut self.how {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// An input to pick: what goes into the box, and what it says about itself.
pub use crate::stimulus::SoundOutput as Device;

/// The inputs there are now. Takes a moment.
pub fn inputs() -> Vec<Device> {
    let Ok(devices) = cpal::default_host().input_devices() else { return Vec::new() };
    devices
        .filter_map(|d| {
            let name = d.description().ok()?.name().to_string();
            Some(Device { key: crate::stimulus::sound::key(&d)?, name })
        })
        .filter(|o| crate::stimulus::sound::listed(&o.key))
        .collect()
}

/// The sample rates the input says it takes. Takes a moment.
pub fn rates(name: &str) -> Vec<u32> {
    let Ok(configs) = find_input(name).and_then(|d| d.supported_input_configs().map_err(|e| e.to_string())) else {
        return Vec::new();
    };
    let configs: Vec<_> = configs.collect();
    crate::stimulus::sound::RATES
        .into_iter()
        .filter(|&r| configs.iter().any(|c| (c.min_sample_rate()..=c.max_sample_rate()).contains(&r)))
        .collect()
}

/// The input of that name, or the system's usual one.
fn find_input(name: &str) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    let name = name.trim();
    if name.is_empty() {
        return host.default_input_device().ok_or_else(|| "no sound input found".into());
    }
    let named = host
        .input_devices()
        .map_err(|e| e.to_string())?
        .find(|d| crate::stimulus::sound::key(d).as_deref() == Some(name));
    // ALSA has other ways to write the same name, such as `hw:1,0`.
    named
        .or_else(|| host.device_by_id(&format!("alsa:{name}").parse().ok()?))
        .ok_or_else(|| format!("no sound input \"{name}\""))
}

/// The stream of one sample format: the first two channels are left and right (one
/// channel is both).
fn listen<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    ring: &Arc<Mutex<Ring>>,
    failed: &Arc<Mutex<Option<String>>>,
    most: usize,
) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let (ring, failed) = (ring.clone(), failed.clone());
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mut ring = ring.locked();
            for frame in data.chunks(channels) {
                let left = f32::from_sample(frame[0]);
                let right = frame.get(1).map_or(left, |&v| f32::from_sample(v));
                ring.samples.push_back([left, right]);
            }
            ring.total += (data.len() / channels) as u64;
            let over = ring.samples.len().saturating_sub(most);
            ring.samples.drain(..over);
        },
        move |e| {
            // Samples that came too late are only a gap.
            if !matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied) {
                *failed.locked() = Some(e.to_string());
            }
        },
        None,
    )
}

/// Move what the recorder writes into the ring until it ends.
fn take(mut from: impl Read, ring: &Mutex<Ring>) {
    let mut buffer = [0u8; 4096];
    let mut left = 0;
    let most = (KEPT * RATE) as usize;
    loop {
        match from.read(&mut buffer[left..]) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                let have = left + n;
                let (frames, rest) = buffer[..have].as_chunks::<4>();
                let mut ring = ring.locked();
                for f in frames {
                    let side = |k: usize| f32::from(i16::from_le_bytes([f[k], f[k + 1]])) / 32768.0;
                    ring.samples.push_back([side(0), side(2)]);
                }
                ring.total += frames.len() as u64;
                let over = ring.samples.len().saturating_sub(most);
                ring.samples.drain(..over);
                // Half a frame waits for its other half.
                left = rest.len();
                drop(ring);
                buffer.copy_within(have - left..have, 0);
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

/// `n` samples of each side at `rate` samples a second, the last at the newest sample
/// of `sound`, which was taken at `from` samples a second. Fewer samples than the sound
/// has are means of those they stand for; more lie on straight lines between them.
pub fn resample(sound: &[[f32; 2]], from: f64, rate: f64, n: usize) -> [Vec<f32>; 2] {
    let step = from / rate;
    let end = sound.len().saturating_sub(1) as f64;
    std::array::from_fn(|c| {
        (0..n)
            .map(|k| {
                let at = end - (n - 1 - k) as f64 * step;
                if sound.is_empty() || at < 0.0 {
                    return 0.0;
                }
                if step > 1.0 {
                    let from = (at - step / 2.0).round().max(0.0) as usize;
                    let to = ((at + step / 2.0).round() as usize).clamp(from + 1, sound.len());
                    sound[from..to].iter().map(|s| s[c]).sum::<f32>() / (to - from) as f32
                } else {
                    let i = at.floor() as usize;
                    let (a, b) = (sound[i][c], sound[(i + 1).min(sound.len() - 1)][c]);
                    a + (b - a) * (at - i as f64) as f32
                }
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_taken_apart_even_when_split() {
        struct Pieces(Vec<Vec<u8>>);
        impl Read for Pieces {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                let piece = self.0.remove(0);
                out[..piece.len()].copy_from_slice(&piece);
                Ok(piece.len())
            }
        }
        let bytes: Vec<u8> = [16384i16, -16384, 8192, -8192].iter().flat_map(|v| v.to_le_bytes()).collect();
        let ring = Mutex::new(Ring::default());
        take(Pieces(vec![bytes[..3].to_vec(), bytes[3..5].to_vec(), bytes[5..].to_vec()]), &ring);
        let ring = ring.into_inner().unwrap();
        assert_eq!(ring.total, 2);
        assert_eq!(Vec::from(ring.samples), [[0.5, -0.5], [0.25, -0.25]]);
    }

    #[test]
    fn resampled_to_faster_and_slower_rates() {
        let ramp: Vec<[f32; 2]> = (0..480).map(|i| [i as f32, -(i as f32)]).collect();
        // Four times as fast: on the lines between, ending at the newest.
        let [a, b] = resample(&ramp, RATE, 4.0 * RATE, 9);
        assert_eq!(a, [477.0, 477.25, 477.5, 477.75, 478.0, 478.25, 478.5, 478.75, 479.0]);
        assert_eq!(b[8], -479.0);
        // A quarter as fast: means.
        let [a, _] = resample(&ramp, RATE, RATE / 4.0, 3);
        assert!(a[0] < a[1] && (a[1] - a[0] - 4.0).abs() < 0.01, "{a:?}");
        assert_eq!(resample(&[], RATE, RATE, 3)[0], [0.0; 3]);
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    #[ignore = "Linux: needs arecord (ALSA's null device); FreeBSD: sox and a /dev/dsp"]
    fn recorder_delivers_samples() {
        if cfg!(target_os = "linux") {
            // SAFETY: the only test that reads the variable.
            unsafe { std::env::set_var("OWNOSCOPE_SOUND_DEVICE", "null") };
        }
        let mut r = Recorder::start(&Choice::default()).unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(r.alive());
        assert!(r.newest(100).1 > 1000);
    }

    /// Needs a sound input (and, on some systems, the user's leave to use it):
    /// `cargo test -p ownoscope-core sound_input_here -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn sound_input_here() {
        let all = inputs();
        println!("inputs: {all:?}");
        let name = all.first().map(|d| d.key.clone()).unwrap_or_default();
        println!("rates of the first: {:?}", rates(&name));
        let mut recorder = Recorder::start(&Choice::default()).expect("a recorder");
        thread::sleep(Duration::from_millis(1500));
        let (samples, total) = recorder.since(0);
        println!(
            "{} samples at {} a second, {total} in all, alive {}",
            samples.len(),
            recorder.rate(),
            recorder.alive()
        );
        assert!(total as f64 > 0.5 * recorder.rate());
    }
}

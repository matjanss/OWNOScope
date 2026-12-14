//! The computer's sound input as a signal source: a recording program of the system is
//! started and its samples taken as they come. Left is CH1, right CH2; a sample at
//! full scale reads as 1 V, which says nothing about the voltage at the socket.

pub mod scope;

use ownoscope_instruments::lock::Locked;
use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Samples a second asked of the recorder.
pub const RATE: f64 = 48_000.0;
/// Seconds of sound kept.
const KEPT: f64 = 12.0;

/// What has been recorded: the newest samples, and how many there have been in all.
#[derive(Default)]
struct Ring {
    samples: VecDeque<[f32; 2]>,
    total: u64,
}

pub struct Recorder {
    child: Child,
    ring: Arc<Mutex<Ring>>,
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
    pub fn start() -> Result<Recorder, String> {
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
                    return Ok(Recorder { child, ring });
                }
                Err(e) => tried.push(format!("{program}: {e}")),
            }
        }
        Err(format!("no recording program could be started ({})", tried.join("; ")))
    }

    /// Whether the recorder still runs.
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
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
        // Lets go of the microphone.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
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
/// of `sound`. Fewer samples than the sound has are means of those they stand for; more
/// lie on straight lines between them.
pub fn resample(sound: &[[f32; 2]], rate: f64, n: usize) -> [Vec<f32>; 2] {
    let step = RATE / rate;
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
        let [a, b] = resample(&ramp, 4.0 * RATE, 9);
        assert_eq!(a, [477.0, 477.25, 477.5, 477.75, 478.0, 478.25, 478.5, 478.75, 479.0]);
        assert_eq!(b[8], -479.0);
        // A quarter as fast: means.
        let [a, _] = resample(&ramp, RATE / 4.0, 3);
        assert!(a[0] < a[1] && (a[1] - a[0] - 4.0).abs() < 0.01, "{a:?}");
        assert_eq!(resample(&[], RATE, 3)[0], [0.0; 3]);
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    #[ignore = "Linux: needs arecord (ALSA's null device); FreeBSD: sox and a /dev/dsp"]
    fn recorder_delivers_samples() {
        if cfg!(target_os = "linux") {
            // SAFETY: the only test that reads the variable.
            unsafe { std::env::set_var("OWNOSCOPE_SOUND_DEVICE", "null") };
        }
        let mut r = Recorder::start().unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(r.alive());
        assert!(r.newest(100).1 > 1000);
    }
}

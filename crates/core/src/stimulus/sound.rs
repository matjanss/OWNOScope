//! The computer's sound output as a signal source (`cpal`: ALSA on Linux and FreeBSD,
//! WASAPI on Windows, CoreAudio on macOS). The samples are made here as they are
//! asked for. It cannot hold a steady voltage, since its output is AC coupled.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use ownoscope_instruments::generators::pattern::Pattern;
use ownoscope_instruments::generators::{BurstKind, ModKind, Shape, Signal, Source, Step, Wave};
use ownoscope_instruments::lock::Locked;

/// Samples a second unless another rate is chosen.
pub const RATE: u32 = 48_000;
/// The rates offered, of those a device takes.
pub const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

/// An output to pick: what goes into the box, and what it says about itself.
#[derive(Clone, PartialEq, Debug)]
pub struct Output {
    pub key: String,
    pub name: String,
}

/// What names a device in the box: ALSA's own names are readable and can be typed,
/// those of the other systems are not.
pub(crate) fn key(device: &cpal::Device) -> Option<String> {
    if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        device.id().ok().map(|id| id.id().to_string())
    } else {
        device.description().ok().map(|d| d.name().to_string())
    }
}

/// Whether an ALSA name is worth listing: ALSA also offers its filters, ways to mix
/// the speakers and each card a second time by number. Any of them can still be typed.
pub(crate) fn listed(key: &str) -> bool {
    if !cfg!(any(target_os = "linux", target_os = "freebsd")) {
        return true;
    }
    if matches!(key, "default" | "pipewire" | "pulse") {
        return true;
    }
    let Some((kind, card)) = key.split_once(":CARD=") else { return !key.contains(':') && !plugin(key) };
    matches!(kind, "hw" | "plughw" | "hdmi") && !card.starts_with(|c: char| c.is_ascii_digit())
}

/// ALSA's own filters.
fn plugin(key: &str) -> bool {
    matches!(key, "null" | "lavrate" | "samplerate" | "speexrate" | "jack" | "oss" | "speex" | "upmix" | "vdownmix")
}

/// The outputs there are now. Takes a moment.
pub fn outputs() -> Vec<Output> {
    let Ok(devices) = cpal::default_host().output_devices() else { return Vec::new() };
    devices
        .filter_map(|d| {
            let name = d.description().ok()?.name().to_string();
            Some(Output { key: key(&d)?, name })
        })
        .filter(|o| listed(&o.key))
        .collect()
}

/// The device of that name, or the system's usual one.
fn find(name: &str) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    let name = name.trim();
    if name.is_empty() {
        return host.default_output_device().ok_or_else(|| "no sound output found".into());
    }
    let named = host.output_devices().map_err(|e| e.to_string())?.find(|d| key(d).as_deref() == Some(name));
    // ALSA has other ways to write the same name, such as `hw:1,0`.
    named
        .or_else(|| host.device_by_id(&format!("alsa:{name}").parse().ok()?))
        .ok_or_else(|| format!("no sound output \"{name}\""))
}

/// The sample rates the device says it takes. Takes a moment.
pub fn rates(name: &str) -> Vec<u32> {
    let Ok(configs) = find(name).and_then(|d| d.supported_output_configs().map_err(|e| e.to_string())) else {
        return Vec::new();
    };
    let configs: Vec<_> = configs.collect();
    RATES
        .into_iter()
        .filter(|&r| configs.iter().any(|c| (c.min_sample_rate()..=c.max_sample_rate()).contains(&r)))
        .collect()
}

/// The rate in what ALSA says of an open stream.
fn rate_in(params: &str) -> Option<u32> {
    params.lines().find_map(|l| l.strip_prefix("rate:")?.split_whitespace().next()?.parse().ok())
}

/// The card and device a name such as `plughw:CARD=USB,DEV=0` says.
fn card_of(name: &str) -> Option<(&str, u32)> {
    let (_, rest) = name.split_once("CARD=")?;
    let (card, rest) = rest.split_once(',').unwrap_or((rest, ""));
    Some((card, rest.strip_prefix("DEV=").and_then(|d| d.parse().ok()).unwrap_or(0)))
}

/// The rate the sound hardware runs at now, which a mixer in between (PipeWire,
/// `plughw`) may have changed. Linux only; where the name says no card, the rate of
/// the outputs that are running, if they agree.
pub fn hardware_rate(name: &str) -> Option<u32> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).ok().and_then(|t| rate_in(&t));
    if let Some((card, device)) = card_of(name) {
        return read(format!("/proc/asound/{card}/pcm{device}p/sub0/hw_params").into());
    }
    let entries = |path: &std::path::Path| std::fs::read_dir(path).into_iter().flatten().flatten();
    let mut rates: Vec<u32> = entries("/proc/asound".as_ref())
        .filter(|e| e.file_name().to_string_lossy().starts_with("card"))
        .flat_map(|card| entries(&card.path()))
        .filter(|e| e.file_name().to_string_lossy().ends_with('p'))
        .filter_map(|pcm| read(pcm.path().join("sub0/hw_params")))
        .collect();
    rates.dedup();
    if let [one] = rates[..] { Some(one) } else { None }
}

/// Rows of noise for the pink kind, each changed half as often as the one before.
const ROWS: usize = 12;

/// The steps being gone through by the samples themselves.
#[derive(Clone, Default)]
struct Steps {
    steps: Vec<Step>,
    repeat: bool,
}

/// Makes the samples: where it is in the signal.
struct Voice {
    rate: f64,
    /// Parts of a period gone by.
    phase: f64,
    hum_phase: f64,
    /// Samples since the last spike, and of it still to come.
    since_spike: u64,
    spike_left: u64,
    random: u32,
    rows: [f32; ROWS],
    count: u32,
    /// The level now, on its way to the one asked for.
    level: f64,
    target: f64,
    step: f64,
    made: u64,
    /// Samples into the burst's period, and whether one is running.
    burst_at: u64,
    running: bool,
    /// Parts of the modulation's period gone by.
    mod_phase: f64,
    /// Where a single edge is.
    high: bool,
    /// The signal the three above belong to: another starts them over.
    last: Option<Signal>,
    /// The step of a sequence, and the samples gone by in it.
    step_at: usize,
    step_made: u64,
    /// The wave of `Shape::Arbitrary`.
    wave: Option<Arc<Wave>>,
}

impl Voice {
    fn new(rate: u32) -> Voice {
        Voice {
            rate: rate as f64,
            phase: 0.0,
            hum_phase: 0.0,
            since_spike: 0,
            spike_left: 0,
            random: 0x9E37_79B9,
            rows: [0.0; ROWS],
            count: 0,
            level: 0.0,
            target: f64::NAN,
            step: 0.0,
            made: 0,
            burst_at: 0,
            running: false,
            high: false,
            mod_phase: 0.0,
            last: None,
            step_at: 0,
            step_made: 0,
            wave: None,
        }
    }

    /// The signal of the step the sequence is at, and one sample on.
    fn stepped(&mut self, signal: &Signal, steps: &Steps) -> Signal {
        let Some(step) = steps.steps.get(self.step_at).or(steps.steps.last()) else { return *signal };
        self.step_made += 1;
        let last = self.step_at + 1 >= steps.steps.len();
        if self.step_made >= (step.dwell * self.rate).round() as u64 && (!last || steps.repeat) {
            self.step_made = 0;
            self.step_at = if last { 0 } else { self.step_at + 1 };
        }
        Signal { hz: step.hz, level: step.level, ..*signal }
    }

    /// Start the burst that waits, or make the edge.
    fn fire(&mut self) {
        match self.last.and_then(|s| s.burst) {
            Some(b) if b.kind == BurstKind::Edge => self.high = !self.high,
            Some(_) => (self.burst_at, self.running) = (0, true),
            None => {}
        }
    }

    /// Whether this sample is part of a burst; a signal without bursts always is.
    fn burst_step(&mut self, s: &Signal) -> bool {
        if Some(*s) != self.last {
            self.last = Some(*s);
            (self.burst_at, self.high) = (0, false);
            self.running = s.burst.is_some_and(|b| !b.once);
        }
        let Some(b) = s.burst else { return true };
        if b.kind == BurstKind::Edge {
            return true;
        }
        let seconds = if b.kind == BurstKind::Cycles { b.cycles as f64 / s.hz } else { b.width };
        let on = (seconds * self.rate).round() as u64;
        // Its cycles start where the signal does; a gate lets through what runs.
        if self.burst_at == 0 && b.kind == BurstKind::Cycles {
            self.phase = 0.0;
        }
        let sounding = self.running && self.burst_at < on;
        self.burst_at += 1;
        if b.once {
            self.running &= self.burst_at < on;
        } else if self.burst_at >= (b.period * self.rate).round() as u64 {
            self.burst_at = 0;
        }
        sounding
    }

    /// -1 to 1, from a repeatable sequence.
    fn chance(&mut self) -> f32 {
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        (x >> 8) as f32 / 8_388_608.0 - 1.0
    }

    fn pink(&mut self) -> f32 {
        self.count = self.count.wrapping_add(1);
        let row = (self.count.trailing_zeros() as usize).min(ROWS - 1);
        self.rows[row] = self.chance();
        let sum = self.rows.iter().sum::<f32>() + self.chance();
        // Three times the average of the rows fills the range asked for.
        (3.0 * sum / (ROWS + 1) as f32).clamp(-1.0, 1.0)
    }

    /// -1 to 1 at `at` parts of a period.
    fn shape(s: &Signal, wave: Option<&Wave>, right: bool, at: f64) -> f64 {
        let at = at - at.floor();
        match s.shape {
            Shape::Sine => (std::f64::consts::TAU * at).sin(),
            Shape::Square | Shape::Pulse => {
                if at < s.high_percent() / 100.0 {
                    1.0
                } else {
                    -1.0
                }
            }
            // Rising through the middle at 0, as the sine does.
            Shape::Triangle => 1.0 - 4.0 * ((at + 0.25).fract() - 0.5).abs(),
            Shape::RampUp => 2.0 * at - 1.0,
            Shape::RampDown => 1.0 - 2.0 * at,
            Shape::Arbitrary => wave.map_or(0.0, |w| f64::from(if right { w.at_second(at) } else { w.at(at) })),
            Shape::Dc | Shape::Noise | Shape::PinkNoise | Shape::Floating => 0.0,
        }
    }

    /// The left and right sample.
    fn frame(&mut self, s: &Signal) -> [f32; 2] {
        let asked = (s.level / 100.0).clamp(0.0, 1.0);
        if asked != self.target {
            // The first level comes softly, so that nothing clicks.
            let seconds = if self.made == 0 { 0.005 } else { s.glide };
            self.step = (asked - self.level).abs() / (seconds * self.rate).max(1.0);
            self.target = asked;
        }
        self.level += (self.target - self.level).clamp(-self.step, self.step);
        self.made += 1;

        self.hum_phase = (self.hum_phase + s.hum_hz / self.rate).fract();
        let mut added = 0.0;
        if s.hum > 0.0 {
            added += s.hum / 200.0 * (std::f64::consts::TAU * self.hum_phase).sin();
        }
        if s.noise > 0.0 {
            added += s.noise / 100.0 * self.chance() as f64;
        }
        if s.spike != 0.0 {
            self.since_spike += 1;
            if self.since_spike as f64 >= s.every * self.rate {
                self.since_spike = 0;
                self.spike_left = ((50e-6 * self.rate).round() as u64).max(1);
            }
            if self.spike_left > 0 {
                self.spike_left -= 1;
                added += s.spike / 100.0;
            }
        }
        let noise = match s.shape {
            Shape::Noise => Some(self.chance()),
            Shape::PinkNoise => Some(self.pink()),
            _ => None,
        };
        let sounding = self.burst_step(s);
        let edge = s.burst.filter(|b| b.kind == BurstKind::Edge).map(|_| if self.high { 1.0 } else { -1.0 });
        // What the modulation does to this sample: the size, how far along, how fast.
        let (mut gain, mut shift, mut hz) = (1.0, 0.0, s.hz);
        if let Some(m) = s.modulation {
            let swayed = (std::f64::consts::TAU * self.mod_phase).sin();
            let keyed = self.mod_phase >= 0.5;
            self.mod_phase = (self.mod_phase + m.rate / self.rate).fract();
            match m.kind {
                ModKind::Am => {
                    let deep = m.depth / 100.0;
                    gain = (1.0 + deep * swayed) / (1.0 + deep);
                }
                ModKind::Fm => hz += m.deviation * swayed,
                ModKind::Fsk if keyed => hz = m.other,
                ModKind::Psk if keyed => shift = m.shift / 360.0,
                ModKind::Ask if keyed => gain = 0.0,
                ModKind::Fsk | ModKind::Psk | ModKind::Ask => {}
            }
        }
        let out = [(false, 0.0), (true, s.phase / 360.0)].map(|(right, ahead)| {
            let v = noise.map_or_else(
                || gain * Self::shape(s, self.wave.as_deref(), right, self.phase + ahead + shift),
                |n| n as f64,
            );
            let v = edge.unwrap_or(if sounding { v } else { 0.0 });
            (self.level * v + added).clamp(-1.0, 1.0) as f32
        });
        self.phase = (self.phase + hz / self.rate).rem_euclid(1.0);
        out
    }
}

/// The stream of one sample format: the first two channels get the signal.
fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    wanted: Arc<Mutex<Signal>>,
    failed: Arc<Mutex<Option<String>>>,
    fired: Arc<AtomicU32>,
    sequence: Arc<Mutex<(u32, Steps)>>,
    wave: Arc<Mutex<Option<Arc<Wave>>>>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = config.channels.max(1) as usize;
    let mut voice = Voice::new(config.sample_rate);
    let mut signal = *wanted.locked();
    let mut seen = fired.load(Ordering::Relaxed);
    let (mut serial, mut steps) = sequence.locked().clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            // The one setting it does not wait for the one making sound.
            if let Ok(new) = wanted.try_lock() {
                signal = *new;
            }
            // Another sequence starts from its first step.
            if let Ok(new) = sequence.try_lock()
                && new.0 != serial
            {
                (serial, steps) = new.clone();
                (voice.step_at, voice.step_made) = (0, 0);
            }
            if let Ok(new) = wave.try_lock() {
                voice.wave = new.clone();
            }
            let count = fired.load(Ordering::Relaxed);
            if count != seen {
                seen = count;
                voice.fire();
            }
            for frame in data.chunks_mut(channels) {
                let now = voice.stepped(&signal, &steps);
                let [left, right] = voice.frame(&now);
                for (i, sample) in frame.iter_mut().enumerate() {
                    *sample = T::from_sample(match i {
                        0 => left,
                        1 => right,
                        _ => 0.0,
                    });
                }
            }
        },
        move |e| {
            // Samples that came too late are only a click.
            if !matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied) {
                *failed.locked() = Some(e.to_string());
            }
        },
        None,
    )
}

/// The sound output.
pub struct Sound {
    name: String,
    rate: u32,
    wanted: Arc<Mutex<Signal>>,
    /// Why the stream stopped working.
    failed: Arc<Mutex<Option<String>>>,
    stream: Option<cpal::Stream>,
    /// How often it has been fired.
    fired: Arc<AtomicU32>,
    /// Counted up with every change.
    sequence: Arc<Mutex<(u32, Steps)>>,
    /// The wave being played.
    wave: Arc<Mutex<Option<Arc<Wave>>>>,
}

impl Sound {
    /// The output of that name (empty for the usual one) at `rate` samples a second.
    pub fn new(name: &str, rate: u32) -> Result<Sound, String> {
        Ok(Sound {
            name: name.to_string(),
            rate,
            wanted: Default::default(),
            failed: Default::default(),
            stream: None,
            fired: Default::default(),
            sequence: Default::default(),
            wave: Default::default(),
        })
    }

    fn start(&mut self) -> Result<cpal::Stream, String> {
        let device = find(&self.name)?;
        let rate = self.rate;
        let configs: Vec<_> = device
            .supported_output_configs()
            .map_err(|e| format!("could not open the sound output: {e}"))?
            .filter(|c| (c.min_sample_rate()..=c.max_sample_rate()).contains(&rate))
            .collect();
        // Two channels if there are, in the finest form.
        let formats = [SampleFormat::F32, SampleFormat::I32, SampleFormat::I24, SampleFormat::I16];
        let best = configs
            .iter()
            .filter_map(|c| Some((c, formats.iter().position(|&f| f == c.sample_format())?)))
            .min_by_key(|(c, f)| (c.channels() != 2, c.channels(), *f))
            .map(|(c, _)| c)
            .ok_or_else(|| format!("the sound output does not take {rate} samples a second"))?;
        let config =
            cpal::StreamConfig { channels: best.channels(), sample_rate: rate, buffer_size: cpal::BufferSize::Default };
        let (wanted, failed, fired) = (self.wanted.clone(), self.failed.clone(), self.fired.clone());
        let (sequence, wave) = (self.sequence.clone(), self.wave.clone());
        let built = match best.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, wanted, failed, fired, sequence, wave),
            SampleFormat::I32 => stream::<i32>(&device, config, wanted, failed, fired, sequence, wave),
            SampleFormat::I24 => stream::<cpal::I24>(&device, config, wanted, failed, fired, sequence, wave),
            _ => stream::<i16>(&device, config, wanted, failed, fired, sequence, wave),
        };
        let built = built.map_err(|e| format!("could not open the sound output: {e}"))?;
        built.play().map_err(|e| format!("could not start the sound output: {e}"))?;
        Ok(built)
    }
}

impl Sound {
    fn play(&mut self, signal: &Signal, steps: Steps) -> Result<(), String> {
        if matches!(signal.shape, Shape::Dc | Shape::Floating) {
            return Err("a sound output cannot hold a voltage".into());
        }
        if let Some(why) = self.failed.locked().take() {
            self.stream = None;
            return Err(format!("the sound output failed: {why}"));
        }
        *self.wanted.locked() = *signal;
        {
            let mut sequence = self.sequence.locked();
            *sequence = (sequence.0.wrapping_add(1), steps);
        }
        if self.stream.is_none() {
            self.stream = Some(self.start()?);
        }
        Ok(())
    }
}

impl Source for Sound {
    fn set(&mut self, signal: &Signal) -> Result<f64, String> {
        self.play(signal, Steps::default())?;
        Ok(signal.hz)
    }

    fn arbitrary(&mut self, signal: &Signal, wave: &Wave) -> Result<f64, String> {
        *self.wave.locked() = Some(Arc::new(wave.clone()));
        let signal = Signal { shape: Shape::Arbitrary, ..*signal };
        self.play(&signal, Steps::default())?;
        Ok(signal.hz)
    }

    fn pattern(&mut self, signal: &Signal, pattern: &Pattern) -> Result<f64, String> {
        let wave = pattern.wave(f64::from(self.rate))?;
        // The whole period is one go through the wave; no phase between the sides.
        let signal =
            Signal { hz: 1.0 / wave.seconds(), phase: 0.0, glide: 0.0, burst: None, modulation: None, ..*signal };
        self.arbitrary(&signal, &wave)?;
        Ok(pattern.hz())
    }

    fn sequence(&mut self, signal: &Signal, steps: &[Step], repeat: bool) -> Result<(), String> {
        self.play(signal, Steps { steps: steps.to_vec(), repeat })
    }

    fn off(&mut self) -> Result<(), String> {
        self.stream = None;
        Ok(())
    }

    fn fire(&mut self) -> Result<(), String> {
        self.fired.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(s: Signal, frames: usize) -> Vec<f32> {
        let mut v = Voice::new(RATE);
        (0..frames).map(|_| v.frame(&s)[0]).collect()
    }

    fn signal(shape: Shape) -> Signal {
        Signal { shape, level: 50.0, ..Signal::default() }
    }

    #[test]
    fn the_shapes_have_their_size_and_period() {
        for shape in [Shape::Sine, Shape::Square, Shape::Triangle, Shape::RampUp, Shape::RampDown] {
            let v = left(signal(shape), RATE as usize);
            // Past the soft start.
            let v = &v[480..];
            let top = v.iter().copied().fold(0.0, f32::max);
            assert!((top - 0.5).abs() < 0.03, "{shape:?} {top}");
            // Once through the middle upwards each period (downwards for the ramps' jump).
            let ups = v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((988..=991).contains(&ups), "{shape:?} {ups}");
        }
        let square = left(Signal { duty: 20.0, ..signal(Shape::Square) }, RATE as usize);
        let high = square[480..].iter().filter(|&&v| v > 0.0).count() as f64 / (square.len() - 480) as f64;
        assert!((high - 0.2).abs() < 0.01, "{high}");
        assert_eq!(left(signal(Shape::Sine), 1)[0], 0.0);
    }

    #[test]
    fn the_right_side_is_ahead_by_the_phase() {
        let s = Signal { phase: 180.0, ..signal(Shape::Square) };
        let mut v = Voice::new(RATE);
        let [a, b] = (0..500).map(|_| v.frame(&s)).last().unwrap();
        assert_eq!(a, -b);
    }

    #[test]
    fn noise_and_additions_stay_within_their_size() {
        for shape in [Shape::Noise, Shape::PinkNoise] {
            let v = left(signal(shape), 10_000);
            let (low, high) = v.iter().fold((0.0f32, 0.0f32), |(l, h), &x| (l.min(x), h.max(x)));
            assert!(high <= 0.5 && low >= -0.5 && high - low > 0.2, "{shape:?} {low} {high}");
        }
        let spiked = Signal { level: 0.0, spike: 40.0, every: 0.01, ..signal(Shape::Sine) };
        let v = left(spiked, RATE as usize / 10);
        let spikes = v.windows(2).filter(|w| w[0] == 0.0 && w[1] > 0.3).count();
        assert!((9..=10).contains(&spikes), "{spikes}");
    }

    #[test]
    fn bursts_gates_and_edges() {
        use ownoscope_instruments::generators::Burst;
        let with = |burst| Signal { burst: Some(burst), ..signal(Shape::Square) };
        let sounding = |v: &[f32]| v.iter().filter(|x| x.abs() > 0.4).count();
        // Past the soft start: the burst starts anew where it is changed.
        let started = |s: &Signal| {
            let mut v = Voice::new(RATE);
            v.level = 0.5;
            v.target = 0.5;
            v.made = 1;
            let first: Vec<f32> = (0..480).map(|_| v.frame(s)[0]).collect();
            (v, first)
        };
        // Three periods of 1 kHz every 10 ms at 48 kHz.
        let three = Burst { cycles: 3, ..Burst::default() };
        assert_eq!(sounding(&started(&with(three)).1), 144);
        let gate = Burst { kind: BurstKind::Gate, width: 2e-3, ..Burst::default() };
        assert_eq!(sounding(&started(&with(gate)).1), 96);

        let once = with(Burst { once: true, ..three });
        let (mut v, first) = started(&once);
        assert_eq!(sounding(&first), 0);
        v.fire();
        let after: Vec<f32> = (0..2000).map(|_| v.frame(&once)[0]).collect();
        assert_eq!(sounding(&after), 144);

        let edge = with(Burst { kind: BurstKind::Edge, ..Burst::default() });
        let (mut v, first) = started(&edge);
        assert!(first.iter().all(|&x| x == -0.5));
        v.fire();
        assert_eq!(v.frame(&edge)[0], 0.5);
    }

    #[test]
    fn a_wave_fired_once_plays_through_once_sample_for_sample() {
        // What the exponential sine sweep is played with: the wave as one cycle of a burst
        // that waits to be fired.
        let samples: Vec<f32> = (0..2400).map(|i| (i as f32 * 0.37).sin() * (1.0 - i as f32 / 2400.0)).collect();
        let wave = Wave::new(&samples, 1.0 / RATE as f64).unwrap();
        use ownoscope_instruments::generators::Burst;
        let burst = Burst { kind: BurstKind::Cycles, cycles: 1, once: true, ..Burst::default() };
        let s = Signal { shape: Shape::Arbitrary, hz: 1.0 / wave.seconds(), burst: Some(burst), ..signal(Shape::Sine) };
        let mut v = Voice::new(RATE);
        v.wave = Some(Arc::new(wave.clone()));
        (v.level, v.target, v.made) = (0.5, 0.5, 1);
        // Silent until fired.
        assert!((0..100).all(|_| v.frame(&s)[0] == 0.0));
        v.fire();
        let played: Vec<f32> = (0..2600).map(|_| v.frame(&s)[0]).collect();
        for (i, (&p, &w)) in played.iter().zip(&wave.samples).enumerate() {
            assert!((p - 0.5 * w).abs() < 1e-3, "sample {i}: {p} against {}", 0.5 * w);
        }
        // Once: then silence.
        assert!(played[2400..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn a_signal_is_modulated() {
        use ownoscope_instruments::generators::Modulation;
        // Keyed or swayed once every 20 ms; 960 samples at 48 kHz.
        let with = |kind| {
            let m = Modulation { kind, rate: 50.0, depth: 100.0, deviation: 500.0, other: 3000.0, shift: 180.0 };
            let s = Signal { modulation: Some(m), ..signal(Shape::Sine) };
            let mut v = Voice::new(RATE);
            (v.level, v.target, v.made) = (0.5, 0.5, 1);
            (0..960).map(|_| v.frame(&s)[0]).collect::<Vec<f32>>()
        };
        let top = |v: &[f32]| v.iter().fold(0.0f32, |t, x| t.max(x.abs()));
        let rises = |v: &[f32]| v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let ask = with(ModKind::Ask);
        assert!(top(&ask[..480]) > 0.49 && top(&ask[481..]) == 0.0);
        let fsk = with(ModKind::Fsk);
        assert!((9..=10).contains(&rises(&fsk[..480])) && (29..=31).contains(&rises(&fsk[480..])));
        let fm = with(ModKind::Fm);
        assert!((12..=14).contains(&rises(&fm[..480])) && (6..=8).contains(&rises(&fm[480..])));
        let psk = with(ModKind::Psk);
        assert!(psk[12] > 0.4 && psk[492] < -0.4);
        let am = with(ModKind::Am);
        assert!(top(&am[200..280]) > 0.48 && top(&am[700..740]) < 0.02);
    }

    #[test]
    fn steps_follow_the_samples() {
        let step = |hz, dwell| Step { hz, level: 50.0, dwell };
        let mut steps = Steps { steps: vec![step(1000.0, 0.01), step(3000.0, 0.005)], repeat: true };
        let s = signal(Shape::Sine);
        let at = |v: &mut Voice, steps: &Steps, n: usize| (0..n).map(|_| v.stepped(&s, steps).hz).collect::<Vec<_>>();
        let mut v = Voice::new(RATE);
        let all = at(&mut v, &steps, 1200);
        assert_eq!((all[0], all[479], all[480], all[719], all[720]), (1000.0, 1000.0, 3000.0, 3000.0, 1000.0));
        steps.repeat = false;
        let mut v = Voice::new(RATE);
        assert_eq!(at(&mut v, &steps, 2000).last(), Some(&3000.0));
    }

    #[test]
    fn a_wave_is_played_over_and_over() {
        let mut v = Voice::new(RATE);
        v.wave = Some(Arc::new(Wave::new(&[0.0, 1.0, 0.0, -1.0], 1.0).unwrap()));
        // Twelve samples to a period of the wave; past the soft start.
        let s = Signal { shape: Shape::Arbitrary, hz: RATE as f64 / 12.0, level: 100.0, ..signal(Shape::Sine) };
        let out: Vec<f32> = (0..2400).map(|_| v.frame(&s)[0]).collect();
        let one = &out[1200..1212];
        assert!((one[3] - 1.0).abs() < 1e-4, "{one:?}");
        assert!((one[9] + 1.0).abs() < 1e-4);
        for (a, b) in one.iter().zip(&out[1212..1224]) {
            assert!((a - b).abs() < 1e-4);
        }
    }

    #[test]
    fn a_level_glides() {
        let mut s = signal(Shape::Square);
        let mut v = Voice::new(RATE);
        for _ in 0..1000 {
            v.frame(&s);
        }
        (s.level, s.glide) = (100.0, 1.0);
        for _ in 0..RATE / 2 {
            v.frame(&s);
        }
        assert!((v.level - 0.75).abs() < 0.001, "{}", v.level);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn alsa_s_filters_and_doubles_are_not_listed() {
        for key in ["default", "pipewire", "hw:CARD=USB,DEV=0", "plughw:CARD=Generic,DEV=3", "my_asoundrc_name"] {
            assert!(listed(key), "{key}");
        }
        for key in ["null", "upmix", "surround51:CARD=USB,DEV=0", "plughw:CARD=2,DEV=0", "dmix:CARD=USB,DEV=0"] {
            assert!(!listed(key), "{key}");
        }
    }

    #[test]
    fn what_alsa_says_of_a_stream_is_read() {
        assert_eq!(rate_in("access: RW\nrate: 192000 (192000/1)\n"), Some(192_000));
        assert_eq!(rate_in("closed\n"), None);
        assert_eq!(card_of("plughw:CARD=USB,DEV=0"), Some(("USB", 0)));
        assert_eq!(card_of("sysdefault:CARD=Generic_1"), Some(("Generic_1", 0)));
        assert_eq!(card_of("pipewire"), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "needs ALSA; plays into its null device, so nothing is heard"]
    fn the_null_output_is_fed_and_stopped() {
        let mut s = Sound::new("null", RATE).unwrap();
        assert_eq!(s.set(&signal(Shape::Sine)).unwrap(), 1000.0);
        std::thread::sleep(std::time::Duration::from_millis(300));
        s.off().unwrap();
        assert!(Sound::new("nosuchdevice", RATE).unwrap().set(&signal(Shape::Sine)).is_err());
    }
}

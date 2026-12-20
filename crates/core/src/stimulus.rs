//! The sources a frequency sweep can set: the test generator of `tools/siggen`, a
//! Siglent SDG, a JDS6600 and the computer's sound output.
//!
//! The generators themselves are in the instrument layer (`generators`); the sound
//! output is here.

use serde::{Deserialize, Serialize};

use ownoscope_instruments::generators::jds6600::Jds6600;
use ownoscope_instruments::generators::siggen;
use ownoscope_instruments::generators::siglent::Siglent;
use ownoscope_instruments::{lan, transport};

pub use ownoscope_instruments::generators::pattern;

/// A source that can be set (the generators are the instrument layer's).
pub use ownoscope_instruments::generators::{
    Burst, BurstKind, MOST_STEPS, ModKind, Modulation, Shape, Signal, Source as Stimulus, Step, Wave,
};

pub(crate) mod sound;
pub use sound::{
    Output as SoundOutput, RATE as SOUND_RATE, RATES as SOUND_RATES, hardware_rate, outputs as sound_outputs,
    rates as sound_rates,
};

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
                "A cable from the headphone or line output to the input, left to CH1 and right to CH2. Pick the \
                 output from the list, or type its name. Turn the system's volume to a level the circuit can take",
            ),
        }
    }

    /// The shapes it has.
    pub fn shapes(self) -> &'static [Shape] {
        use Shape::*;
        match self {
            Kind::TestGenerator => &[Sine, Square, Pulse, Triangle, RampUp, RampDown, Dc, Noise, PinkNoise, Floating],
            Kind::Siglent => &[Sine, Square, Pulse, Triangle, RampUp, RampDown, Arbitrary, Dc, Noise],
            Kind::Jds6600 => &[Sine, Square, Pulse, Triangle, Arbitrary, Dc, Noise],
            Kind::Sound => &[Sine, Square, Pulse, Triangle, RampUp, RampDown, Arbitrary, Noise, PinkNoise],
        }
    }

    /// The frequencies it can give `signal` at; `rate` is the sound output's.
    pub fn range(self, signal: &Signal, rate: u32) -> (f64, f64) {
        match self {
            Kind::TestGenerator if signal.burst.is_some() || signal.modulation.is_some() => {
                (0.05, siggen::FASTEST_WAVE)
            }
            Kind::TestGenerator if signal.shape == Shape::Sine => (0.05, 100e3),
            // The pins themselves are fast; other waves come out of the DAC.
            Kind::TestGenerator if siggen::on_pins(signal) => (5.0, 10e6),
            Kind::TestGenerator => (0.05, siggen::FASTEST_WAVE),
            Kind::Siglent | Kind::Jds6600 => (5.0, 10e6),
            Kind::Sound => (20.0, rate as f64 * 5.0 / 12.0),
        }
    }

    /// The unit of its levels, and the sizes it takes.
    pub fn level(self) -> (&'static str, std::ops::RangeInclusive<f64>) {
        match self {
            Kind::Sound => ("% of full", 1.0..=100.0),
            Kind::TestGenerator => ("Vpp", 0.05..=3.3),
            Kind::Siglent | Kind::Jds6600 => ("Vpp", 0.01..=20.0),
        }
    }

    /// The middles it takes, if it can move it.
    pub fn offsets(self) -> Option<std::ops::RangeInclusive<f64>> {
        match self {
            Kind::TestGenerator => Some(0.0..=3.3),
            Kind::Siglent | Kind::Jds6600 => Some(-10.0..=10.0),
            Kind::Sound => None,
        }
    }

    /// Its middle unless another is set.
    pub fn default_offset(self) -> f64 {
        if self == Kind::TestGenerator { 1.65 } else { 0.0 }
    }

    /// Whether it adds noise, mains hum and spikes to a shape.
    pub fn adds(self) -> bool {
        matches!(self, Kind::TestGenerator | Kind::Sound)
    }

    /// Whether it glides from one level to the next.
    pub fn glides(self) -> bool {
        matches!(self, Kind::TestGenerator | Kind::Sound)
    }

    /// Whether it can put a signal out in bursts and modulated.
    pub fn modes(self) -> bool {
        matches!(self, Kind::TestGenerator | Kind::Sound)
    }

    /// Whether a pulse's rise and fall times can be set.
    pub fn edges(self) -> bool {
        self == Kind::Siglent
    }

    /// Whether it plays a wave of the program's (`Shape::Arbitrary`).
    pub fn plays_waves(self) -> bool {
        self.shapes().contains(&Shape::Arbitrary)
    }

    /// The signal of a sweep's point: a square the test generator's pins make, or a
    /// sine.
    pub fn sweep_signal(self, hz: f64, sine: bool, level: f64) -> Signal {
        let level = if !sine && self == Kind::TestGenerator { 3.3 } else { level };
        let shape = if sine { Shape::Sine } else { Shape::Square };
        Signal { shape, hz, level, offset: self.default_offset(), ..Signal::default() }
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

/// A wave to play from a file: a sound file (WAV), an `.oszi` file or a capture of this
/// program (CSV). The first channel it has is the wave; the whole record is one period.
pub fn wave_from_file(path: &std::path::Path) -> Result<Wave, String> {
    let data = std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let (dt, channels) = if crate::signal_files::recognises(&data) {
        let signal = crate::signal_files::read(&data)?;
        (signal.dt, signal.ch)
    } else {
        let text = String::from_utf8(data).map_err(|_| "this is not a file with a signal in it".to_string())?;
        let capture = crate::export::from_csv(&text, Default::default())?;
        (capture.frame.dt, capture.frame.ch)
    };
    let samples = channels.iter().flatten().next().ok_or("the file holds no signal")?;
    Wave::new(samples, dt)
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

/// The places a source of `kind` may be, to pick from. Nothing is opened or sent.
/// Takes a moment.
pub fn places(kind: Kind) -> Vec<SoundOutput> {
    let place = |(key, name)| SoundOutput { key, name };
    match kind {
        Kind::TestGenerator | Kind::Jds6600 => transport::serial_ports().into_iter().map(place).collect(),
        // Its USB device files; on the LAN it is searched for.
        Kind::Siglent => {
            let files = std::fs::read_dir("/dev").into_iter().flatten().flatten();
            let mut found: Vec<String> = files
                .filter(|f| f.file_name().to_string_lossy().starts_with("usbtmc"))
                .map(|f| f.path().to_string_lossy().into_owned())
                .collect();
            found.sort();
            found.into_iter().map(|key| place((key, "USB".into()))).collect()
        }
        Kind::Sound => sound_outputs(),
    }
}

/// The Siglent generators that answer on the LAN. Takes some seconds.
pub fn search_siglents() -> Vec<SoundOutput> {
    lan::search(&lan::Options::lan(lan::SEARCH))
        .into_iter()
        .filter_map(|f| {
            let id = f.identity.as_ref().filter(|id| id.model.to_uppercase().contains("SDG"))?;
            // As the generator is opened: an address, a raw socket.
            Some(SoundOutput { key: f.host.to_string(), name: format!("{} {}", id.maker, id.model) })
        })
        .fold(Vec::new(), |mut all, f| {
            if !all.iter().any(|g: &SoundOutput| g.key == f.key) {
                all.push(f);
            }
            all
        })
}

/// Open the source at `port`, which may be empty where it can be found. With `both`
/// a generator puts the same on its second output (the sound output always does);
/// `rate` is the sound output's sample rate.
pub fn open(kind: Kind, port: &str, both: bool, rate: u32) -> Result<Box<dyn Stimulus>, String> {
    let port = port.trim();
    Ok(match kind {
        Kind::TestGenerator => Box::new(siggen::Swept::new(siggen::Generator::open(port)?, both)),
        Kind::Siglent => Box::new(Siglent::open(port, both)?),
        Kind::Jds6600 => Box::new(Jds6600::open(port, both)?),
        Kind::Sound => Box::new(sound::Sound::new(port, rate)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the test generator (tools/siggen) on its serial port"]
    fn the_test_generator_is_opened_as_a_sweep_s_source() {
        let mut g = open(Kind::TestGenerator, "", true, SOUND_RATE).unwrap();
        let point = |hz, sine, level| Kind::TestGenerator.sweep_signal(hz, sine, level);
        assert_eq!(g.set(&point(1000.0, false, 3.3)).unwrap(), 1000.0);
        assert_eq!(g.set(&point(2000.0, true, 1.6)).unwrap(), 2000.0);
        g.off().unwrap();
        let refused = open(Kind::Siglent, "127.0.0.1:1", false, SOUND_RATE).err().unwrap();
        assert!(refused.contains("refused the connection"));
    }

    #[test]
    fn a_wave_is_read_from_a_sound_file() {
        let dir = std::env::temp_dir().join(format!("ownoscope-wave-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 4 samples of 16 bits, mono, 8 kHz.
        let mut wav = b"RIFF".to_vec();
        let samples: [i16; 4] = [0, 16000, 0, -16000];
        wav.extend((36 + 8u32).to_le_bytes());
        wav.extend(*b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16000u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(*b"data");
        wav.extend(8u32.to_le_bytes());
        wav.extend(samples.iter().flat_map(|v| v.to_le_bytes()));
        let path = dir.join("w.wav");
        std::fs::write(&path, wav).unwrap();
        let wave = wave_from_file(&path).unwrap();
        assert_eq!(wave.samples, [0.0, 1.0, 0.0, -1.0]);
        assert!((wave.dt - 1.0 / 8000.0).abs() < 1e-12);
        std::fs::write(dir.join("w.txt"), "nothing").unwrap();
        assert!(wave_from_file(&dir.join("w.txt")).is_err());
        assert!(wave_from_file(&dir.join("missing.wav")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn levels_follow_their_bands() {
        let bands = [Band { from: 10e3, level: 0.5 }, Band { from: 1e3, level: 1.0 }];
        assert_eq!([100.0, 1e3, 5e3, 10e3, 1e6].map(|hz| level_at(2.0, &bands, hz)), [2.0, 1.0, 1.0, 0.5, 0.5]);
        assert_eq!(level_at(2.0, &[], 1e3), 2.0);
    }
}

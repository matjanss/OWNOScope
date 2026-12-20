//! Amplitude spectrum of a capture (FFT).

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Window {
    Rectangular,
    #[default]
    Hann,
    Hamming,
    BlackmanHarris,
    FlatTop,
    /// With its shape number β in tenths: higher leaks less and widens the peaks.
    Kaiser(u8),
}

/// The shape numbers of the Kaiser window on offer, in tenths.
pub const KAISER: std::ops::RangeInclusive<u8> = 20..=140;

/// The modified Bessel function of the first kind and order zero.
fn bessel_i0(x: f64) -> f64 {
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..60 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    sum
}

impl Window {
    /// The Kaiser window as it is first chosen, much like Blackman-Harris.
    pub const KAISER_DEFAULT: Window = Window::Kaiser(86);

    pub const ALL: [Window; 6] = [
        Window::Rectangular,
        Window::Hann,
        Window::Hamming,
        Window::BlackmanHarris,
        Window::FlatTop,
        Window::KAISER_DEFAULT,
    ];

    /// Whether two are the same window, whatever the shape number.
    pub fn same_kind(self, other: Window) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// β of a Kaiser window.
    fn beta(tenths: u8) -> f64 {
        tenths.clamp(*KAISER.start(), *KAISER.end()) as f64 / 10.0
    }

    pub fn label(self) -> &'static str {
        match self {
            Window::Rectangular => "Rectangular",
            Window::Hann => "Hann",
            Window::Hamming => "Hamming",
            Window::BlackmanHarris => "Blackman-Harris",
            Window::FlatTop => "Flat top",
            Window::Kaiser(_) => "Kaiser",
        }
    }

    /// Weight of sample `i` of `n`.
    pub(crate) fn weight(self, i: usize, n: usize) -> f64 {
        let x = TAU * i as f64 / n as f64;
        let cos = |a: &[f64]| a.iter().enumerate().map(|(k, &a)| a * (k as f64 * x).cos()).sum::<f64>();
        match self {
            Window::Rectangular => 1.0,
            Window::Hann => cos(&[0.5, -0.5]),
            Window::Hamming => cos(&[0.54, -0.46]),
            Window::BlackmanHarris => cos(&[0.35875, -0.48829, 0.14128, -0.01168]),
            Window::FlatTop => cos(&[0.21557895, -0.41663158, 0.277263158, -0.083578947, 0.006947368]),
            Window::Kaiser(b) => {
                let beta = Window::beta(b);
                let off = 2.0 * i as f64 / n as f64 - 1.0;
                bessel_i0(beta * (1.0 - off * off).max(0.0).sqrt()) / bessel_i0(beta)
            }
        }
    }

    /// Half the width of a component's main peak, in bins of the unpadded record.
    fn lobe(self) -> f64 {
        match self {
            Window::Rectangular => 1.0,
            Window::Hann | Window::Hamming => 2.0,
            Window::BlackmanHarris => 4.0,
            Window::FlatTop => 5.0,
            // Where its transform first passes through zero.
            Window::Kaiser(b) => (1.0 + (Window::beta(b) / PI).powi(2)).sqrt(),
        }
    }

    /// The most a component shows `k` record bins away from itself (beyond its main
    /// peak), as a part of its own amplitude.
    fn leakage(self, k: f64) -> f64 {
        match self {
            Window::Rectangular => 1.0 / (PI * k),
            Window::Hann => (1.0 / (PI * k * (k * k - 1.0))).min(0.027),
            Window::Hamming => (0.06 / k).min(0.0075),
            Window::BlackmanHarris => 3e-5,
            Window::FlatTop => 5e-5,
            Window::Kaiser(b) => {
                // The envelope of its sidelobes: at most 1 over the root, against a
                // main peak of sinh β over β.
                let beta = Window::beta(b);
                let root = ((PI * k).powi(2) - beta * beta).max(0.0).sqrt();
                (beta / beta.sinh() / root.max(1.0)).max(3e-5)
            }
        }
    }
}

#[derive(Clone)]
pub struct Spectrum {
    /// Width of one bin in hertz.
    pub bin_hz: f64,
    /// Level of each bin from 0 Hz to half the sample rate, in dB over 1 V (or 1 A) RMS.
    pub db: Vec<f32>,
    window: Window,
    /// Bins here for one bin of the record before it was padded.
    padding: f64,
    /// How many bins' worth of noise the window gathers into one.
    enbw: f64,
}

/// One frequency in the signal.
#[derive(Clone, Copy, Debug)]
pub struct Component {
    pub hz: f64,
    /// In dB, like the spectrum it comes from.
    pub db: f32,
}

/// What the levels of the dB scale are measured against. dBm and dBu are voltages
/// only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum DbUnit {
    /// dBV, or dBA for a current.
    #[default]
    Rms,
    /// Power into 50 Ω against 1 mW.
    Dbm,
    /// Voltage against 0.7746 V, the voltage of 1 mW into 600 Ω.
    Dbu,
}

impl DbUnit {
    pub const ALL: [DbUnit; 3] = [DbUnit::Rms, DbUnit::Dbm, DbUnit::Dbu];

    /// What to add to a level over 1 V or 1 A RMS, and the name of the result, for a
    /// channel in `unit`. A current has dBA only.
    pub fn scale(self, unit: &str) -> (f64, String) {
        match self {
            DbUnit::Dbm if unit == "V" => (10.0 * (1000.0f64 / 50.0).log10(), "dBm".into()),
            DbUnit::Dbu if unit == "V" => (-10.0 * 0.6f64.log10(), "dBu".into()),
            _ => (0.0, format!("dB{unit}")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DbUnit::Rms => "dBV / dBA",
            DbUnit::Dbm => "dBm (50 Ω)",
            DbUnit::Dbu => "dBu",
        }
    }
}

/// A level in dB as an RMS value in volts or amps.
pub fn linear(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// Lowest level reported, so that silence stays a number.
const FLOOR: f64 = 1e-9;

impl Spectrum {
    pub fn max_hz(&self) -> f64 {
        self.bin_hz * (self.db.len() - 1) as f64
    }

    /// Level of the bin nearest a frequency.
    pub fn level_at(&self, hz: f64) -> f32 {
        self.db[((hz / self.bin_hz).round().max(0.0) as usize).min(self.db.len() - 1)]
    }

    /// Frequency and level of the strongest component, away from 0 Hz.
    pub fn peak(&self) -> Option<(f64, f32)> {
        // The first bins belong to the DC level once a window is applied.
        const SKIP: usize = 6;
        let (i, &level) = self.db.iter().enumerate().skip(SKIP).max_by(|a, b| a.1.total_cmp(b.1))?;
        Some((self.refined(i), level))
    }

    /// Frequency of a peak at bin `i`, estimated between bins from its neighbours.
    fn refined(&self, i: usize) -> f64 {
        let mut shift = 0.0;
        if i > 0 && i + 1 < self.db.len() {
            let (a, b, c) = (self.db[i - 1] as f64, self.db[i] as f64, self.db[i + 1] as f64);
            let curve = a - 2.0 * b + c;
            if curve < 0.0 {
                shift = (0.5 * (a - c) / curve).clamp(-0.5, 0.5);
            }
        }
        (i as f64 + shift) * self.bin_hz
    }

    /// The first bin clear of 0 Hz's main lobe.
    fn first_bin(&self) -> usize {
        (self.window.lobe() * self.padding).ceil() as usize
    }

    /// The level of a bin that holds only noise, in the spectrum's dB: the median
    /// above 0 Hz's main lobe, as most bins hold only noise.
    pub fn noise_floor(&self) -> Option<f32> {
        let first = self.first_bin();
        if first + 1 >= self.db.len() {
            return None;
        }
        let mut sorted = self.db[first..].to_vec();
        let middle = sorted.len() / 2;
        Some(*sorted.select_nth_unstable_by(middle, f32::total_cmp).1)
    }

    /// Up to `most` separate frequencies, strongest first, without 0 Hz. Left out are
    /// peaks that the window could have made from a stronger one, peaks close to the
    /// noise and anything more than `RANGE_DB` below the strongest.
    pub fn components(&self, most: usize) -> Vec<Component> {
        const RANGE_DB: f32 = 60.0;
        const ABOVE_NOISE_DB: f32 = 15.0;
        let lobe = self.window.lobe();
        let first = self.first_bin();
        let Some(noise) = self.noise_floor() else { return Vec::new() };
        let strongest = self.db[first..].iter().copied().fold(f32::MIN, f32::max);
        let least = (strongest - RANGE_DB).max(noise + ABOVE_NOISE_DB);
        let mut peaks: Vec<usize> = (first..self.db.len())
            .filter(|&i| {
                let v = self.db[i];
                v >= least && v > self.db[i - 1] && self.db.get(i + 1).is_none_or(|&next| v >= next)
            })
            .collect();
        peaks.sort_by(|&a, &b| self.db[b].total_cmp(&self.db[a]));
        // The DC level leaks into its surroundings like any other component.
        let mut found = vec![0];
        for i in peaks {
            if found.len() > most {
                break;
            }
            let mut leaked = 0.0;
            let separate = found.iter().all(|&j: &usize| {
                let k = i.abs_diff(j) as f64 / self.padding;
                if k >= lobe {
                    leaked += linear(self.db[j] as f64) * self.window.leakage(k);
                }
                k >= lobe
            });
            if separate && linear(self.db[i] as f64) > 1.5 * leaked {
                found.push(i);
            }
        }
        found[1..].iter().map(|&i| Component { hz: self.refined(i), db: self.db[i] }).collect()
    }
}

/// How far below the strongest component a spectrum of an 8-bit converter can be
/// believed: below that, spurs of the converter itself are as likely as signal.
pub const RELIABLE_DB: f32 = 45.0;

/// `RELIABLE_DB` for a converter of `bits`: 8 bits measured on the VDS1022, and for
/// wider ones the same distance moved by the ideal quantiser's 6.02 dB a bit. That is
/// an estimate, not a measured spur level: no wider converter has been measured here.
pub fn reliable_db(bits: u8) -> f32 {
    RELIABLE_DB + 6.02 * (f32::from(bits) - 8.0)
}

impl Spectrum {
    /// Whether the peak nearest `hz` rises at least `excursion` dB above the lowest
    /// level on the way to anything higher, on both sides.
    pub fn stands_out(&self, hz: f64, excursion: f32) -> bool {
        let mut i = ((hz / self.bin_hz).round().max(0.0) as usize).min(self.db.len() - 1);
        // To the top of the peak.
        while i + 1 < self.db.len() && self.db[i + 1] > self.db[i] {
            i += 1;
        }
        while i > 0 && self.db[i - 1] > self.db[i] {
            i -= 1;
        }
        let top = self.db[i];
        let dip = |side: &mut dyn Iterator<Item = &f32>| {
            let mut low = top;
            for &v in side {
                if v > top {
                    break;
                }
                low = low.min(v);
            }
            low
        };
        let left = dip(&mut self.db[..i].iter().rev());
        let right = dip(&mut self.db[i + 1..].iter());
        top - left.max(right) >= excursion
    }

    /// The components that stand out by `excursion` dB, strongest first.
    pub fn markable(&self, most: usize, excursion: f32) -> Vec<Component> {
        let mut found = self.components(most);
        found.retain(|c| self.stands_out(c.hz, excursion));
        found
    }

    /// Which harmonic of `fundamental` a frequency is, 1 for itself.
    pub fn harmonic(&self, hz: f64, fundamental: f64) -> Option<u32> {
        let n = (hz / fundamental).round();
        // A bin or so of the unpadded record, and the error the fundamental brings.
        let slack = self.bin_hz * self.padding + 0.001 * hz;
        (n >= 1.0 && (hz - n * fundamental).abs() <= slack.min(0.25 * fundamental)).then_some(n as u32)
    }
}

impl Spectrum {
    /// The power between two frequencies as a mean square (V² or A²). A bin that lies
    /// partly inside counts by that part.
    pub fn power(&self, from: f64, to: f64) -> f64 {
        let (a, b) = (from / self.bin_hz + 0.5, to / self.bin_hz + 0.5);
        let first = a.max(0.0).floor() as usize;
        let last = (b.max(0.0).ceil() as usize).min(self.db.len());
        let sum: f64 = (first..last)
            .map(|k| {
                let inside = (b.min(k as f64 + 1.0) - a.max(k as f64)).max(0.0);
                inside * 10f64.powf(self.db[k] as f64 / 10.0)
            })
            .sum();
        sum / self.enbw
    }

    /// The occupied bandwidth: the stretch between two frequencies that holds
    /// `fraction` of the power between `from` and `to`, with half of the rest on
    /// either side. What belongs to 0 Hz is left out.
    pub fn occupied(&self, from: f64, to: f64, fraction: f64) -> Option<(f64, f64)> {
        let from = from.max((self.window.lobe() * self.padding).ceil() * self.bin_hz);
        let to = to.min(self.max_hz());
        let total = self.power(from, to);
        if !(to > from && total > 0.0) {
            return None;
        }
        // The frequency below which a part of the power lies, found by halving.
        let at = |part: f64| {
            let (mut lo, mut hi) = (from, to);
            for _ in 0..40 {
                let middle = (lo + hi) / 2.0;
                if self.power(from, middle) < part * total { lo = middle } else { hi = middle }
            }
            (lo + hi) / 2.0
        };
        let outside = (1.0 - fraction.clamp(0.0, 1.0)) / 2.0;
        Some((at(outside), at(1.0 - outside)))
    }
}

/// The channel whose power is measured, with the one on either side.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelSetup {
    pub on: bool,
    /// Its middle and width in hertz.
    pub centre: f64,
    pub width: f64,
    /// From its middle to that of an adjacent channel, which is as wide.
    pub spacing: f64,
    /// The part of the power the occupied bandwidth holds, in percent.
    pub percent: f64,
}

impl Default for ChannelSetup {
    fn default() -> Self {
        ChannelSetup { on: false, centre: 1000.0, width: 500.0, spacing: 1000.0, percent: 99.0 }
    }
}

impl ChannelSetup {
    pub fn sanitize(&mut self) {
        let within = |v: f64, d: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.centre = within(self.centre, 1000.0, 0.0, 1e9);
        self.width = within(self.width, 500.0, 1e-3, 1e9);
        self.spacing = within(self.spacing, 1000.0, 1e-3, 1e9);
        self.percent = within(self.percent, 99.0, 50.0, 99.99);
    }

    /// The edges of the channel `side` places away: -1 below, 0 itself, 1 above.
    pub fn band(&self, side: i32) -> (f64, f64) {
        let middle = self.centre + side as f64 * self.spacing;
        (middle - self.width / 2.0, middle + self.width / 2.0)
    }

    /// Powers below, in and above the channel; `None` where a channel does not lie
    /// within the spectrum.
    pub fn powers(&self, s: &Spectrum) -> [Option<f64>; 3] {
        [-1, 0, 1].map(|side| {
            let (a, b) = self.band(side);
            (a >= 0.0 && b <= s.max_hz()).then(|| s.power(a, b))
        })
    }
}

/// What a spectrum shows over many captures.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TraceMode {
    /// The capture on screen.
    #[default]
    Live,
    /// The mean power of each bin.
    Average,
    PeakHold,
    MinHold,
}

impl TraceMode {
    pub const ALL: [TraceMode; 4] = [TraceMode::Live, TraceMode::Average, TraceMode::PeakHold, TraceMode::MinHold];

    pub fn label(self) -> &'static str {
        match self {
            TraceMode::Live => "Each capture",
            TraceMode::Average => "Average",
            TraceMode::PeakHold => "Peak hold",
            TraceMode::MinHold => "Min hold",
        }
    }
}

/// Spectra collected into one.
#[derive(Default)]
pub struct Hold {
    pub count: u64,
    mode: TraceMode,
    /// Power or level of each bin, as the mode needs.
    bins: Vec<f64>,
    /// The latest spectrum, whose frequency scale and window the result has.
    like: Option<Spectrum>,
}

impl Hold {
    pub fn clear(&mut self) {
        *self = Hold::default();
    }

    /// Add a spectrum. Another mode, window or frequency scale starts again.
    pub fn add(&mut self, mode: TraceMode, s: Spectrum) {
        let same = self.mode == mode
            && self
                .like
                .as_ref()
                .is_some_and(|l| l.bin_hz == s.bin_hz && l.db.len() == s.db.len() && l.window == s.window);
        if !same {
            self.clear();
            self.mode = mode;
        }
        let values = s.db.iter().map(|&db| match mode {
            TraceMode::Average => 10f64.powf(db as f64 / 10.0),
            _ => db as f64,
        });
        if self.count == 0 {
            self.bins = values.collect();
        } else {
            for (held, v) in self.bins.iter_mut().zip(values) {
                *held = match mode {
                    TraceMode::Live => v,
                    TraceMode::Average => *held + v,
                    TraceMode::PeakHold => held.max(v),
                    TraceMode::MinHold => held.min(v),
                };
            }
        }
        self.count += 1;
        self.like = Some(s);
    }

    pub fn result(&self, mode: TraceMode) -> Option<Spectrum> {
        let mut s = self.like.clone().filter(|_| self.mode == mode)?;
        for (db, &v) in s.db.iter_mut().zip(&self.bins) {
            *db = match mode {
                TraceMode::Average => (10.0 * (v / self.count as f64).max(FLOOR * FLOOR).log10()) as f32,
                _ => v as f32,
            };
        }
        Some(s)
    }
}

/// How clean a single tone is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub fundamental: f64,
    /// Harmonics 2 to 10 against the fundamental, as a ratio of amplitudes.
    pub thd: f64,
    /// Fundamental over everything but it, its harmonics and 0 Hz, in dB.
    pub snr: f64,
    /// Fundamental over everything but it and 0 Hz, in dB.
    pub sinad: f64,
    /// Fundamental over the strongest other peak, in dB.
    pub sfdr: f64,
}

/// Harmonics counted as distortion.
const HARMONICS: u32 = 10;

/// Effective bits for a signal-to-noise-and-distortion ratio, of a signal that fills
/// `fill` of the converter's range.
pub fn enob(sinad: f64, fill: f64) -> f64 {
    (sinad - 20.0 * fill.clamp(1e-6, 1.0).log10() - 1.76) / 6.02
}

/// The signal-to-noise ratio an ideal converter of `bits` gives a sine that fills `fill`
/// of its range.
pub fn ideal_snr(bits: u8, fill: f64) -> f64 {
    6.02 * f64::from(bits) + 1.76 + 20.0 * fill.clamp(1e-6, 1.0).log10()
}

/// Quality of the strongest tone in a record. A Blackman-Harris window is used,
/// whose leakage (about 90 dB down) lies far below what 8 bits can show; at 16 bits it is
/// the limit, and an ideal sine reads some 14.5 effective bits. `None` where no tone stands
/// clear of 0 Hz: the record has to hold several periods of it.
pub fn quality(d: &[f32], dt: f64) -> Option<Quality> {
    // Without its mean, so that what is strong near 0 Hz is slow signal.
    let mean = d.iter().filter(|v| v.is_finite()).map(|&v| v as f64).sum::<f64>() / d.len().max(1) as f64;
    let d: Vec<f32> = d.iter().map(|&v| (v as f64 - mean) as f32).collect();
    let s = spectrum(&d, dt, Window::BlackmanHarris)?;
    let reach = (s.window.lobe() * s.padding).ceil() as usize + 1;
    let n = s.db.len();
    if n <= 4 * reach {
        return None;
    }
    let power: Vec<f64> = s.db.iter().map(|&db| 10f64.powf(db as f64 / 10.0)).collect();
    let peak = (1..n).max_by(|&a, &b| power[a].total_cmp(&power[b]))?;
    // Too near 0 Hz to be told from it: fewer than about five periods.
    if peak <= reach {
        return None;
    }
    let fundamental = s.refined(peak);
    // What each bin belongs to: 0 Hz first, then the fundamental and its harmonics.
    let mut taken = vec![false; n];
    let take = |taken: &mut [bool], centre: usize| -> (f64, f64) {
        let (mut sum, mut top) = (0.0, 0.0f64);
        for i in centre.saturating_sub(reach)..(centre + reach + 1).min(n) {
            if !taken[i] {
                taken[i] = true;
                sum += power[i];
                top = top.max(power[i]);
            }
        }
        (sum, top)
    };
    take(&mut taken, 0);
    let (first, top) = take(&mut taken, peak);
    // The strongest thing apart from 0 Hz and the fundamental.
    let spur = (0..n).filter(|&i| !taken[i]).map(|i| power[i]).fold(0.0f64, f64::max);
    let sample_rate = 1.0 / dt;
    let mut harmonics = 0.0;
    for h in 2..=HARMONICS {
        // Above half the sample rate a harmonic folds back.
        let at = (fundamental * h as f64) % sample_rate;
        let at = at.min(sample_rate - at);
        harmonics += take(&mut taken, (at / s.bin_hz).round() as usize).0;
    }
    let (mut noise, mut counted) = (0.0, 0);
    for i in 0..n {
        if !taken[i] {
            noise += power[i];
            counted += 1;
        }
    }
    if counted == 0 || first <= 0.0 {
        return None;
    }
    // The noise under the peaks that were left out.
    let below_dc = reach + 1;
    noise *= (n - below_dc) as f64 / counted as f64;
    let db = |ratio: f64| 10.0 * ratio.max(1e-30).log10();
    Some(Quality {
        fundamental,
        thd: (harmonics / first).sqrt(),
        snr: db(first / noise.max(1e-30)),
        sinad: db(first / (noise + harmonics).max(1e-30)),
        sfdr: db(top / spur.max(1e-30)),
    })
}

/// Spectrum of samples taken `dt` seconds apart. The record is padded with zeros to
/// a power of two, which also draws the shape of the peaks more finely.
pub fn spectrum(d: &[f32], dt: f64, window: Window) -> Option<Spectrum> {
    if d.len() < 16 || dt <= 0.0 {
        return None;
    }
    let size = d.len().next_power_of_two();
    let mut re = vec![0.0; size];
    let mut im = vec![0.0; size];
    let (mut gain, mut squares) = (0.0, 0.0);
    for (i, &x) in d.iter().enumerate() {
        let w = window.weight(i, d.len());
        gain += w;
        squares += w * w;
        re[i] = if x.is_finite() { x as f64 * w } else { 0.0 };
    }
    fft(&mut re, &mut im);
    let db = (0..=size / 2)
        .map(|k| {
            // Half of a component sits at the negative frequency, except at both ends.
            let both_sides = if k == 0 || k == size / 2 { 1.0 } else { 2.0 / std::f64::consts::SQRT_2 };
            let rms = re[k].hypot(im[k]) / gain * both_sides;
            (20.0 * rms.max(FLOOR).log10()) as f32
        })
        .collect();
    let padding = size as f64 / d.len() as f64;
    let enbw = size as f64 * squares / (gain * gain);
    Some(Spectrum { bin_hz: 1.0 / (size as f64 * dt), db, window, padding, enbw })
}

/// The phase of the component at or beside `hz`: that of a cosine at time 0, in
/// degrees from -180 to 180. Sample 0 was taken at `t0`. The frequency is made exact
/// first, within half a step of the record, as any error in it turns the phase more
/// the further time 0 lies from the middle of the record.
pub fn phase_at(d: &[f32], t0: f64, dt: f64, window: Window, hz: f64) -> Option<f64> {
    let n = d.len();
    if n < 16 || dt <= 0.0 || !(hz > 0.0 && hz < 0.5 / dt) {
        return None;
    }
    // Without the mean, which would otherwise leak into low frequencies.
    let mean = d.iter().filter(|v| v.is_finite()).map(|&v| v as f64).sum::<f64>() / n as f64;
    let weighted: Vec<f64> = d
        .iter()
        .enumerate()
        .map(|(i, &x)| if x.is_finite() { (x as f64 - mean) * window.weight(i, n) } else { 0.0 })
        .collect();
    // The Fourier sum, with time counted from the first sample.
    let sum = |hz: f64| {
        let (s, c) = (-TAU * hz * dt).sin_cos();
        let (mut re, mut im, mut cos, mut sin) = (0.0, 0.0, 1.0, 0.0);
        for &v in &weighted {
            re += v * cos;
            im += v * sin;
            (cos, sin) = (cos * c - sin * s, cos * s + sin * c);
        }
        (re, im)
    };
    let power = |hz: f64| {
        let (re, im) = sum(hz);
        re * re + im * im
    };
    let half = 0.5 / (n as f64 * dt);
    let (mut lo, mut hi) = (hz - half, hz + half);
    // A golden section search: each step needs one new sum, and sixteen find the top
    // to a thousandth of the width, far finer than the phase can tell.
    const GOLDEN: f64 = 0.618_033_988_749_895;
    let (mut a, mut b) = (hi - GOLDEN * (hi - lo), lo + GOLDEN * (hi - lo));
    let (mut at_a, mut at_b) = (power(a), power(b));
    for _ in 0..16 {
        if at_a < at_b {
            (lo, a, at_a) = (a, b, at_b);
            b = lo + GOLDEN * (hi - lo);
            at_b = power(b);
        } else {
            (hi, b, at_b) = (b, a, at_a);
            a = hi - GOLDEN * (hi - lo);
            at_a = power(a);
        }
    }
    let exact = (lo + hi) / 2.0;
    let (re, im) = sum(exact);
    let degrees = im.atan2(re).to_degrees() - 360.0 * (exact * t0).fract();
    Some((degrees + 180.0).rem_euclid(360.0) - 180.0)
}

/// A narrow span of a spectrum in steps of any size.
pub struct Zoomed {
    pub from: f64,
    /// Hertz from one level to the next.
    pub step: f64,
    /// Levels in dB, as in `Spectrum`.
    pub db: Vec<f32>,
}

impl Zoomed {
    /// The level at a frequency of the span.
    pub fn level_at(&self, hz: f64) -> Option<f32> {
        let i = ((hz - self.from) / self.step).round();
        (i >= 0.0).then(|| self.db.get(i as usize).copied()).flatten()
    }

    /// Frequency and level of the highest place, estimated between the steps.
    pub fn peak(&self) -> Option<(f64, f32)> {
        let (i, &level) = self.db.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        let mut shift = 0.0;
        if i > 0 && i + 1 < self.db.len() {
            let (a, b, c) = (self.db[i - 1] as f64, level as f64, self.db[i + 1] as f64);
            if a - 2.0 * b + c < 0.0 {
                shift = (0.5 * (a - c) / (a - 2.0 * b + c)).clamp(-0.5, 0.5);
            }
        }
        Some((self.from + (i as f64 + shift) * self.step, level))
    }
}

/// The spectrum from `from` to `until` hertz at `points` places, by the chirp-Z
/// transform. The steps can be as fine as wished; how close two components may be and
/// still show as two stays what the length of the record allows.
pub fn zoom(d: &[f32], dt: f64, window: Window, from: f64, until: f64, points: usize) -> Option<Zoomed> {
    if d.len() < 16 || dt <= 0.0 || points < 2 || !(until > from && from >= 0.0) {
        return None;
    }
    let n = d.len();
    let step = (until - from) / (points - 1) as f64;
    let size = (n + points - 1).next_power_of_two();
    // Half the angle between neighbouring places, per sample: a chirp's phase is this
    // times the square of the sample number, kept within a turn to stay exact.
    let half = step * dt / 2.0;
    let chirp = |k: usize| {
        let turns = (half * (k as f64) * (k as f64)).fract();
        (TAU * turns).sin_cos()
    };
    let (mut re, mut im) = (vec![0.0; size], vec![0.0; size]);
    let mut gain = 0.0;
    for (i, &x) in d.iter().enumerate() {
        let w = window.weight(i, n);
        gain += w;
        let x = if x.is_finite() { x as f64 * w } else { 0.0 };
        // Shifted down by `from`, and by the chirp.
        let (cs, cc) = chirp(i);
        let (s, c) = (TAU * (from * dt * i as f64).fract()).sin_cos();
        let (c, s) = (c * cc - s * cs, -(s * cc + c * cs));
        (re[i], im[i]) = (x * c, x * s);
    }
    // The chirp it is convolved with, over the lags -(n - 1) to points - 1.
    let (mut wr, mut wi) = (vec![0.0; size], vec![0.0; size]);
    for k in 0..n.max(points) {
        let (s, c) = chirp(k);
        if k < points {
            (wr[k], wi[k]) = (c, s);
        }
        if k > 0 && k < n {
            (wr[size - k], wi[size - k]) = (c, s);
        }
    }
    fft(&mut re, &mut im);
    fft(&mut wr, &mut wi);
    for k in 0..size {
        // The product, conjugated: a forward transform then undoes it.
        let (a, b) = (re[k] * wr[k] - im[k] * wi[k], re[k] * wi[k] + im[k] * wr[k]);
        (re[k], im[k]) = (a, -b);
    }
    fft(&mut re, &mut im);
    let db = (0..points)
        .map(|k| {
            let amplitude = re[k].hypot(im[k]) / size as f64;
            let hz = from + k as f64 * step;
            // As in `spectrum`: half of a component sits at the negative frequency.
            let both_sides = if hz == 0.0 { 1.0 } else { std::f64::consts::SQRT_2 };
            (20.0 * (amplitude / gain * both_sides).max(FLOOR).log10()) as f32
        })
        .collect();
    Some(Zoomed { from, step, db })
}

/// In-place radix-2 FFT; the length must be a power of two.
pub(crate) fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    // Bit-reversed order.
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let step = -2.0 * PI / len as f64;
        for k in 0..len / 2 {
            let (s, c) = (step * k as f64).sin_cos();
            for a in (k..n).step_by(len) {
                let b = a + len / 2;
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;

    fn tone(n: usize, freq: f64, amplitude: f64, offset: f64) -> Vec<f32> {
        (0..n).map(|i| (offset + amplitude * (TAU * freq * i as f64 * DT).sin()) as f32).collect()
    }

    #[test]
    fn the_noise_floor_follows_the_noise_not_the_tone() {
        // Noise of a known size, the same each time.
        let mut seed = 12345u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f64 / (1u32 << 24) as f64 - 0.5
        };
        let shake: Vec<f64> = (0..5000).map(|_| noise()).collect();
        let floor = |size: f64, tone: f64| {
            let d: Vec<f32> = tone_plus(&shake, size, tone);
            spectrum(&d, DT, Window::Hann).unwrap().noise_floor().unwrap()
        };
        let quiet = floor(0.001, 1.0);
        // Ten times the noise is 20 dB higher; the tone's size does not move it.
        assert!((floor(0.01, 1.0) - quiet - 20.0).abs() < 1.0, "{} {quiet}", floor(0.01, 1.0));
        assert!((floor(0.001, 0.1) - quiet).abs() < 1.0);
        let s = spectrum(&tone_plus(&shake, 0.001, 1.0), DT, Window::Hann).unwrap();
        assert!(s.peak().unwrap().1 - quiet > 50.0);
        assert!(spectrum(&[0.0; 4], DT, Window::Hann).is_none_or(|s| s.noise_floor().is_none()));
    }

    fn tone_plus(shake: &[f64], size: f64, amplitude: f64) -> Vec<f32> {
        shake
            .iter()
            .enumerate()
            .map(|(i, n)| (amplitude * (TAU * 12_345.0 * i as f64 * DT).sin() + size * n) as f32)
            .collect()
    }

    #[test]
    fn kaiser_leaks_less_as_its_shape_number_rises() {
        // A tone between two bins, the worst case, seen 30 record bins away.
        let n = 4096;
        let d = tone(n, 100.5 / (n as f64 * DT), 1.0, 0.0);
        let far = |b: u8| {
            let s = spectrum(&d, DT, Window::Kaiser(b)).unwrap();
            let peak = s.peak().unwrap();
            assert!((peak.0 - 100.5 / (n as f64 * DT)).abs() < 0.1 * s.bin_hz, "{b}: {}", peak.0);
            assert_eq!(s.components(5).len(), 1, "{b}");
            s.level_at(130.5 / (n as f64 * DT)) - peak.1
        };
        assert!(far(20) < -40.0 && far(86) < far(50) - 20.0 && far(86) < -85.0, "{} {} {}", far(20), far(50), far(86));
        // β 0 would be rectangular; the least on offer is still a window.
        assert!(Window::Kaiser(0).weight(0, 100) < 0.5 && (Window::Kaiser(86).weight(50, 100) - 1.0).abs() < 1e-12);
        assert!((bessel_i0(1.0) - 1.266_065_877_752).abs() < 1e-10);
    }

    #[test]
    fn phase_is_that_of_a_cosine_at_time_zero() {
        // 12.34 periods in the record, so that the frequency lies between two steps,
        // and the trigger a third of the way in.
        let (n, hz) = (4000, 3085.0);
        let t0 = -1300.0 * DT;
        for (want, window) in [(0.0, Window::Hann), (-90.0, Window::Rectangular), (135.0, Window::KAISER_DEFAULT)] {
            let d: Vec<f32> = (0..n)
                .map(|i| (0.3 + (TAU * hz * (t0 + i as f64 * DT) + f64::to_radians(want)).cos()) as f32)
                .collect();
            let near = spectrum(&d, DT, window).unwrap().peak().unwrap().0;
            let got = phase_at(&d, t0, DT, window, near).unwrap();
            // The rectangular window lets the mirror frequency in the most.
            assert!(((got - want + 180.0).rem_euclid(360.0) - 180.0).abs() < 2.0, "{window:?}: {got} for {want}");
        }
        assert!(phase_at(&[0.0; 8], 0.0, DT, Window::Hann, 100.0).is_none());
        assert!(phase_at(&[0.0; 100], 0.0, DT, Window::Hann, 0.0).is_none());
    }

    #[test]
    fn channel_power_and_occupied_bandwidth() {
        // Two tones of 1 V and 0.1 V peak.
        let n = 5000;
        let d: Vec<f32> =
            tone(n, 50_000.0, 1.0, 0.2).iter().zip(tone(n, 80_000.0, 0.1, 0.0)).map(|(&a, b)| a + b).collect();
        for window in Window::ALL {
            let s = spectrum(&d, DT, window).unwrap();
            let ch = ChannelSetup { on: true, centre: 50_000.0, width: 10_000.0, spacing: 30_000.0, percent: 99.0 };
            let [below, main, above] = ch.powers(&s).map(Option::unwrap);
            // Half the square of the peak, and the neighbour 20 dB down.
            let tolerance = if window == Window::Rectangular { 0.02 } else { 0.002 };
            assert!((main - 0.5).abs() < tolerance, "{window:?}: {main}");
            assert!((10.0 * (above / main).log10() + 20.0).abs() < 0.5, "{window:?}: {above}");
            assert!(below < 1e-3, "{window:?}: {below}");
            // 99 % of 1.01 parts holds the strong tone only to its upper skirt, 99.9 %
            // reaches the weak one. The level at 0 Hz is left out.
            // The rectangular window leaks too far to say how wide anything is.
            if window != Window::Rectangular {
                let (a, b) = s.occupied(0.0, 200_000.0, 0.999).unwrap();
                assert!(a > 40_000.0 && a <= 50_100.0 && b > 79_000.0 && b < 90_000.0, "{window:?}: {a} {b}");
                let (a, b) = s.occupied(0.0, 200_000.0, 0.9).unwrap();
                assert!(a > 49_000.0 && b < 51_000.0, "{window:?}: {a} {b}");
            }
        }
        let s = spectrum(&d, DT, Window::Hann).unwrap();
        let ch = ChannelSetup { centre: 1000.0, width: 500.0, spacing: 5000.0, ..Default::default() };
        assert!(ch.powers(&s)[0].is_none() && ch.powers(&s)[1].is_some());
    }

    #[test]
    fn db_units_are_offsets_from_dbv() {
        // 1 V RMS is 20 mW into 50 ohms.
        let (offset, name) = DbUnit::Dbm.scale("V");
        assert!((offset - 13.0103).abs() < 1e-3 && name == "dBm");
        // 0.7746 V RMS is 0 dBu.
        let (offset, name) = DbUnit::Dbu.scale("V");
        assert!((20.0 * 0.774597f64.log10() + offset).abs() < 1e-3 && name == "dBu");
        assert_eq!(DbUnit::Rms.scale("V"), (0.0, "dBV".into()));
        assert_eq!(DbUnit::Dbm.scale("A"), (0.0, "dBA".into()));
    }

    #[test]
    fn zoom_matches_the_direct_sum() {
        let d = tone(1000, 12_345.0, 1.5, 0.2);
        let z = zoom(&d, DT, Window::Hann, 11_000.0, 13_500.0, 301).unwrap();
        assert!((z.step - 2500.0 / 300.0).abs() < 1e-9);
        for k in [0, 1, 150, 161, 300] {
            let hz = z.from + k as f64 * z.step;
            let (mut re, mut im, mut gain) = (0.0, 0.0, 0.0);
            for (i, &x) in d.iter().enumerate() {
                let w = Window::Hann.weight(i, d.len());
                let (s, c) = (TAU * hz * i as f64 * DT).sin_cos();
                (re, im, gain) = (re + x as f64 * w * c, im - x as f64 * w * s, gain + w);
            }
            let want = 20.0 * (f64::hypot(re, im) / gain * std::f64::consts::SQRT_2).log10();
            assert!((z.db[k] as f64 - want).abs() < 1e-3, "{k}: {} {want}", z.db[k]);
        }
        // The tone of 1.5 V amplitude, found between the record's 1 kHz bins.
        let (hz, level) = z.peak().unwrap();
        assert!((hz - 12_345.0).abs() < 5.0, "{hz}");
        assert!((level as f64 - 20.0 * (1.5 / 2f64.sqrt()).log10()).abs() < 0.01, "{level}");
        assert_eq!(z.level_at(10_000.0), None);
        assert!(zoom(&d, DT, Window::Hann, 100.0, 100.0, 10).is_none());
    }

    #[test]
    fn fft_matches_the_direct_sum() {
        let x: Vec<f64> = (0..32).map(|i| ((i * 37 % 11) as f64) - 5.0).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; 32]);
        fft(&mut re, &mut im);
        for k in 0..32 {
            let angle = |i: usize| -TAU * (k * i) as f64 / 32.0;
            let sr: f64 = x.iter().enumerate().map(|(i, v)| v * angle(i).cos()).sum();
            let si: f64 = x.iter().enumerate().map(|(i, v)| v * angle(i).sin()).sum();
            assert!((re[k] - sr).abs() < 1e-9 && (im[k] - si).abs() < 1e-9, "bin {k}");
        }
    }

    #[test]
    fn a_one_volt_sine_reads_minus_3_dbv() {
        // 5000 samples like a scope record, frequency between bins.
        let d = tone(5000, 12_345.0, 1.0, 0.0);
        for (window, tolerance) in [
            (Window::FlatTop, 0.05),
            (Window::Hann, 1.5),
            (Window::Hamming, 1.8),
            (Window::BlackmanHarris, 1.0),
            (Window::Rectangular, 4.0),
        ] {
            let (hz, level) = spectrum(&d, DT, window).unwrap().peak().unwrap();
            assert!((level + 3.01).abs() < tolerance, "{window:?}: {level}");
            assert!((hz - 12_345.0).abs() < 60.0, "{window:?}: {hz}");
        }
    }

    #[test]
    fn dc_reads_its_voltage_and_is_not_the_peak() {
        let s = spectrum(&tone(4096, 10_000.0, 0.1, 2.0), DT, Window::Hann).unwrap();
        assert!((s.db[0] - 6.02).abs() < 0.05, "{}", s.db[0]);
        assert!((s.peak().unwrap().0 - 10_000.0).abs() < 100.0);
    }

    #[test]
    fn components_are_the_tones_and_not_their_side_lobes() {
        // Two tones, the second 40 dB weaker, on a DC level. Frequencies between bins.
        let strong = tone(5000, 12_345.0, 1.0, 0.7);
        let weak = tone(5000, 61_234.0, 0.01, 0.0);
        let d: Vec<f32> = strong.iter().zip(&weak).map(|(a, b)| a + b).collect();
        for window in Window::ALL {
            let found = spectrum(&d, DT, window).unwrap().components(10);
            assert_eq!(found.len(), 2, "{window:?}: {found:?}");
            for (c, hz) in found.iter().zip([12_345.0, 61_234.0]) {
                assert!((c.hz - hz).abs() < 100.0, "{window:?}: {found:?}");
            }
        }
    }

    #[test]
    fn a_square_wave_has_its_odd_harmonics() {
        let d: Vec<f32> = (0..5000).map(|i| if i % 500 < 250 { 1.0 } else { -1.0 }).collect();
        for window in Window::ALL {
            let found = spectrum(&d, DT, window).unwrap().components(5);
            let orders: Vec<i64> = found.iter().map(|c| (c.hz / 2000.0).round() as i64).collect();
            assert_eq!(orders, [1, 3, 5, 7, 9], "{window:?}: {found:?}");
        }
    }

    #[test]
    fn silence_has_no_components() {
        assert!(spectrum(&[0.0; 1000], DT, Window::Hann).unwrap().components(10).is_empty());
        assert!(spectrum(&[1.5; 1000], DT, Window::Hann).unwrap().components(10).is_empty());
    }

    #[test]
    fn linear_levels() {
        assert!((linear(-3.0103) - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-5);
        let s = spectrum(&tone(4096, 10_000.0, 0.1, 2.0), DT, Window::Hann).unwrap();
        assert!((linear(s.level_at(0.0) as f64) - 2.0).abs() < 0.01);
    }

    #[test]
    fn frequency_axis() {
        let s = spectrum(&tone(1024, 1_000.0, 1.0, 0.0), DT, Window::Hann).unwrap();
        assert_eq!(s.db.len(), 513);
        assert!((s.max_hz() - 500_000.0).abs() < 1e-6);
        assert!(spectrum(&[0.0; 4], DT, Window::Hann).is_none());
    }

    /// A tone with harmonics of given parts, in 8-bit steps if `steps` is set.
    fn distorted(parts: &[(f64, f64)], steps: Option<f64>) -> Vec<f32> {
        (0..5000)
            .map(|i| {
                let t = i as f64 * DT;
                let v: f64 = parts.iter().map(|&(hz, a)| a * (TAU * hz * t).sin()).sum();
                steps.map_or(v, |q| (v / q).round() * q) as f32
            })
            .collect()
    }

    #[test]
    fn quality_of_a_tone_with_known_harmonics() {
        let d = distorted(&[(12_345.0, 1.0), (24_690.0, 0.01), (37_035.0, 0.003)], None);
        let q = quality(&d, DT).unwrap();
        let want = (0.01f64.powi(2) + 0.003f64.powi(2)).sqrt();
        assert!((q.fundamental - 12_345.0).abs() < 20.0);
        assert!((q.thd - want).abs() < 0.0003, "{q:?}");
        assert!((q.sfdr - 40.0).abs() < 0.5, "{q:?}");
        assert!((q.sinad + 20.0 * want.log10()).abs() < 0.3, "{q:?}");
        assert!(q.snr > 80.0, "{q:?}");
    }

    #[test]
    fn an_ideal_8_bit_sine_reads_about_8_effective_bits() {
        // Full range: 256 steps from peak to peak.
        let d = distorted(&[(12_345.7, 1.0)], Some(2.0 / 256.0));
        let q = quality(&d, DT).unwrap();
        assert!((q.sinad - ideal_snr(8, 1.0)).abs() < 1.5, "{q:?}");
        assert!((enob(q.sinad, 1.0) - 8.0).abs() < 0.25);
        // A quarter of the range loses two bits of ratio but not of the converter.
        let d = distorted(&[(12_345.7, 0.25)], Some(2.0 / 256.0));
        let q = quality(&d, DT).unwrap();
        assert!((q.sinad - ideal_snr(8, 0.25)).abs() < 2.5, "{q:?}");
        assert!((enob(q.sinad, 0.25) - 8.0).abs() < 0.4);
    }

    #[test]
    fn the_ideal_figures_follow_the_depth() {
        // Six dB a bit, from the 8 bits measured.
        assert!((ideal_snr(16, 1.0) - ideal_snr(8, 1.0) - 48.16).abs() < 1e-9);
        assert_eq!(reliable_db(8), RELIABLE_DB);
        assert!((reliable_db(16) - RELIABLE_DB - 48.16).abs() < 1e-3);
        // A 12-bit sine reads about 12 effective bits. At 16 the window is the limit: a
        // perfect 16-bit sine reads some 14.5, because Blackman-Harris leaks about 90 dB.
        let d = distorted(&[(12_345.7, 1.0)], Some(2.0 / 4096.0));
        let q = quality(&d, DT).unwrap();
        assert!((enob(q.sinad, 1.0) - 12.0).abs() < 0.4, "{q:?}");
        let d = distorted(&[(12_345.7, 1.0)], Some(2.0 / 65536.0));
        let q = quality(&d, DT).unwrap();
        assert!((14.0..16.0).contains(&enob(q.sinad, 1.0)), "{q:?}");
    }

    #[test]
    fn a_record_of_a_period_or_two_has_no_quality() {
        for hz in [200.0, 400.0] {
            // A square wave of one or two periods in 5 ms.
            let d: Vec<f32> = (0..5000).map(|i| if (i as f64 * DT * hz).fract() < 0.5 { 3.0 } else { 0.0 }).collect();
            assert!(quality(&d, DT).is_none(), "{hz}");
        }
        // A tone on a large offset is found all the same.
        let d: Vec<f32> = tone(5000, 12_345.0, 0.01, 3.0);
        assert!((quality(&d, DT).unwrap().fundamental - 12_345.0).abs() < 20.0);
    }

    #[test]
    fn harmonics_are_numbered_and_small_bumps_do_not_stand_out() {
        let d = distorted(&[(10_000.0, 1.0), (30_000.0, 0.3), (47_300.0, 0.1)], None);
        let s = spectrum(&d, DT, Window::Hann).unwrap();
        let found = s.markable(10, 6.0);
        let numbers: Vec<Option<u32>> = found.iter().map(|c| s.harmonic(c.hz, found[0].hz)).collect();
        assert_eq!(numbers, [Some(1), Some(3), None], "{found:?}");
        assert!(s.stands_out(10_000.0, 40.0));
        // More than any peak rises.
        assert!(s.markable(10, 500.0).is_empty());
    }

    #[test]
    fn held_spectra_average_and_keep_extremes() {
        let at = |a: f64| spectrum(&tone(1000, 50_000.0, a, 0.0), DT, Window::FlatTop).unwrap();
        let level = |s: Spectrum| s.level_at(50_000.0);
        let mut hold = Hold::default();
        for (mode, want) in [
            // Mean power of 1 V and 0.5 V: 0.625 times that of 1 V.
            (TraceMode::Average, -3.01 + 10.0 * 0.625f32.log10()),
            (TraceMode::PeakHold, -3.01),
            (TraceMode::MinHold, -9.03),
        ] {
            hold.add(mode, at(1.0));
            hold.add(mode, at(0.5));
            assert_eq!(hold.count, 2);
            let got = level(hold.result(mode).unwrap());
            assert!((got - want).abs() < 0.1, "{mode:?}: {got} for {want}");
        }
        // Another record length starts again.
        hold.add(TraceMode::MinHold, spectrum(&tone(4000, 50_000.0, 1.0, 0.0), DT, Window::FlatTop).unwrap());
        assert_eq!(hold.count, 1);
        assert!(hold.result(TraceMode::Average).is_none());
    }
}

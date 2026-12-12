//! Self-test: where each range of both channels reads 0 V, and how much noise there
//! is, with nothing connected to the inputs or with both held at 0 V. A state machine
//! like auto set: captures in, settings out.

use crate::settings::MAX_CHANNELS;
use std::time::Duration;

use crate::acquisition::Frame;
use crate::settings::{Acquire, COUNTS_PER_DIV, ChannelSettings, Coupling, Settings, TrigKind, TrigMode, fmt_knob};

/// The zero line may be this many converter counts from 0 V (25 are a division).
pub const ZERO_LIMIT: f64 = 3.0;
/// And the noise this many counts RMS, or this many volts at the input where those
/// are more: at the finest ranges the noise of whatever holds the input shows.
pub const NOISE_LIMIT: f64 = 2.0;
pub const NOISE_FLOOR: f64 = 1.5e-3;

/// The noise a range may have, in counts.
fn noise_limit(range: f64) -> f64 {
    (NOISE_FLOOR * COUNTS_PER_DIV / range).max(NOISE_LIMIT)
}
/// Captures measured at each range.
const CAPTURES: usize = 3;
/// Time and captures to let pass after the relays have switched.
const SETTLE: f64 = 0.35;
const SKIP: u32 = 2;
/// 200 µs/div: 2 ms of samples at 2.5 MS/s.
const TDIV: f64 = 200e-6;

/// One channel at one range, in converter counts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub channel: usize,
    /// Volts per division.
    pub range: f64,
    /// The mean, from 0 V.
    pub zero: f64,
    /// The largest RMS about the mean of a capture, and the largest peak to peak.
    pub rms: f64,
    pub peak_to_peak: f64,
}

impl Row {
    pub fn passed(&self) -> bool {
        self.zero.abs() <= ZERO_LIMIT && self.rms <= noise_limit(self.range)
    }

    pub fn text(&self) -> String {
        // Volts at the input: the test sets the probe to x1.
        let volts = self.zero * self.range / COUNTS_PER_DIV;
        format!(
            "CH{} {}/div: zero {:+.1} counts ({}), noise {:.1} counts RMS, {:.0} peak to peak{}",
            self.channel + 1,
            fmt_knob(self.range, "V"),
            self.zero,
            crate::settings::fmt_si(volts, "V"),
            self.rms,
            self.peak_to_peak,
            if self.passed() { "" } else { "  FAIL" }
        )
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Report {
    pub rows: Vec<Row>,
}

impl Report {
    pub fn passed(&self) -> bool {
        !self.rows.is_empty() && self.rows.iter().all(Row::passed)
    }

    /// One line for the whole test.
    pub fn verdict(&self) -> String {
        let failed = self.rows.iter().filter(|r| !r.passed()).count();
        let worst = |get: fn(&Row) -> f64| self.rows.iter().map(get).fold(0.0, f64::max);
        let (zero, rms) = (worst(|r| r.zero.abs()), worst(|r| r.rms));
        let result = if self.passed() { "PASS".to_string() } else { format!("FAIL ({failed} of {})", self.rows.len()) };
        let floor = crate::settings::fmt_si(NOISE_FLOOR, "V");
        format!(
            "{result}: zero within {zero:.1} counts (limit {ZERO_LIMIT}), noise up to {rms:.1} counts RMS (limit \
             {NOISE_LIMIT}, or {floor} where that is more)"
        )
    }
}

pub struct SelfTest {
    /// The settings to return to.
    pub original: Settings,
    /// The settings captures must be taken with right now.
    pub wanted: Settings,
    since: Duration,
    skip: u32,
    taken: usize,
    /// Per channel: sum of means, and the largest RMS and peak to peak so far.
    sums: [(f64, f64, f64); MAX_CHANNELS],
    report: Report,
}

pub enum Step {
    Wait,
    Apply(Settings),
    /// Finished: the settings to return to, and what was found.
    Done(Settings, Report),
}

/// The settings of the test at one of the scope's ranges.
fn at_range(from: Settings, range: usize) -> Settings {
    let limits = from.limits;
    let mut s =
        Settings { source: from.source, limits, time_per_div: limits.time_at_least(TDIV), ..Settings::default() };
    (s.hpos, s.acquire, s.average) = (0.5, Acquire::Sample, 1);
    (s.trigger.mode, s.trigger.kind, s.trigger.level) = (TrigMode::Auto, TrigKind::Edge, 0.0);
    let volts_per_div = limits.volts()[range];
    s.ch = std::array::from_fn(|c| ChannelSettings {
        volts_per_div,
        coupling: Coupling::DC,
        on: c < limits.channels(),
        ..ChannelSettings::default()
    });
    s.fit();
    s
}

impl SelfTest {
    /// `now` is any steadily increasing clock.
    pub fn start(current: Settings, now: Duration) -> SelfTest {
        SelfTest {
            original: current,
            wanted: at_range(current, 0),
            since: now,
            skip: SKIP,
            taken: 0,
            sums: Default::default(),
            report: Report::default(),
        }
    }

    /// How far it is, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.report.rows.len() as f32 / (self.original.limits.channels() * self.original.limits.volts().len()) as f32
    }

    /// When to give up: captures stopped coming.
    pub fn deadline(&self) -> Duration {
        self.since + Duration::from_secs(10)
    }

    /// Look at a new capture.
    pub fn frame(&mut self, f: &Frame, now: Duration) -> Step {
        if f.settings != self.wanted {
            return Step::Wait;
        }
        if self.skip > 0 || now.saturating_sub(self.since) < Duration::from_secs_f64(SETTLE) {
            self.skip = self.skip.saturating_sub(1);
            return Step::Wait;
        }
        let range = self.wanted.ch[0].volts_per_div;
        let count = range / COUNTS_PER_DIV;
        let channels = self.wanted.channels();
        for c in 0..channels {
            let Some(d) = f.ch[c].as_ref().filter(|d| !d.is_empty()) else { return Step::Wait };
            let n = d.len() as f64;
            let mean = d.iter().map(|&v| v as f64).sum::<f64>() / n;
            let rms = (d.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n).sqrt();
            let (low, high) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let sums = &mut self.sums[c];
            sums.0 += mean / count;
            sums.1 = sums.1.max(rms / count);
            sums.2 = sums.2.max((high - low) as f64 / count);
        }
        self.taken += 1;
        self.since = now;
        if self.taken < CAPTURES {
            return Step::Wait;
        }
        for (c, (zero, rms, peak_to_peak)) in std::mem::take(&mut self.sums).into_iter().enumerate().take(channels) {
            self.report.rows.push(Row { channel: c, range, zero: zero / CAPTURES as f64, rms, peak_to_peak });
        }
        let next = self.wanted.range(0) + 1;
        if next == self.wanted.limits.volts().len() {
            let mut report = std::mem::take(&mut self.report);
            // Within a channel they are in order already.
            report.rows.sort_by_key(|r| r.channel);
            return Step::Done(self.original, report);
        }
        (self.taken, self.skip) = (0, SKIP);
        self.wanted = at_range(self.original, next);
        Step::Apply(self.wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::VDIV;
    use crate::testutil::frame;

    /// Run on inputs that read `zero` counts with `noise` counts either way.
    fn run(zero: [f64; 2], noise: f64) -> (Report, Settings) {
        let mut original = Settings { average: 4, ..Settings::default() };
        original.ch[0].probe = 10.0;
        let mut test = SelfTest::start(original, Duration::ZERO);
        let mut s = test.wanted;
        for n in 1..1000 {
            let count = s.ch[0].vdiv() / COUNTS_PER_DIV;
            let ch: [Option<Vec<f32>>; MAX_CHANNELS] = std::array::from_fn(|c| {
                (c < 2).then(|| {
                    (0..100).map(|i| ((zero[c] + if i % 2 == 0 { noise } else { -noise }) * count) as f32).collect()
                })
            });
            match test.frame(&frame(s, ch), Duration::from_millis(n * 100)) {
                Step::Wait => {}
                Step::Apply(next) => s = next,
                Step::Done(back, report) => {
                    assert_eq!(back, original);
                    return (report, s);
                }
            }
        }
        panic!("never done");
    }

    #[test]
    fn every_range_of_both_channels_is_measured() {
        let (report, last) = run([0.5, -1.0], 1.0);
        assert!(report.passed(), "{}", report.verdict());
        assert_eq!(report.rows.len(), 2 * VDIV.len());
        assert_eq!((last.ch[0].volts_per_div, last.ch[1].probe, last.average), (5.0, 1.0, 1));
        let r = report.rows[VDIV.len() + 3];
        assert!((r.channel, r.range) == (1, 0.05));
        assert!((r.zero + 1.0).abs() < 1e-3 && (r.rms - 1.0).abs() < 1e-3 && (r.peak_to_peak - 2.0).abs() < 1e-3);
        assert!(r.text().starts_with("CH2 50 mV/div: zero -1.0 counts"), "{}", r.text());
    }

    #[test]
    fn a_zero_line_off_and_noise_fail() {
        let (report, _) = run([0.0, 4.0], 0.2);
        assert!(!report.passed() && report.rows.iter().filter(|r| !r.passed()).all(|r| r.channel == 1));
        assert!(report.verdict().starts_with("FAIL (10 of 20)"), "{}", report.verdict());
        // 2.5 counts are within 1.5 mV at 5 and 10 mV/div, and noise beyond that.
        let noisy = run([0.0; 2], 4.5).0;
        let passed: Vec<f64> = noisy.rows.iter().filter(|r| r.passed()).map(|r| r.range).collect();
        assert_eq!(passed, [0.005, 0.005]);
        assert!(!Report::default().passed());
    }
}

//! Charge counting: the current through a shunt on CH1 added up over time, and with
//! the voltage on CH2 the energy too.
//!
//! Read without gaps, every sample counts and the time is the scope's. From captures,
//! the mean of each one stands for the time since the one before, and the share of
//! that time which was really seen is kept.

use crate::acquisition::{Frame, SourceKind, clock_text};
use crate::settings::MAX_CHANNELS;
use crate::settings::{COUNTS_PER_DIV, ChannelSettings, Coupling, Settings};

/// Seconds from one point of the curves to the next, to begin with.
const EVERY: f64 = 0.2;
/// Points of the curves kept in memory; with more, every other one goes.
const MOST_ROWS: usize = 20_000;
/// The converter ends at this many counts.
const ENDS: f64 = 125.0;
/// The reading shown, and taken as the zero, is the mean over this many seconds.
const READING: f64 = 0.5;
/// Seen less than this part of the time, the count is called an estimate.
const WHOLE: f64 = 0.995;

/// Sums over the time counted, as read: the zero is taken off when they are shown.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Sums {
    /// Seconds counted, and of them seen by the scope.
    time: f64,
    seen: f64,
    amp_s: f64,
    /// Seconds with a voltage reading, and over them volts, amps and watts added up.
    volt_time: f64,
    volt_s: f64,
    volt_amp_s: f64,
    joule: f64,
    /// Seconds in which the current went beyond the converter's range.
    clipped: f64,
}

/// What a stretch of samples says.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Means {
    amps: f64,
    /// Mean volts, and mean of volts times amps.
    volts: Option<(f64, f64)>,
    clipped: bool,
}

fn means(ch: &ChannelSettings, per_div: f64, i: &[f32], v: Option<&[f32]>) -> Option<Means> {
    // A channel showing amps has done the division already.
    let per_amp = if ch.current { 1.0 } else { ch.volts_per_amp };
    let (lo, hi) = {
        let ends = ENDS * per_div / COUNTS_PER_DIV;
        let (a, b) = (ch.volts_at(-ends, per_div), ch.volts_at(ends, per_div));
        // Half a step inside, for the rounding of the samples.
        let room = (a - b).abs() / ENDS / 4.0;
        (a.min(b) + room, a.max(b) - room)
    };
    let mut n = 0;
    let (mut amps, mut volts, mut watts) = (0.0, 0.0, 0.0);
    let mut clipped = false;
    let v = v.filter(|v| v.len() == i.len());
    for (k, &x) in i.iter().enumerate() {
        let u = v.map_or(0.0, |v| v[k] as f64);
        let x = x as f64;
        if !x.is_finite() || !u.is_finite() {
            continue;
        }
        clipped |= x <= lo || x >= hi;
        let a = x / per_amp;
        (n, amps, volts, watts) = (n + 1, amps + a, volts + u, watts + u * a);
    }
    (n > 0).then(|| {
        let n = n as f64;
        Means { amps: amps / n, volts: v.map(|_| (volts / n, watts / n)), clipped }
    })
}

/// The current and voltage of the moment, as read.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reading {
    pub amps: f64,
    pub volts: Option<f64>,
}

/// An offset to take off the current, and the channel settings it was read with.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Zero {
    amps: f64,
    ch: ChannelSettings,
}

/// One point of the curves: the sums up to a moment.
#[derive(Clone, Copy, Debug)]
struct Row {
    /// Seconds since 1970.
    at: f64,
    sums: Sums,
}

/// A point of the curves as it is shown.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    /// Seconds since 1970, and seconds counted.
    pub at: f64,
    pub time: f64,
    /// Means since the point before.
    pub amps: f64,
    pub volts: Option<f64>,
    /// Counted since the start.
    pub amp_hours: f64,
    pub watt_hours: Option<f64>,
    /// Part of the time since the start that was seen.
    pub seen: f64,
}

/// What the count has come to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Total {
    pub time: f64,
    pub seen: f64,
    pub amp_hours: f64,
    pub watt_hours: Option<f64>,
    pub clipped: bool,
}

impl Total {
    /// Part of the time counted that the scope saw.
    pub fn share(&self) -> f64 {
        if self.time > 0.0 { (self.seen / self.time).min(1.0) } else { 1.0 }
    }

    pub fn is_estimate(&self) -> bool {
        self.share() < WHOLE
    }
}

#[derive(Default)]
pub struct Charge {
    pub running: bool,
    sums: Sums,
    rows: Vec<Row>,
    /// Seconds counted from one row to the next.
    every: f64,
    /// When something was last added, to know how long the next capture stands for.
    last: Option<f64>,
    /// What the count is from: another source is not mixed in.
    source: Option<SourceKind>,
    /// Another source than the count's is being read.
    pub other_source: bool,
    zero: Option<Zero>,
    /// Missing samples' time waiting for samples to stand for it.
    owed: f64,
    /// The reading being collected: seconds, seconds with volts, and the sums.
    window: (f64, f64, f64, f64),
    reading: Option<Reading>,
    /// CH1 as last read, and when.
    ch: Option<(ChannelSettings, f64)>,
}

impl Charge {
    pub fn start(&mut self) {
        self.running = true;
        self.sums = Sums::default();
        self.rows.clear();
        self.every = EVERY;
        self.last = None;
        self.source = None;
        self.owed = 0.0;
        self.other_source = false;
    }

    pub fn stop(&mut self) {
        if self.running {
            let at = self.ch.map_or(0.0, |c| c.1);
            self.push_row(at);
        }
        self.running = false;
    }

    /// Nothing is being read: what passes until the next reading is not counted.
    pub fn pause(&mut self) {
        self.last = None;
        self.owed = 0.0;
        self.window = Default::default();
        self.reading = None;
    }

    pub fn reading(&self) -> Option<Reading> {
        self.reading.map(|r| Reading { amps: r.amps - self.offset(), ..r })
    }

    /// Take the current of the moment as zero. False while there is no reading.
    pub fn set_zero(&mut self) -> bool {
        let Some((r, (ch, _))) = self.reading.zip(self.ch) else { return false };
        self.zero = Some(Zero { amps: r.amps, ch });
        true
    }

    pub fn clear_zero(&mut self) {
        self.zero = None;
    }

    pub fn zero(&self) -> Option<f64> {
        self.zero.map(|z| z.amps)
    }

    fn offset(&self) -> f64 {
        self.zero.map_or(0.0, |z| z.amps)
    }

    /// Whether the zero was read with other settings of CH1 than `ch`, so that the
    /// offset may be another now.
    pub fn zero_is_stale(&self, ch: &ChannelSettings) -> bool {
        self.zero.is_some_and(|z| {
            let key = |c: &ChannelSettings| (c.volts_per_div, c.coupling, c.probe, c.volts_per_amp, c.invert);
            key(&z.ch) != key(ch)
        })
    }

    /// Samples read without gaps, with `lost` missing before them. `at` is when they
    /// arrived.
    pub fn add_stream(
        &mut self,
        s: &Settings,
        source: SourceKind,
        ch: [Option<&[f32]>; MAX_CHANNELS],
        lost: u64,
        at: f64,
    ) {
        let rate = s.sample_rate();
        let n = ch[0].map_or(0, <[f32]>::len);
        self.owed += lost as f64 / rate;
        if ch[0].is_none() {
            self.pause();
            return;
        }
        if n == 0 {
            return;
        }
        let seen = n as f64 / rate;
        let span = seen + std::mem::take(&mut self.owed);
        let v = ch[1].filter(|_| !s.ch[1].current);
        self.add(s, source, ch[0].unwrap_or_default(), v, (span, seen), at);
    }

    /// A capture, where the signal is not read without gaps.
    pub fn add_capture(&mut self, f: &Frame) {
        let s = &f.settings;
        let Some((_, i)) = f.on_screen(0).filter(|(_, d)| !d.is_empty()) else {
            self.pause();
            return;
        };
        let v = f.on_screen(1).map(|(_, d)| d).filter(|v| v.len() == i.len() && !s.ch[1].current);
        let length = i.len() as f64 * f.dt;
        let since = self.last.map(|t| (f.time - t).max(0.0));
        let span = since.unwrap_or(length);
        // Of a moving trace only what is new since the last one.
        let n = match since {
            Some(since) if f.rolling => ((since / f.dt).ceil() as usize).clamp(1, i.len()),
            _ => i.len(),
        };
        let seen = (n as f64 * f.dt).min(span);
        let v = v.map(|v| &v[v.len() - n..]);
        self.add(s, f.source, &i[i.len() - n..], v, (span, seen), f.time);
    }

    /// `span` seconds counted, of which `seen` were these samples.
    fn add(
        &mut self,
        s: &Settings,
        source: SourceKind,
        i: &[f32],
        v: Option<&[f32]>,
        (span, seen): (f64, f64),
        at: f64,
    ) {
        let Some(m) = means(&s.ch[0], s.counts_per_div(), i, v) else { return };
        self.other_source = self.running && self.source.is_some_and(|s| s != source);
        if self.other_source {
            // A demo signal must not run on a count of the scope.
            self.last = None;
            return;
        }
        self.last = Some(at);
        self.ch = Some((s.ch[0], at));
        let w = &mut self.window;
        w.0 += span;
        w.2 += m.amps * span;
        if let Some((u, _)) = m.volts {
            w.1 += span;
            w.3 += u * span;
        }
        // The first one at once, then one for every half second.
        if w.0 > 0.0 && (w.0 >= READING || self.reading.is_none()) {
            self.reading = Some(Reading { amps: w.2 / w.0, volts: (w.1 > 0.0).then(|| w.3 / w.1) });
            if w.0 >= READING {
                *w = Default::default();
            }
        }
        if !self.running {
            return;
        }
        self.source = Some(source);
        let s = &mut self.sums;
        s.time += span;
        s.seen += seen;
        s.amp_s += m.amps * span;
        if let Some((u, p)) = m.volts {
            s.volt_time += span;
            s.volt_s += u * span;
            s.volt_amp_s += m.amps * span;
            s.joule += p * span;
        }
        if m.clipped {
            s.clipped += seen;
        }
        let due = self.rows.last().map_or(0.0, |r| r.sums.time) + self.every;
        if self.sums.time >= due {
            self.push_row(at);
        }
    }

    fn push_row(&mut self, at: f64) {
        if self.sums.time <= self.rows.last().map_or(0.0, |r| r.sums.time) {
            return;
        }
        self.rows.push(Row { at, sums: self.sums });
        if self.rows.len() > MOST_ROWS {
            // The sums run from the start, so that leaving some out loses no charge.
            let mut k = 0;
            self.rows.retain(|_| {
                k += 1;
                k % 2 == 0
            });
            self.every *= 2.0;
        }
    }

    fn total_of(&self, s: &Sums) -> Total {
        let zero = self.offset();
        Total {
            time: s.time,
            seen: s.seen,
            amp_hours: (s.amp_s - zero * s.time) / 3600.0,
            // Volts times the offset comes off with it.
            watt_hours: (s.volt_time > 0.0).then(|| (s.joule - zero * s.volt_s) / 3600.0),
            clipped: s.clipped > 0.0,
        }
    }

    pub fn total(&self) -> Total {
        self.total_of(&self.sums)
    }

    pub fn points(&self) -> impl Iterator<Item = Point> + '_ {
        let zero = self.offset();
        let mut before = Sums::default();
        self.rows.iter().map(move |r| {
            let (s, b) = (r.sums, std::mem::replace(&mut before, r.sums));
            let total = self.total_of(&s);
            let volt_time = s.volt_time - b.volt_time;
            Point {
                at: r.at,
                time: s.time,
                amps: (s.amp_s - b.amp_s) / (s.time - b.time) - zero,
                volts: (volt_time > 0.0).then(|| (s.volt_s - b.volt_s) / volt_time),
                amp_hours: total.amp_hours,
                watt_hours: total.watt_hours,
                seen: total.share(),
            }
        })
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn csv(&self) -> String {
        let mut out = format!("# zero_A {:.7e}\n", self.offset());
        out.push_str("time_s,unix_s,utc,current_A,voltage_V,charge_mAh,energy_mWh,seen_percent\n");
        let optional = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.7e}"));
        for p in self.points() {
            out.push_str(&format!(
                "{:.3},{:.3},{},{:.7e},{},{:.7e},{},{:.1}\n",
                p.time,
                p.at,
                clock_text(p.at),
                p.amps,
                optional(p.volts),
                p.amp_hours * 1e3,
                optional(p.watt_hours.map(|w| w * 1e3)),
                p.seen * 100.0
            ));
        }
        out
    }
}

/// Why a reading of the current cannot be trusted with these settings.
pub fn coupled_wrong(ch: &ChannelSettings) -> bool {
    ch.coupling != Coupling::DC
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::frame;

    /// A 1 Ω shunt: volts are amps.
    fn settings() -> Settings {
        let mut s = Settings::default();
        s.ch[0].volts_per_amp = 1.0;
        s.ch[0].offset_div = 0.0;
        // 100 ms/div: 1 kS/s.
        s.time_per_div = 0.1;
        s
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6 * b.abs().max(1e-3)
    }

    #[test]
    fn every_sample_of_a_stream_counts() {
        let s = settings();
        let rate = s.sample_rate();
        let n = rate as usize;
        let (i, v) = (vec![0.5f32; n], vec![4.0f32; n]);
        let mut c = Charge::default();
        c.start();
        for k in 0..3600 {
            c.add_stream(&s, SourceKind::Scope, [Some(&i), Some(&v), None, None], 0, k as f64);
        }
        let t = c.total();
        assert!(near(t.time, 3600.0) && near(t.amp_hours, 0.5) && near(t.watt_hours.unwrap(), 2.0), "{t:?}");
        assert!(!t.is_estimate() && !t.clipped);
        assert_eq!(c.points().count(), 3600);
        // Missing samples count at the current of those after them, as not seen.
        c.add_stream(&s, SourceKind::Scope, [Some(&i), Some(&v), None, None], 3600 * n as u64 - n as u64, 3600.0);
        let t = c.total();
        assert!(near(t.amp_hours, 1.0) && t.is_estimate() && (t.share() - 0.5).abs() < 0.001, "{t:?}");
    }

    #[test]
    fn a_capture_stands_for_the_time_since_the_one_before() {
        let s = settings();
        let capture = |time: f64, amps: f32| {
            let mut f = frame(s, [Some(vec![amps; 1000]), None]);
            f.dt = 1e-3;
            f.t0 = s.t_left();
            f.time = time;
            f
        };
        let length = capture(0.0, 0.0).on_screen(0).unwrap().1.len() as f64 * 1e-3;
        let mut c = Charge::default();
        c.start();
        c.add_capture(&capture(100.0, 1.0));
        assert!(near(c.total().time, length));
        c.add_capture(&capture(110.0, 2.0));
        let t = c.total();
        assert!(near(t.amp_hours * 3600.0, length + 20.0), "{t:?}");
        assert!(t.is_estimate() && near(t.seen, 2.0 * length) && t.watt_hours.is_none());
        // Stopped in between: nothing is counted for the time that passed.
        c.pause();
        c.add_capture(&capture(1000.0, 1.0));
        assert!(near(c.total().time, 2.0 * length + 10.0));
    }

    #[test]
    fn a_moving_trace_counts_only_what_is_new() {
        let s = settings();
        let mut d = vec![1.0f32; 1000];
        d[900..].fill(3.0);
        let mut f = frame(s, [Some(d), None]);
        (f.dt, f.rolling) = (1e-3, true);
        f.t0 = s.t_right() - 999.0 * 1e-3;
        let mut c = Charge { running: true, every: 1.0, last: Some(10.0), ..Charge::default() };
        f.time = 10.1;
        c.add_capture(&f);
        let t = c.total();
        assert!(near(t.time, 0.1) && (t.amp_hours * 3600.0 - 0.3).abs() < 0.01 && !t.is_estimate(), "{t:?}");
    }

    #[test]
    fn the_zero_comes_off_the_whole_count_and_the_energy() {
        let s = settings();
        let n = s.sample_rate() as usize;
        let (low, i, v) = (vec![0.01f32; n], vec![0.51f32; n], vec![2.0f32; n]);
        let mut c = Charge::default();
        assert!(!c.set_zero());
        c.add_stream(&s, SourceKind::Scope, [Some(&low), Some(&v), None, None], 0, 0.0);
        assert!(c.set_zero() && near(c.zero().unwrap(), 0.01));
        c.start();
        c.add_stream(&s, SourceKind::Scope, [Some(&i), Some(&v), None, None], 0, 1.0);
        let t = c.total();
        assert!(near(t.amp_hours * 3600.0, 0.5) && near(t.watt_hours.unwrap() * 3600.0, 1.0), "{t:?}");
        assert!(near(c.reading().unwrap().amps, 0.5));
        assert!(!c.zero_is_stale(&s.ch[0]));
        let mut other = s.ch[0];
        other.volts_per_div /= 2.0;
        assert!(c.zero_is_stale(&other));
        c.clear_zero();
        assert!(near(c.total().amp_hours * 3600.0, 0.51));
    }

    #[test]
    fn a_shunt_in_volts_and_a_channel_in_amps_read_alike() {
        let mut ch = settings().ch[0];
        ch.volts_per_amp = 0.1;
        let volts = means(&ch, COUNTS_PER_DIV, &[0.2, 0.2], None).unwrap();
        ch.current = true;
        let amps = means(&ch, COUNTS_PER_DIV, &[2.0, 2.0], None).unwrap();
        assert!(near(volts.amps, 2.0) && near(amps.amps, 2.0));
        let end = ch.volts(127.0) as f32;
        assert!(means(&ch, COUNTS_PER_DIV, &[end], None).unwrap().clipped && !amps.clipped);
    }

    #[test]
    fn a_sixteen_bit_converter_clips_at_its_own_end() {
        use ownoscope_instruments::owon_vds::device;
        let mut capabilities = device::capabilities(5);
        capabilities.bits = 16;
        let s = Settings { limits: crate::limits::Limits::of(&capabilities), ..settings() };
        let ch = s.ch[0];
        let per_div = s.counts_per_div();
        // 5.1 divisions up is the 8-bit end; a 16-bit converter is nowhere near clipping there.
        let eight = ch.volts_at(127.0 * per_div / COUNTS_PER_DIV, per_div) as f32;
        assert!(!means(&ch, per_div, &[eight * 0.98], None).unwrap().clipped);
        let end = ch.volts_at(32767.0, per_div) as f32;
        assert!(means(&ch, per_div, &[end], None).unwrap().clipped);
    }

    #[test]
    fn a_demo_signal_does_not_run_on_a_count_of_the_scope() {
        let s = settings();
        let i = vec![1.0f32; 1000];
        let mut c = Charge::default();
        c.start();
        c.add_stream(&s, SourceKind::Scope, [Some(&i), None, None, None], 0, 0.0);
        let one = c.total();
        c.add_stream(&s, SourceKind::Demo, [Some(&i), None, None, None], 0, 1.0);
        assert!(c.other_source && c.total() == one);
        c.add_stream(&s, SourceKind::Scope, [Some(&i), None, None, None], 0, 2.0);
        assert!(!c.other_source && c.total().time > one.time);
    }

    #[test]
    fn a_long_count_keeps_its_sum_in_fewer_points() {
        let s = settings();
        let i = vec![1.0f32; s.sample_rate() as usize];
        let mut c = Charge::default();
        c.start();
        for k in 0..MOST_ROWS + 1000 {
            c.add_stream(&s, SourceKind::Scope, [Some(&i), None, None, None], 0, k as f64);
        }
        c.stop();
        let last = c.points().last().unwrap();
        assert!(c.points().count() <= MOST_ROWS);
        assert!(near(last.time, (MOST_ROWS + 1000) as f64) && near(last.amps, 1.0));
        assert!(near(last.amp_hours, c.total().amp_hours));
        let csv = c.csv();
        assert!(csv.lines().nth(1).unwrap().starts_with("time_s,unix_s,utc,current_A"));
        assert_eq!(csv.lines().count(), c.points().count() + 2);
    }
}

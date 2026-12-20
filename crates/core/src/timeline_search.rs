//! Searching the timeline: edges, pulses, runts and decoded frames in every sample
//! kept, between the captures too; readings at the captures, and screen by screen where a stretch has
//! none. Long stretches are filtered in overlapping parts and gone through once, so
//! that nothing is lost where two parts meet. Takes the timeline's lock only to copy
//! samples out, so that the scope goes on meanwhile.

use crate::acquisition::Store;
use crate::settings::MAX_CHANNELS;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::acquisition::{self, Frame};
use crate::analysis;
use crate::decode::{self, Protocol};
use crate::measure::{Crossings, DelaySettings};
use crate::search::{self, MAX_MATCHES, Query, Runts, What};
use crate::settings::{Filter, HDIVS, MathOp, Settings, Slope, fmt_si};
use crate::softtrig::{self, Decoding};
use crate::timeline::{Run, Timeline};

/// Samples of a long stretch gone through at once, and the most filtered with them on
/// either side.
const PART: usize = 1 << 17;
const MOST_MARGIN: usize = 1 << 17;
/// Samples of a long stretch decoded at once.
const PIECE: usize = 1 << 18;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Seconds since 1970 of the start of the stretch or capture it was found in.
    pub base: f64,
    /// Where it begins and ends, in seconds from there: seconds since 1970 are not
    /// fine enough for the faster timebases.
    pub from: f64,
    pub to: f64,
    /// The capture it lies in, if in one.
    pub seq: Option<u64>,
    pub text: String,
}

impl Hit {
    /// When it begins, seconds since 1970.
    pub fn at(&self) -> f64 {
        self.base + self.from
    }
}

#[derive(Default, Debug)]
pub struct Outcome {
    pub hits: Vec<Hit>,
    /// Seconds of signal gone through.
    pub seconds: f64,
    /// Seconds left out: the range there was too coarse, or did not reach the levels.
    pub coarse: f64,
}

/// How a search is going, for whoever waits for it.
#[derive(Default)]
pub struct Progress {
    pub cancel: AtomicBool,
    /// Done, in thousandths.
    pub done: AtomicU32,
}

struct Job<'a> {
    timeline: &'a Store<Timeline>,
    q: &'a Query,
    decoding: &'a Decoding,
    progress: &'a Progress,
    from: f64,
    to: f64,
    /// Samples to go through, and gone through.
    total: u64,
    gone: u64,
}

impl Job<'_> {
    /// Count `n` samples as done. `None` once it has been cancelled.
    fn advance(&mut self, n: usize) -> Option<()> {
        self.gone += n as u64;
        self.progress.done.store((self.gone * 1000 / self.total.max(1)).min(1000) as u32, Ordering::Relaxed);
        (!self.progress.cancel.load(Ordering::Relaxed)).then_some(())
    }

    /// Samples `a..b` of a stretch as the screen would show them, in volts.
    fn values(&self, run: &Run, a: usize, b: usize) -> Option<Vec<f32>> {
        self.channel_values(run, self.q.channel.index(), a, b)
    }

    fn channel_values(&self, run: &Run, c: usize, a: usize, b: usize) -> Option<Vec<f32>> {
        let s = &run.made.settings;
        let margin = margin(s, c, run.dt);
        let (first, last) = (a.saturating_sub(margin), (b + margin).min(run.len));
        let start = run.start + first as f64 * run.dt;
        let raw = self.timeline.read().samples(start, last - first);
        let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
        ch[c] = Some(
            raw[c].as_ref()?.iter().map(|&x| s.ch[c].volts_at(x as f64, s.counts_per_div()) as f32).collect::<Vec<_>>(),
        );
        acquisition::filter(s, &run.made.corrections, run.dt, &mut ch, &mut Default::default());
        let mut d = ch[c].take()?;
        // Where captures were averaged, the average is what was seen.
        self.timeline.read().put_averages(c, start, run.dt, &mut d);
        d.truncate(b - first);
        d.drain(..(a - first).min(d.len()));
        Some(d)
    }

    /// The capture a stretch of one capture holds.
    fn capture_of(&self, run: &Run) -> Option<Frame> {
        let timeline = self.timeline.read();
        let i = timeline.marks_over(run.start, run.start + run.dt).find(|&i| {
            let m = &timeline.marks()[i];
            (m.start - run.start).abs() < run.dt / 2.0
        })?;
        timeline.capture(i)
    }

    /// Hand every part of a stretch to `take`, with the time of its first sample from
    /// the stretch's start.
    fn parts(&mut self, run: &Run, mut take: impl FnMut(&[f32], f64)) -> Option<()> {
        // A capture read on its own is taken as it is shown: what the record holds
        // beyond the screen can be junk.
        if run.capture
            && let Some(f) = self.capture_of(run)
        {
            if let Some(d) = &f.ch[self.q.channel] {
                let r = f.range(f.settings.t_left(), f.settings.t_right(), d.len());
                take(&d[r.clone()], r.start as f64 * f.dt);
            }
            return self.advance(run.len);
        }
        for a in (0..run.len).step_by(PART) {
            let b = (a + PART).min(run.len);
            if let Some(d) = self.values(run, a, b) {
                take(&d, a as f64 * run.dt);
            }
            self.advance(b - a)?;
        }
        Some(())
    }

    /// The lowest and highest of the signal's two levels anywhere searched.
    fn signal_levels(&mut self, runs: &[Run]) -> Option<Option<(f64, f64)>> {
        let c = self.q.channel.index();
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for run in runs {
            let min_swing = analysis::min_swing(&run.made.settings, c);
            self.parts(run, |d, _| {
                if let Some((low, high)) = crate::levels::find(d, min_swing) {
                    (lo, hi) = (lo.min(low), hi.max(high));
                }
            })?;
        }
        Some((lo < hi).then_some((lo, hi)))
    }

    /// What the decoder reads.
    fn frames(&mut self, runs: &[Run], out: &mut Outcome) -> Option<()> {
        let (q, d) = (self.q, self.decoding);
        let used = d.channels();
        for run in runs {
            let s = run.made.settings;
            if (0..MAX_CHANNELS).any(|c| used[c] && !s.ch[c].on) {
                self.advance(run.len)?;
                continue;
            }
            out.seconds += run.len as f64 * run.dt;
            let (from, to) = (self.from, self.to);
            let mut take = |found: Vec<softtrig::Token>, offset: f64| {
                for t in found.into_iter().filter(|t| q.takes(t, d.protocol)) {
                    let (a, b) = (offset + t.span.0, offset + t.span.1);
                    let at = run.start + a;
                    if at >= from && at <= to && out.hits.len() < MAX_MATCHES {
                        out.hits.push(Hit { base: run.start, from: a, to: b, seq: None, text: t.text });
                    }
                }
            };
            // A capture read on its own, across its screen.
            if run.capture
                && let Some(f) = self.capture_of(run)
            {
                let found = softtrig::tokens(&f, d, f.settings.t_left(), f.settings.t_right());
                take(found, -f.t0);
                self.advance(run.len)?;
                continue;
            }
            let mut at = 0;
            while at < run.len {
                let end = (at + PIECE).min(run.len);
                let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
                for (c, ch) in ch.iter_mut().enumerate() {
                    if used.get(c).copied().unwrap_or(false) {
                        *ch = self.channel_values(run, c, at, end);
                    }
                }
                let piece = Frame {
                    dt: run.dt,
                    t0: 0.0,
                    ch,
                    hw_freq: Default::default(),
                    triggered: false,
                    rolling: false,
                    source: run.made.source,
                    seq: 0,
                    time: 0.0,
                    settings: s,
                    unprocessed: Default::default(),
                    overload: [false; MAX_CHANNELS],
                };
                let mut found = softtrig::tokens(&piece, d, 0.0, end as f64 * run.dt);
                // Where the next part begins, so that nothing is cut in two; what
                // starts from there on is read with that one.
                let next = if end == run.len { end } else { at + cut(&piece, d, &found) };
                if end < run.len {
                    let limit = (next - at) as f64 * run.dt;
                    found.retain(|t| t.span.0 < limit);
                }
                take(found, at as f64 * run.dt);
                self.advance(next - at)?;
                at = next;
            }
        }
        Some(())
    }

    /// Edges, pulses and runts.
    fn events(&mut self, runs: &[Run], out: &mut Outcome) -> Option<()> {
        let q = self.q;
        let c = q.channel.index();
        let (levels, swing) = if q.auto_levels {
            let Some((lo, hi)) = self.signal_levels(runs)? else { return Some(()) };
            (search::levels_between(q.what, lo, hi), Some(hi - lo))
        } else {
            let levels = (q.low.min(q.high), q.low.max(q.high));
            (levels, (q.what == What::Runt).then_some(levels.1 - levels.0))
        };
        for run in runs {
            let s = &run.made.settings;
            if !s.ch[c].on {
                self.advance(run.len)?;
                continue;
            }
            let seconds = run.len as f64 * run.dt;
            if too_coarse(s, c, q, levels, swing) {
                out.coarse += seconds;
                self.advance(run.len)?;
                continue;
            }
            out.seconds += seconds;
            let mut scan = Scan::new(q, levels, analysis::min_swing(s, c), s.ch[c].unit(), run.dt);
            let (from, to) = (self.from, self.to);
            self.parts(run, |d, offset| {
                scan.part(d, offset, &mut |mut hit| {
                    hit.base = run.start;
                    if hit.at() >= from && hit.at() <= to && out.hits.len() < MAX_MATCHES {
                        out.hits.push(hit);
                    }
                })
            })?;
        }
        Some(())
    }

    /// The chosen reading at every capture, and screen by screen where there is none.
    fn readings(&mut self, runs: &[Run], out: &mut Outcome) -> Option<()> {
        let q = self.q;
        let c = q.channel.index();
        let delay = DelaySettings::default();
        let read = |f: &Frame| {
            let (from, to) = (f.settings.t_left(), f.settings.t_right());
            let a = analysis::analyze(f, from, to, &delay, MathOp::Off);
            // An overloaded capture reads wrong.
            let m = a.meas[c].filter(|_| !a.clipped[c])?;
            Some((q.metric.value(&m)?, f.settings.ch[c].unit()))
        };
        // (from, to, capture, value, unit)
        let mut all: Vec<(f64, f64, Option<u64>, f64, &'static str)> = Vec::new();
        for run in runs {
            let end = run.start + run.len as f64 * run.dt;
            out.seconds += end - run.start;
            // The captures here, and the stretches of the screen they cover.
            let mut covered: Vec<(f64, f64)> = Vec::new();
            let here: Vec<(u64, f64)> = {
                let t = self.timeline.read();
                let own = t.marks_over(run.start, end).map(|i| &t.marks()[i]);
                own.filter(|m| m.trigger() >= run.start - run.dt && m.trigger() <= end)
                    .map(|m| (m.seq, m.trigger()))
                    .collect()
            };
            for (seq, trigger) in here {
                let frame = {
                    let t = self.timeline.read();
                    t.position_at(seq, trigger).and_then(|i| t.capture(i))
                };
                let Some(f) = frame else { continue };
                // The screen of the capture, as times of the timeline.
                let length = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0) as f64 * f.dt;
                let at = |t: f64| f.time - length + (t - f.t0);
                let screen = (at(f.settings.t_left()), at(f.settings.t_right()));
                covered.push(screen);
                if screen.1 >= self.from
                    && screen.0 <= self.to
                    && let Some((v, unit)) = read(&f)
                {
                    all.push((screen.0.max(run.start), screen.1.min(end), Some(seq), v, unit));
                }
                if self.progress.cancel.load(Ordering::Relaxed) {
                    return None;
                }
            }
            if run.capture {
                self.advance(run.len)?;
                continue;
            }
            let s = run.made.settings;
            let width = ((HDIVS * s.tdiv() / run.dt).round() as usize).max(2);
            for a in (0..run.len).step_by(width) {
                let b = (a + width).min(run.len);
                let (from, to) = (run.start + a as f64 * run.dt, run.start + b as f64 * run.dt);
                let free = !covered.iter().any(|&(x, y)| x < to && y > from);
                // The stretch's last part is read if it fills half a screen.
                if free
                    && 2 * (b - a) >= width
                    && to >= self.from
                    && from <= self.to
                    && let Some(d) = self.values(run, a, b)
                {
                    let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
                    ch[c] = Some(d);
                    let frame = Frame {
                        dt: run.dt,
                        t0: s.t_left(),
                        ch,
                        hw_freq: Default::default(),
                        triggered: false,
                        rolling: false,
                        source: run.made.source,
                        seq: 0,
                        time: to,
                        settings: s,
                        unprocessed: Default::default(),
                        overload: [false; MAX_CHANNELS],
                    };
                    if let Some((v, unit)) = read(&frame) {
                        all.push((from, to, None, v, unit));
                    }
                }
                self.advance(b - a)?;
            }
        }
        let text = |v: f64, unit: &str| format!("{} {}", q.metric.label(), q.metric.format_in(v, unit));
        let hit = |(from, to, seq, ..): &(f64, f64, Option<u64>, f64, &str), text| Hit {
            base: *from,
            from: 0.0,
            to: to - from,
            seq: *seq,
            text,
        };
        if q.what == What::Rarest {
            for (i, median) in search::rarest(&all.iter().map(|r| r.3).collect::<Vec<_>>()) {
                let (v, unit) = (all[i].3, all[i].4);
                let away = q.metric.format_in(v - median, unit);
                out.hits.push(hit(&all[i], format!("{} ({away} from the median)", text(v, unit))));
            }
        } else {
            let outside = |v: f64| q.min.is_some_and(|m| v < m) || q.max.is_some_and(|m| v > m);
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            let found = all.iter().filter(|r| outside(r.3)).take(MAX_MATCHES);
            out.hits.extend(found.map(|r| hit(r, text(r.3, r.4))));
        }
        Some(())
    }
}

/// Samples to filter beyond either end of a part, so that the part comes out as if
/// the whole stretch had been filtered at once.
fn margin(s: &Settings, c: usize, dt: f64) -> usize {
    let ch = &s.ch[c];
    // A filter's memory is longest at its lowest frequency.
    let lowest = match ch.filter {
        _ if ch.low_pass <= 0.0 => 0.0,
        Filter::LowPass | Filter::HighPass => ch.low_pass,
        Filter::BandPass => ch.low_pass.min(ch.upper - ch.low_pass),
        Filter::BandStop => ch.upper - ch.low_pass,
    };
    let settle = if lowest > 0.0 { (3.0 / (lowest * dt)) as usize } else { 0 };
    settle.clamp(1024, MOST_MARGIN)
}

/// Where to end a part of a long stretch that goes on, as a sample of it, in its
/// second half. On a serial line, within the stop bit of a late character: the next
/// part is then in step. Otherwise in the middle of the longest time without an edge,
/// which is between two transfers where there are any.
fn cut(piece: &Frame, d: &Decoding, found: &[softtrig::Token]) -> usize {
    let n = piece.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
    if n < 4 {
        return n.max(1);
    }
    let half = n / 2;
    if matches!(d.protocol, Protocol::Uart | Protocol::KLine) {
        // Not the very last: it may be cut off by the part's end.
        let latest = (n - n / 8) as f64 * piece.dt;
        let whole = found.iter().filter(|t| !t.error && t.span.1 < latest);
        if let Some(t) = whole.max_by(|a, b| a.span.1.total_cmp(&b.span.1)) {
            // The decoder takes a start bit after 0.8 bits of idle line: nine tenths
            // of a bit before the character's end leaves that.
            let uart = &d.uart;
            let bits = match d.protocol {
                Protocol::KLine => 10,
                _ => 1 + uart.data_bits + (uart.parity != decode::Parity::None) as u8 + uart.stop_bits,
            };
            let at = ((t.span.1 - 0.9 * (t.span.1 - t.span.0) / bits as f64) / piece.dt).floor() as usize;
            if at > half {
                return at.min(n);
            }
        }
    }
    let used = d.channels();
    let mut edges = vec![half, n];
    for c in 0..MAX_CHANNELS {
        let Some(data) = piece.ch[c].as_ref().filter(|_| used[c]) else { continue };
        let least = analysis::min_swing(&piece.settings, c);
        let Some(logic) = decode::digitize(data, &d.logic[c], least) else { continue };
        let levels = &logic.levels;
        edges.extend((half..levels.len().min(n)).filter(|&i| levels[i] != levels[i - 1]));
    }
    edges.sort_unstable();
    let longest = edges.windows(2).max_by_key(|w| w[1] - w[0]);
    longest.map_or(n, |w| ((w[0] + w[1]) / 2).max(half + 1))
}

/// Whether the range of these settings could not have shown what is looked for.
fn too_coarse(s: &Settings, c: usize, q: &Query, levels: (f64, f64), swing: Option<f64>) -> bool {
    let (bottom, top) = {
        let reach = 125.0 * s.counts_per_div() / crate::settings::COUNTS_PER_DIV;
        let ends = [s.ch[c].volts_at(-reach, s.counts_per_div()), s.ch[c].volts_at(reach, s.counts_per_div())];
        (ends[0].min(ends[1]), ends[0].max(ends[1]))
    };
    // The levels have to be within what the converter reaches, and what lies between
    // them has to be more than its noise.
    let outside = levels.0 <= bottom || levels.1 >= top;
    outside || swing.is_some_and(|v| v < analysis::min_swing(s, c)) && q.what != What::Reading
}

/// One stretch gone through for events.
struct Scan {
    what: What,
    width: (crate::settings::WidthIs, f64),
    levels: (f32, f32),
    noise: f32,
    unit: &'static str,
    dt: f64,
    /// Rising crossings, or the beginnings of pulses; the other ones.
    ways: [(Slope, Crossings); 2],
    wanted: [bool; 2],
    /// Where the pulse that is going on began.
    began: Option<f64>,
    runts: Runts,
    upside_down: bool,
    /// Samples taken.
    n: u64,
}

impl Scan {
    fn new(q: &Query, levels: (f64, f64), noise: f64, unit: &'static str, dt: f64) -> Scan {
        let first = if q.what == What::Edge || q.rising { Slope::Rising } else { Slope::Falling };
        Scan {
            what: q.what,
            width: (q.width_is, q.width),
            levels: (levels.0 as f32, levels.1 as f32),
            noise: noise as f32,
            unit,
            dt,
            ways: [(first, Crossings::default()), (first.other(), Crossings::default())],
            wanted: [q.either || q.rising, q.either || !q.rising],
            began: None,
            runts: Runts::default(),
            upside_down: !q.rising,
            n: 0,
        }
    }

    /// The next samples of the stretch, the first taken `start` seconds into it.
    fn part(&mut self, d: &[f32], start: f64, found: &mut dyn FnMut(Hit)) {
        let (min, max) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        let hyst = (0.1 * (max - min)).max(self.noise / 2.0);
        let (low, high) = match (self.what, self.upside_down) {
            (What::Runt, true) => (-self.levels.1, -self.levels.0),
            _ => self.levels,
        };
        let margin = Runts::margin(low, high, if self.upside_down { -max } else { min });
        let (dt, first) = (self.dt, self.n);
        let time = |i: u64| start + (i as f64 - first as f64) * dt;
        let hit = |from, to, text| Hit { base: 0.0, from, to, seq: None, text };
        for &v in d {
            let i = self.n;
            self.n += 1;
            match self.what {
                What::Edge => {
                    for (k, (slope, crossings)) in self.ways.iter_mut().enumerate() {
                        if let Some(f) = crossings.push(v, low, hyst, *slope)
                            && self.wanted[k]
                        {
                            let at = time(i) - (1.0 - f) * dt;
                            let name = if *slope == Slope::Rising { "rising edge" } else { "falling edge" };
                            found(hit(at, at, name.into()));
                        }
                    }
                }
                What::Pulse => {
                    let [(first_way, begins), (last_way, ends)] = &mut self.ways;
                    let begin = begins.push(v, low, hyst, *first_way);
                    if let Some(f) = ends.push(v, low, hyst, *last_way)
                        && let Some(a) = self.began.take()
                    {
                        let b = time(i) - (1.0 - f) * dt;
                        if search::pulse_fits(b - a, dt, self.width.0, self.width.1) {
                            found(hit(a, b, format!("pulse {}", fmt_si(b - a, "s"))));
                        }
                    }
                    if let Some(f) = begin {
                        self.began = Some(time(i) - (1.0 - f) * dt);
                    }
                }
                What::Runt => {
                    let w = if self.upside_down { -v } else { v };
                    if let Some((a, b, peak)) = self.runts.push(i, w, low, high, margin) {
                        let peak = if self.upside_down { -peak } else { peak } as f64;
                        // The runt may have begun in a part before this one.
                        let (a, b) = (time(b) - (b - a) as f64 * dt, time(b));
                        let text = format!("runt to {peak:.3} {}, {}", self.unit, fmt_si(b - a, "s"));
                        found(hit(a, b, text));
                    }
                }
                What::Reading | What::Rarest | What::Frame => return,
            }
        }
    }
}

/// Search what the timeline holds between two times. `decoding` is the serial decoder
/// as set up, for decoded frames. `None` once cancelled.
pub fn search(
    timeline: &Store<Timeline>,
    q: &Query,
    decoding: &Decoding,
    from: f64,
    to: f64,
    progress: &Progress,
) -> Option<Outcome> {
    let runs = timeline.read().runs(from, to);
    let samples: u64 = runs.iter().map(|r| r.len as u64).sum();
    let readings = matches!(q.what, What::Reading | What::Rarest);
    // Levels taken from the signal need a first look at all of it.
    let passes = if !readings && q.what != What::Frame && q.auto_levels { 2 } else { 1 };
    let mut job = Job { timeline, q, decoding, progress, from, to, total: passes * samples, gone: 0 };
    let mut out = Outcome::default();
    match q.what {
        What::Reading | What::Rarest => job.readings(&runs, &mut out)?,
        What::Frame => job.frames(&runs, &mut out)?,
        What::Edge | What::Pulse | What::Runt => job.events(&runs, &mut out)?,
    }
    // Which capture each lies in.
    let timeline = timeline.read();
    for hit in out.hits.iter_mut().filter(|h| h.seq.is_none()) {
        let at = hit.at();
        // A capture read on its own begins where it was found.
        let around = timeline.marks_over(at - 1e-6, at + 1e-6);
        let nearest = around.map(|i| &timeline.marks()[i]);
        let away = |m: &&crate::timeline::Mark| (m.trigger() - at).abs();
        hit.seq = nearest.min_by(|a, b| away(a).total_cmp(&away(b))).map(|m| m.seq);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acquisition::SourceKind;
    use crate::measure::Metric;
    use crate::settings::WidthIs;
    use crate::testutil::frame;
    use crate::timeline::Flags;

    fn settings() -> Settings {
        Settings { time_per_div: 5e-3, ..Settings::default() }
    }

    /// 0 V with pulses of 2 V given as (start, length) in samples, at 100 kS/s.
    fn stretch(n: usize, pulses: &[(usize, usize, f64)]) -> Vec<i16> {
        let s = settings();
        let mut d = vec![i16::from(s.ch[0].counts(0.0)); n];
        for &(a, len, v) in pulses {
            d[a..a + len].fill(i16::from(s.ch[0].counts(v)));
        }
        d
    }

    fn timeline(d: &[i16]) -> Store<Timeline> {
        let mut t = Timeline::default();
        for part in d.chunks(5000) {
            t.add_stream(&settings(), SourceKind::Demo, &Default::default(), [Some(part), None, None, None], 0, 100.0);
        }
        Store::new(t)
    }

    fn run(t: &Store<Timeline>, q: Query) -> Outcome {
        search(t, &q, &Decoding::default(), 0.0, f64::MAX, &Progress::default()).unwrap()
    }

    #[test]
    fn events_are_found_over_a_long_stretch_and_where_two_parts_meet() {
        // A pulse across the end of the first part, one long after, and a runt.
        let d = stretch(400_000, &[(PART - 20, 40, 2.0), (300_000, 40_000, 2.0), (2 * PART - 5, 10, 0.8)]);
        let t = timeline(&d);
        let start = t.read().span().unwrap().0;
        // Edges lie halfway between two samples: the later one.
        let sample = |hit: &Hit| ((hit.at() - start) / 1e-5 + 0.4).ceil() as usize;
        let q = Query { auto_levels: false, low: 1.0, high: 1.0, ..Query::default() };
        let out = run(&t, q);
        assert_eq!(out.hits.iter().map(sample).collect::<Vec<_>>(), [PART - 20, 300_000]);
        assert!((out.seconds - 4.0).abs() < 1e-6 && out.coarse == 0.0);
        // Pulses by width, the long one over a part's end too.
        let wide = Query { what: What::Pulse, width_is: WidthIs::Longer, width: 0.1, ..q };
        assert_eq!(run(&t, wide).hits.iter().map(sample).collect::<Vec<_>>(), [300_000]);
        let narrow = Query { what: What::Pulse, width_is: WidthIs::Shorter, width: 1e-3, ..q };
        let found = run(&t, narrow).hits;
        assert_eq!(found.iter().map(sample).collect::<Vec<_>>(), [PART - 20]);
        assert!((found[0].to - found[0].from - 40e-5).abs() < 2e-5);
        // The runt, with levels from the signal.
        let runt = run(&t, Query { what: What::Runt, ..Query::default() }).hits;
        assert!(runt.len() == 1 && ((runt[0].at() - start) / 1e-5).round() as usize == 2 * PART - 5, "{runt:?}");
        // Only what lies between the two times.
        let d = Decoding::default();
        let late = search(&t, &q, &d, start + 2.0, f64::MAX, &Progress::default()).unwrap();
        assert_eq!(late.hits.len(), 1);
        // Levels the range does not reach.
        let out = run(&t, Query { low: 100.0, high: 100.0, ..q });
        assert!(out.hits.is_empty() && (out.coarse - 4.0).abs() < 1e-6);
        // Cancelled: nothing.
        let progress = Progress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        assert!(search(&t, &q, &d, 0.0, f64::MAX, &progress).is_none());
    }

    #[test]
    fn readings_are_taken_at_captures_and_screen_by_screen_between() {
        // 5 ms/div: 5000 samples to a screen. One screen's pulse is taller.
        let mut pulses: Vec<(usize, usize, f64)> = (0..200).map(|k| (k * 500 + 100, 250, 2.0)).collect();
        pulses[57].2 = 3.0;
        let mut t = timeline(&stretch(100_000, &pulses));
        let q = Query { what: What::Reading, metric: Metric::Max, max: Some(2.5), ..Query::default() };
        let out = run(&t, q);
        assert_eq!(out.hits.len(), 1, "{:?}", out.hits);
        assert_eq!(out.hits[0].seq, None);
        // A capture there takes the reading's place.
        let s = settings();
        let mut f = frame(s, [Some(vec![3.0; 5000]), None]);
        (f.seq, f.dt, f.t0) = (7, 1e-5, s.t_left());
        t.get_mut().mark_stream(&f, 100_000 - 25_000, &Default::default(), Flags::default());
        let out = run(&t, q);
        assert_eq!(out.hits.iter().map(|h| h.seq).collect::<Vec<_>>(), [Some(7)], "{:?}", out.hits);
        let rare = run(&t, Query { what: What::Rarest, ..q });
        assert_eq!(rare.hits[0].seq, Some(7));
    }

    /// A 16-bit source (the sound input): readings are 256 times as fine, and the search
    /// finds the same pulses, by volts (run 107).
    #[test]
    fn a_sixteen_bit_source_is_searched_by_volts() {
        use ownoscope_instruments::owon_vds::device;
        let mut capabilities = device::capabilities(5);
        capabilities.bits = 16;
        let s = Settings { limits: crate::limits::Limits::of(&capabilities), ..settings() };
        let per_div = s.counts_per_div();
        let at = |v: f64| s.ch[0].counts_at(v, per_div);
        let mut d = vec![at(0.0); 100_000];
        d[30_000..30_050].fill(at(2.0));
        d[60_000..60_050].fill(at(0.8));
        let mut t = Timeline::default();
        for part in d.chunks(5000) {
            t.add_stream(&s, SourceKind::Demo, &Default::default(), [Some(part), None, None, None], 0, 100.0);
        }
        let t = Store::new(t);
        let start = t.read().span().unwrap().0;
        let q = Query { auto_levels: false, low: 1.0, high: 1.0, ..Query::default() };
        let out = run(&t, q);
        let found: Vec<usize> = out.hits.iter().map(|h| ((h.at() - start) / 1e-5 + 0.4).ceil() as usize).collect();
        assert_eq!(found, [30_000], "{:?}", out.hits);
    }

    #[test]
    fn captures_apart_are_each_searched() {
        let s = settings();
        let mut t = Timeline::default();
        for k in 0..3u64 {
            let mut d = vec![0.0; 1000];
            d[100 * (k as usize + 1)..900].fill(2.0);
            let mut f = frame(s, [Some(d), None]);
            (f.seq, f.time, f.dt) = (k + 1, 100.0 + k as f64, 1e-5);
            t.add_capture(&f, &Default::default(), Some(Flags::default()));
        }
        let t = Store::new(t);
        let out = run(&t, Query { either: true, ..Query::default() });
        assert_eq!(out.hits.len(), 6);
        assert_eq!(out.hits.iter().map(|h| h.seq.unwrap()).collect::<Vec<_>>(), [1, 1, 2, 2, 3, 3]);
    }

    /// 8N1 characters at 9600 baud and 100 kS/s, each `gap` samples after the last.
    fn uart_line(bytes: impl Iterator<Item = u8>, gap: usize, n: usize) -> Vec<i16> {
        let s = settings();
        let (low, high) = (i16::from(s.ch[0].counts(0.0)), i16::from(s.ch[0].counts(3.0)));
        let bit = 100_000.0 / 9600.0;
        let mut d = vec![high; 100];
        for byte in bytes {
            let bits = [false].into_iter().chain((0..8).map(|k| byte >> k & 1 != 0)).chain([true]);
            let start = d.len() as f64;
            for (k, one) in bits.enumerate() {
                let end = (start + (k + 1) as f64 * bit).round() as usize;
                d.resize(end, if one { high } else { low });
            }
            d.resize(d.len() + gap, high);
            if d.len() >= n {
                break;
            }
        }
        d.resize(n, high);
        d
    }

    #[test]
    fn decoded_values_are_found_over_parts_without_cutting_one() {
        let q = Query { what: What::Frame, value: 0x00, ..Query::default() };
        let mut d = Decoding::default();
        d.uart.baud = 9600;
        // Every 50th character is 0x00: back to back, then with idle time between.
        for gap in [0, 700] {
            let bytes = (0..).map(|k: u32| if k % 50 == 7 { 0x00 } else { 0x55 });
            let line = uart_line(bytes, gap, 3 * PIECE);
            let t = timeline(&line);
            let out = search(&t, &q, &d, 0.0, f64::MAX, &Progress::default()).unwrap();
            let each = 104 + gap;
            let want = (0..).take_while(|k| 100 + (7 + 50 * k) * each + 104 < line.len()).count();
            assert_eq!(out.hits.len(), want, "gap {gap}");
            let apart = 50.0 * (if gap == 0 { 104.1667 } else { 804.1667 }) * 1e-5;
            assert!(out.hits.windows(2).all(|w| (w[1].from - w[0].from - apart).abs() < 4e-4), "gap {gap}");
            assert_eq!(out.hits[0].text, "data 00");
        }
    }
}

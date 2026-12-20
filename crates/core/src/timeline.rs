//! The always-on scrollback: what the scope has seen, on one line of time, to look
//! back through while it goes on. Samples are kept as converter readings, a byte
//! each, in pieces that remember the settings they were made with. A continuous
//! stretch (read without gaps) is joined from many pieces; a capture read on its own
//! is one piece.
//!
//! Captures are marks on this line: where each lies, where its trigger was, and what
//! was found out about it. Their samples are those of the line, not a copy, and a
//! capture is cut out of them when it is wanted. It is the only store for looking
//! back. The capture thread adds, the window reads.

use crate::settings::MAX_CHANNELS;
use std::collections::VecDeque;
use std::sync::Arc;

use crate::acquisition::{self, Corrections, Frame, SourceKind};
use crate::settings::Settings;

/// Memory the timeline may take: the choices in megabytes, and the usual one.
pub const MEGABYTES: [usize; 6] = [64, 128, 256, 512, 1024, 2048];
pub const USUAL_MEGABYTES: usize = 256;
/// Most samples of one piece: the oldest are dropped a piece at a time.
const PIECE: usize = 1 << 16;
/// Samples whose lowest and highest are kept beside them, for drawing long spans.
const BLOCK: usize = 256;

/// How the samples of a piece were made.
#[derive(PartialEq, Debug)]
pub struct Made {
    pub settings: Settings,
    pub source: SourceKind,
    /// The probe corrections in use when they were taken.
    pub corrections: Corrections,
}

/// What was found out about a capture.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Flags {
    /// The software trigger matched it.
    pub matched: bool,
    /// It failed the mask test.
    pub failed: bool,
}

/// A capture on the timeline.
pub struct Mark {
    /// The capture's number.
    pub seq: u64,
    /// When its first sample was taken, seconds since 1970, and how many there are.
    pub start: f64,
    pub len: usize,
    pub dt: f64,
    /// Time of the first sample from the trigger point.
    pub t0: f64,
    pub triggered: bool,
    pub flags: Flags,
    /// The frequencies of the scope's hardware counter.
    pub hw_freq: [Option<f64>; MAX_CHANNELS],
    pub overload: [bool; MAX_CHANNELS],
    pub made: Arc<Made>,
    /// The averaged result, as converter readings: the samples are the single ones.
    average: Option<Box<[Option<Vec<i16>>; MAX_CHANNELS]>>,
    /// A capture whose values are finer than the converter's, from a file or the
    /// sound input: kept as it was.
    kept: Option<Arc<Frame>>,
}

impl Mark {
    /// When its last sample was taken.
    pub fn end(&self) -> f64 {
        self.start + self.len as f64 * self.dt
    }

    /// When its trigger point was.
    pub fn trigger(&self) -> f64 {
        self.start - self.t0
    }

    fn bytes(&self) -> usize {
        let average: usize =
            self.average.iter().flat_map(|a| a.iter().flatten()).map(|d| d.len() * size_of::<i16>()).sum();
        let kept = self
            .kept
            .as_ref()
            .map_or(0, |f| f.ch.iter().chain(&f.unprocessed).flatten().map(|d| d.len() * size_of::<f32>()).sum());
        size_of::<Mark>() + average + kept
    }
}

fn readings(s: &Settings, c: usize, values: &[f32]) -> Vec<i16> {
    values.iter().map(|&v| s.ch[c].counts_at(v as f64, s.counts_per_div())).collect()
}

fn values(s: &Settings, c: usize, readings: &[i16]) -> Vec<f32> {
    readings.iter().map(|&x| s.ch[c].volts_at(x as f64, s.counts_per_div()) as f32).collect()
}

struct Piece {
    /// When the first sample was taken, seconds since 1970.
    start: f64,
    dt: f64,
    made: Arc<Made>,
    ch: [Option<Vec<i16>>; MAX_CHANNELS],
    /// Lowest and highest of every full block.
    blocks: [Vec<(i16, i16)>; MAX_CHANNELS],
    /// For a capture: its `t0`, and whether it was triggered. `None`: read without gaps.
    capture: Option<(f64, bool)>,
    /// Goes on from the piece before without a sample missing.
    joined: bool,
}

impl Piece {
    fn len(&self) -> usize {
        self.ch.iter().flatten().map(Vec::len).max().unwrap_or(0)
    }

    fn end(&self) -> f64 {
        self.start + self.len() as f64 * self.dt
    }

    /// What it takes, the settings it shares with others left out.
    fn bytes(&self) -> usize {
        size_of::<Piece>()
            + self.ch.iter().flatten().map(|d| d.len() * size_of::<i16>()).sum::<usize>()
            + self.blocks.iter().map(|b| b.len() * size_of::<(i16, i16)>()).sum::<usize>()
    }

    fn append(&mut self, ch: [Option<&[i16]>; MAX_CHANNELS]) {
        for (c, new) in ch.into_iter().enumerate() {
            let (Some(d), Some(new)) = (&mut self.ch[c], new) else { continue };
            d.extend_from_slice(new);
            let done = self.blocks[c].len() * BLOCK;
            self.blocks[c].extend(d[done..].as_chunks::<BLOCK>().0.iter().map(|b| range(b).unwrap_or_default()));
        }
    }

    /// Lowest and highest reading of channel `c` in samples `from..to`.
    fn extent(&self, c: usize, from: usize, to: usize) -> Option<(i16, i16)> {
        let d = self.ch[c].as_ref()?;
        let (from, to) = (from.min(d.len()), to.min(d.len()));
        let (a, b) = (from.div_ceil(BLOCK), (to / BLOCK).min(self.blocks[c].len()));
        if a >= b {
            return range(&d[from..to.max(from)]);
        }
        let inner = self.blocks[c][a..b].iter().copied();
        let ends = [range(&d[from..a * BLOCK]), range(&d[b * BLOCK..to])];
        inner.chain(ends.into_iter().flatten()).reduce(widen)
    }
}

fn widen(a: (i16, i16), b: (i16, i16)) -> (i16, i16) {
    (a.0.min(b.0), a.1.max(b.1))
}

fn range(d: &[i16]) -> Option<(i16, i16)> {
    d.iter().map(|&x| (x, x)).reduce(widen)
}

/// A stretch of the timeline to show.
pub struct View {
    pub made: Arc<Made>,
    pub dt: f64,
    /// When the first sample was taken.
    pub start: f64,
    /// Converter readings of the channels that were on.
    pub ch: [Option<Vec<i16>>; MAX_CHANNELS],
    /// For a capture: its `t0`, and whether it was triggered.
    pub capture: Option<(f64, bool)>,
}

/// An unbroken stretch of samples made in one way.
pub struct Run {
    /// When its first sample was taken, and how many there are.
    pub start: f64,
    pub len: usize,
    pub dt: f64,
    pub made: Arc<Made>,
    /// One capture read on its own.
    pub capture: bool,
}

/// The unbroken signal at some time, and what was recorded before and after it: a
/// continuous recording, or one capture.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Around {
    pub here: Unbroken,
    pub before: Option<Unbroken>,
    pub after: Option<Unbroken>,
}

/// Signal without a gap in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Unbroken {
    /// From its first sample to the end of its last, seconds since 1970.
    pub from: f64,
    pub to: f64,
    /// Read without gaps: a capture read on its own otherwise.
    pub continuous: bool,
}

pub struct Timeline {
    pieces: VecDeque<Piece>,
    /// The captures, oldest first.
    marks: VecDeque<Mark>,
    bytes: usize,
    limit: usize,
    /// Seconds the longest capture marked so far holds.
    longest: f64,
    /// The next samples read without gaps do not go on from the last ones.
    broken: bool,
    /// It holds the captures of a file: nothing joins them, and none leaves.
    loaded: Option<Loaded>,
}

/// What is known of the captures of a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Loaded {
    /// The file says when each was taken.
    pub timed: bool,
}

impl Default for Timeline {
    fn default() -> Self {
        let limit = USUAL_MEGABYTES << 20;
        let (pieces, marks) = (VecDeque::new(), VecDeque::new());
        Timeline { pieces, marks, bytes: 0, limit, longest: 0.0, broken: true, loaded: None }
    }
}

impl Timeline {
    pub fn clear(&mut self) {
        *self = Timeline { limit: self.limit, ..Timeline::default() };
    }

    /// Memory it may take, in bytes. The oldest leaves when it is full.
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        self.trim();
    }

    /// Replace everything with the captures of a file, however many there are. They
    /// stay until the next `clear`.
    pub fn load(&mut self, frames: &[Arc<Frame>]) {
        self.clear();
        let length = |f: &Frame| f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0) as f64 * f.dt;
        let timed = frames.iter().all(|f| f.time > 0.0)
            && frames.windows(2).all(|w| w[1].time - length(&w[1]) >= w[0].time - w[0].dt);
        let limit = std::mem::replace(&mut self.limit, usize::MAX);
        let mut end = 0.0;
        for f in frames {
            // Without times they are laid out a little apart.
            end = if timed { f.time } else { end + length(f) * 1.25 };
            let f = Frame { time: end, ..(**f).clone() };
            self.add_capture(&f, &Default::default(), Some(Flags::default()));
        }
        self.limit = limit;
        self.loaded = Some(Loaded { timed });
    }

    /// Whether it holds the captures of a file.
    pub fn loaded(&self) -> Option<Loaded> {
        self.loaded
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// The times of the oldest and the newest sample.
    pub fn span(&self) -> Option<(f64, f64)> {
        Some((self.pieces.front()?.start, self.pieces.back()?.end()))
    }

    /// Reading stopped or the scope was set up again: what comes next is a new stretch.
    pub fn cut(&mut self) {
        self.broken = true;
    }

    fn made(&self, settings: &Settings, source: SourceKind, corrections: &Corrections) -> Arc<Made> {
        // Most captures share the settings of the one before: keep them once.
        let last = [self.marks.back().map(|m| &m.made), self.pieces.back().map(|p| &p.made)];
        let same = |m: &&Arc<Made>| m.source == source && m.settings == *settings && m.corrections == *corrections;
        let found = last.into_iter().flatten().find(same).cloned();
        found.unwrap_or_else(|| Arc::new(Made { settings: *settings, source, corrections: corrections.clone() }))
    }

    fn push(&mut self, piece: Piece) {
        self.bytes += piece.bytes();
        self.pieces.push_back(piece);
        self.trim();
    }

    fn trim(&mut self) {
        if self.loaded.is_some() {
            return;
        }
        while self.bytes > self.limit && self.pieces.len() > 1 {
            self.bytes -= self.pieces.pop_front().map_or(0, |p| p.bytes());
            // A capture goes with the first of its samples.
            let oldest = self.pieces.front().map_or(f64::MAX, |p| p.start);
            while self.marks.front().is_some_and(|m| m.start < oldest - m.dt / 2.0) {
                self.bytes -= self.marks.pop_front().map_or(0, |m| m.bytes());
            }
        }
        if let Some(first) = self.pieces.front_mut() {
            first.joined = false;
        }
    }

    /// Add a capture read on its own, which ends now (`f.time`). With no `flags` its
    /// samples are kept but it is not marked: one the software trigger did not want.
    pub fn add_capture(&mut self, f: &Frame, corrections: &Corrections, flags: Option<Flags>) {
        if self.loaded.is_some() {
            return;
        }
        let ch: [Option<Vec<i16>>; MAX_CHANNELS] = std::array::from_fn(|c| {
            let d = f.unprocessed[c].as_ref().or(f.ch[c].as_ref())?;
            Some(readings(&f.settings, c, d))
        });
        let len = ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
        if len == 0 {
            return;
        }
        let began = f.time - len as f64 * f.dt;
        let made = self.made(&f.settings, f.source, corrections);
        // A capture of a rolling trace holds again what the one before it held: only
        // what is new joins the line.
        let end = self.pieces.back().map_or(0.0, Piece::end);
        let again = self.pieces.back().is_some_and(|p| p.made == made && p.dt == f.dt);
        if f.settings.roll() && again && began < end - f.dt / 2.0 {
            let old = ((end - began) / f.dt).round().max(0.0) as usize;
            if old < len {
                let mut piece = Piece {
                    start: end,
                    dt: f.dt,
                    made: made.clone(),
                    ch: std::array::from_fn(|c| ch[c].as_ref().map(|_| Vec::new())),
                    blocks: Default::default(),
                    capture: None,
                    joined: true,
                };
                piece.append(std::array::from_fn(|c| ch[c].as_ref().map(|d| &d[old.min(d.len())..])));
                self.push(piece);
            }
            if let Some(flags) = flags {
                self.mark(f, end - old as f64 * f.dt, len, made, flags);
            }
            return;
        }
        let start = began.max(end);
        let mut piece = Piece {
            start,
            dt: f.dt,
            made: made.clone(),
            ch: std::array::from_fn(|c| ch[c].as_ref().map(|_| Vec::new())),
            blocks: Default::default(),
            capture: Some((f.t0, f.triggered)),
            joined: false,
        };
        piece.append(std::array::from_fn(|c| ch[c].as_deref()));
        self.broken = true;
        self.push(piece);
        if let Some(flags) = flags {
            self.mark(f, start, len, made, flags);
        }
    }

    /// Mark a capture made of samples read without gaps: they began `back` samples
    /// before the newest one on the timeline.
    pub fn mark_stream(&mut self, f: &Frame, back: usize, corrections: &Corrections, flags: Flags) {
        if self.loaded.is_some() {
            return;
        }
        let Some(last) = self.pieces.back().filter(|p| p.capture.is_none()) else { return };
        let len = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0).min(back);
        let start = last.end() - back as f64 * last.dt;
        if len == 0 || start < self.pieces[0].start - last.dt / 2.0 {
            return;
        }
        let made = self.made(&f.settings, f.source, corrections);
        self.mark(f, start, len, made, flags);
    }

    fn mark(&mut self, f: &Frame, start: f64, len: usize, made: Arc<Made>, flags: Flags) {
        let fine = matches!(f.source, SourceKind::File | SourceKind::Sound);
        let average = (f.settings.averaged() > 1 && !fine)
            .then(|| Box::new(std::array::from_fn(|c| f.ch[c].as_ref().map(|d| readings(&f.settings, c, d)))));
        let mark = Mark {
            seq: f.seq,
            start,
            len,
            dt: f.dt,
            t0: f.t0,
            triggered: f.triggered,
            flags,
            hw_freq: f.hw_freq,
            overload: f.overload,
            made,
            average,
            kept: fine.then(|| Arc::new(f.clone())),
        };
        self.bytes += mark.bytes();
        self.longest = self.longest.max(mark.len as f64 * mark.dt);
        // In the order of their trigger points: a picture without a trigger can reach
        // past the trigger found after it.
        let mut at = self.marks.len();
        while at > 0 && self.marks[at - 1].trigger() > mark.trigger() {
            at -= 1;
        }
        self.marks.insert(at, mark);
        self.trim();
    }

    /// The captures, oldest first.
    pub fn marks(&self) -> &VecDeque<Mark> {
        &self.marks
    }

    /// Where the capture numbered `seq` is among the marks.
    pub fn position(&self, seq: u64) -> Option<usize> {
        self.marks.iter().rposition(|m| m.seq == seq)
    }

    /// Where the capture numbered `seq` is, whose trigger point was at `trigger`:
    /// quicker than `position` among many.
    pub fn position_at(&self, seq: u64, trigger: f64) -> Option<usize> {
        self.marks_between(trigger, trigger).find(|&i| self.marks[i].seq == seq)
    }

    /// The marks whose trigger point lies between two times, as places among them.
    pub fn marks_between(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let a = self.marks.partition_point(|m| m.trigger() < from);
        let b = self.marks.partition_point(|m| m.trigger() <= to);
        a..b.max(a)
    }

    /// The marked capture that is what there is to see at time `t`: where that is a
    /// capture read on its own and not a stretch.
    pub fn mark_at(&self, t: f64) -> Option<usize> {
        let p = &self.pieces[self.nearest(t)?];
        p.capture?;
        let from = self.marks.partition_point(|m| m.trigger() < p.start - p.dt);
        (from..self.marks.len()).find(|&i| (self.marks[i].start - p.start).abs() < p.dt / 2.0)
    }

    /// The unbroken stretches of samples made in one way that reach into `from..to`.
    pub fn runs(&self, from: f64, to: f64) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        let mut first = self.first_after(from);
        while first > 0 && self.pieces.get(first).is_some_and(|p| p.joined) {
            first -= 1;
        }
        for p in self.pieces.range(first..).take_while(|p| p.start < to) {
            match runs.last_mut().filter(|r| p.joined && r.made == p.made) {
                Some(run) => {
                    run.len += p.len();
                    // A capture of a rolling trace that goes on is a stretch.
                    run.capture = false;
                }
                None => runs.push(Run {
                    start: p.start,
                    len: p.len(),
                    dt: p.dt,
                    made: p.made.clone(),
                    capture: p.capture.is_some(),
                }),
            }
        }
        runs
    }

    /// The captures whose samples reach into `from..to`.
    pub fn marks_over(&self, from: f64, to: f64) -> impl Iterator<Item = usize> + '_ {
        let range = self.marks_between(from - self.longest, to + self.longest);
        range.filter(move |&i| self.marks[i].start < to && self.marks[i].end() > from)
    }

    /// Put the averaged values of channel `c` in place of the samples, wherever a
    /// capture among the values from time `start` on has them.
    pub fn put_averages(&self, c: usize, start: f64, dt: f64, values: &mut [f32]) {
        for i in self.marks_over(start, start + values.len() as f64 * dt) {
            let m = &self.marks[i];
            let Some(average) = m.average.as_ref().and_then(|a| a[c].as_ref()) else { continue };
            let settings = &m.made.settings;
            let shift = ((m.start - start) / dt).round() as isize;
            for (k, &x) in average.iter().enumerate() {
                if let Some(v) = usize::try_from(k as isize + shift).ok().and_then(|at| values.get_mut(at)) {
                    *v = settings.ch[c].volts_at(x as f64, settings.counts_per_div()) as f32;
                }
            }
        }
    }

    /// Converter readings of `len` samples from time `start` on, across the pieces of
    /// one stretch.
    pub fn samples(&self, start: f64, len: usize) -> [Option<Vec<i16>>; MAX_CHANNELS] {
        let mut i = self.first_after(start);
        // Nothing, where the first of them has left the memory meanwhile.
        let there = |p: &&Piece| p.start <= start + p.dt / 2.0;
        let Some(first) = self.pieces.get(i).filter(there) else { return Default::default() };
        let mut skip = ((start - first.start) / first.dt).round().max(0.0) as usize;
        let mut out: [Option<Vec<i16>>; MAX_CHANNELS] =
            std::array::from_fn(|c| first.ch[c].as_ref().map(|_| Vec::new()));
        let mut left = len;
        while left > 0
            && let Some(p) = self.pieces.get(i)
        {
            let take = p.len().saturating_sub(skip).min(left);
            for c in 0..MAX_CHANNELS {
                if let (Some(out), Some(d)) = (&mut out[c], &p.ch[c]) {
                    let a = skip.min(d.len());
                    out.extend_from_slice(&d[a..(a + take).min(d.len())]);
                }
            }
            left -= take;
            skip = skip.saturating_sub(p.len());
            i += 1;
            if !self.pieces.get(i).is_some_and(|q| q.joined) {
                break;
            }
        }
        out
    }

    /// Capture `i` cut out of the samples: filtered as its settings ask, or with the
    /// averaged values it had.
    pub fn capture(&self, i: usize) -> Option<Frame> {
        let m = self.marks.get(i)?;
        if let Some(f) = &m.kept {
            return Some(Frame { seq: m.seq, time: m.end(), ..(**f).clone() });
        }
        let settings = m.made.settings;
        let raw = self.samples(m.start, m.len);
        let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] =
            std::array::from_fn(|c| raw[c].as_ref().map(|d| values(&settings, c, d)));
        let mut unprocessed: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
        match &m.average {
            Some(average) => {
                for c in 0..MAX_CHANNELS {
                    if let Some(a) = &average[c] {
                        unprocessed[c] = ch[c].replace(values(&settings, c, a));
                    }
                }
            }
            None => acquisition::filter(&settings, &m.made.corrections, m.dt, &mut ch, &mut unprocessed),
        }
        Some(Frame {
            dt: m.dt,
            t0: m.t0,
            ch,
            hw_freq: m.hw_freq,
            triggered: m.triggered,
            rolling: false,
            source: m.made.source,
            seq: m.seq,
            time: m.end(),
            settings,
            unprocessed,
            overload: m.overload,
        })
    }

    /// Of the time between `from` and `to`, the seconds of signal there are.
    pub fn seen(&self, from: f64, to: f64) -> f64 {
        let pieces = self.pieces.range(self.first_after(from)..).take_while(|p| p.start < to);
        pieces.map(|p| (p.end().min(to) - p.start.max(from)).max(0.0)).sum()
    }

    /// Add samples read without gaps, the last of them taken `now`; `lost` are missing
    /// before them.
    pub fn add_stream(
        &mut self,
        settings: &Settings,
        source: SourceKind,
        corrections: &Corrections,
        ch: [Option<&[i16]>; MAX_CHANNELS],
        lost: u64,
        now: f64,
    ) {
        if self.loaded.is_some() {
            return;
        }
        let len = ch.iter().flatten().map(|d| d.len()).max().unwrap_or(0);
        if len == 0 {
            self.broken |= lost > 0;
            return;
        }
        let dt = 1.0 / settings.sample_rate();
        // What decides what the samples mean. Trigger and display may change.
        let same = |m: &Made| {
            let s = &m.settings;
            m.source == source
                && s.ch == settings.ch
                && s.time_per_div == settings.time_per_div
                && s.peak() == settings.peak()
                && m.corrections == *corrections
        };
        let goes_on = !self.broken && self.pieces.back().is_some_and(|p| p.capture.is_none() && same(&p.made));
        self.broken = false;
        if goes_on
            && lost == 0
            && let Some(last) = self.pieces.back_mut()
            && last.len() + len <= PIECE
        {
            let before = last.bytes();
            last.append(ch);
            self.bytes += last.bytes() - before;
            return self.trim();
        }
        let previous = self.pieces.back().map_or(0.0, Piece::end);
        // Counted in samples within a stretch, so that the computer's jitter stays out.
        let start = match goes_on {
            true => previous + lost as f64 * dt,
            false => (now - len as f64 * dt).max(previous),
        };
        let made = match goes_on {
            true => self.pieces.back().map(|p| p.made.clone()),
            false => None,
        };
        let mut piece = Piece {
            start,
            dt,
            made: made.unwrap_or_else(|| self.made(settings, source, corrections)),
            ch: std::array::from_fn(|c| ch[c].map(|_| Vec::new())),
            blocks: Default::default(),
            capture: None,
            joined: goes_on && lost == 0,
        };
        piece.append(ch);
        self.push(piece);
    }

    /// The first piece that ends after `t`.
    fn first_after(&self, t: f64) -> usize {
        self.pieces.partition_point(|p| p.end() <= t)
    }

    /// The piece at time `t`, or the one nearest to it.
    fn nearest(&self, t: f64) -> Option<usize> {
        let i = self.first_after(t).min(self.pieces.len().checked_sub(1)?);
        let away = |p: &Piece| (p.start - t).max(t - p.end()).max(0.0);
        match i.checked_sub(1) {
            Some(j) if away(&self.pieces[j]) < away(&self.pieces[i]) => Some(j),
            _ => Some(i),
        }
    }

    /// For each of `columns` equal parts of `from..to`, the lowest and highest value
    /// of channel `c`. `None` where nothing was seen.
    pub fn envelope(&self, c: usize, from: f64, to: f64, columns: usize) -> Vec<Option<(f32, f32)>> {
        let mut out: Vec<Option<(f32, f32)>> = vec![None; columns];
        let width = (to - from) / columns as f64;
        if width.is_nan() || width <= 0.0 {
            return out;
        }
        for p in self.pieces.range(self.first_after(from)..).take_while(|p| p.start < to) {
            let column = |t: f64| ((t - from) / width).floor().clamp(0.0, (columns - 1) as f64) as usize;
            for k in column(p.start)..=column(p.end().min(to)) {
                let (a, b) = (from + k as f64 * width, from + (k + 1) as f64 * width);
                let index = |t: f64| ((t - p.start) / p.dt).max(0.0);
                let (i, j) = (index(a).floor() as usize, index(b).ceil() as usize);
                let Some((low, high)) = p.extent(c, i, j) else { continue };
                let volts = |x: i16| p.made.settings.ch[c].volts_at(x as f64, p.made.settings.counts_per_div()) as f32;
                let (x, y) = (volts(low), volts(high));
                let (x, y) = (x.min(y), x.max(y));
                out[k] = Some(out[k].map_or((x, y), |o| (o.0.min(x), o.1.max(y))));
            }
        }
        out
    }

    /// The unbroken signal at time `t`, or nearest to it, and its neighbours.
    pub fn around(&self, t: f64) -> Option<Around> {
        let at = self.nearest(t)?;
        let joined = |i: usize| self.pieces.get(i).is_some_and(|p| p.joined);
        // The first and last piece of the chain that piece `i` belongs to.
        let chain = |i: usize| {
            let (mut first, mut last) = (i, i);
            while first > 0 && joined(first) {
                first -= 1;
            }
            while joined(last + 1) {
                last += 1;
            }
            (first, last)
        };
        let unbroken = |(first, last): (usize, usize)| Unbroken {
            from: self.pieces[first].start,
            to: self.pieces[last].end(),
            continuous: last > first || self.pieces[first].capture.is_none(),
        };
        let (first, last) = chain(at);
        Some(Around {
            here: unbroken((first, last)),
            before: first.checked_sub(1).map(|i| unbroken(chain(i))),
            after: (last + 1 < self.pieces.len()).then(|| unbroken(chain(last + 1))),
        })
    }

    /// What to show around time `t`: `seconds` of the continuous stretch there (and no
    /// more than `most` samples), or the capture there. Where `t` falls in a gap, what
    /// is nearest.
    pub fn view(&self, t: f64, seconds: f64, most: usize) -> Option<View> {
        let at = self.nearest(t)?;
        let p = &self.pieces[at];
        // A capture that the signal goes on from is part of that stretch.
        if p.capture.is_some() && !self.pieces.get(at + 1).is_some_and(|q| q.joined) {
            return Some(View { made: p.made.clone(), dt: p.dt, start: p.start, ch: p.ch.clone(), capture: p.capture });
        }
        let (mut first, mut last) = (at, at);
        let wanted = ((seconds / p.dt).ceil() as usize).clamp(2, most);
        let half = wanted as f64 / 2.0 * p.dt;
        let t = t.clamp(p.start, p.end());
        while first > 0 && self.pieces[first].joined && self.pieces[first].start > t - half {
            first -= 1;
        }
        while last + 1 < self.pieces.len() && self.pieces[last + 1].joined && self.pieces[last].end() < t + half {
            last += 1;
        }
        let start = self.pieces[first].start;
        let total: usize = self.pieces.range(first..=last).map(Piece::len).sum();
        let centre = ((t - start) / p.dt).round() as usize;
        let from = centre.saturating_sub(wanted / 2).min(total.saturating_sub(1));
        let to = (centre + wanted.div_ceil(2)).min(total);
        let ch = std::array::from_fn(|c| {
            p.ch[c].as_ref()?;
            let mut out = Vec::with_capacity(to - from);
            let mut offset = 0;
            for q in self.pieces.range(first..=last) {
                if let Some(d) = &q.ch[c] {
                    let a = from.saturating_sub(offset).min(d.len());
                    let b = to.saturating_sub(offset).min(d.len());
                    out.extend_from_slice(&d[a..b]);
                }
                offset += q.len();
            }
            Some(out)
        });
        Some(View { made: p.made.clone(), dt: p.dt, start: start + from as f64 * p.dt, ch, capture: None })
    }

    /// The time to go to from `t` for one step back or forth: by `by` seconds in a
    /// continuous stretch, but at least to the next capture.
    pub fn step(&self, t: f64, by: f64) -> f64 {
        let Some(at) = self.nearest(t) else { return t };
        let p = &self.pieces[at];
        let middle = |p: &Piece| (p.start + p.end()) / 2.0;
        let moved = t + by;
        if p.capture.is_none() && moved >= p.start && moved <= p.end() {
            return moved;
        }
        let beyond = if by < 0.0 {
            self.pieces.range(..at).rfind(|q| q.capture.is_none() || middle(q) <= moved.max(middle(q)))
        } else {
            self.pieces.get(at + 1)
        };
        // A long step passes the captures within it.
        let far = self.nearest(moved).filter(|&i| if by < 0.0 { i < at } else { i > at });
        let to = far.map(|i| &self.pieces[i]).or(beyond);
        to.map_or(if by < 0.0 { p.start } else { p.end() }, |q| match q.capture {
            Some(_) => middle(q),
            None => moved.clamp(q.start, q.end()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::frame;

    /// 100 kS/s.
    fn settings() -> Settings {
        Settings { time_per_div: 5e-3, ..Settings::default() }
    }

    fn feed(t: &mut Timeline, s: &Settings, from: usize, n: usize, lost: u64, now: f64) {
        let d: Vec<i16> = (from..from + n).map(|i| (i % 100) as i16).collect();
        t.add_stream(s, SourceKind::Demo, &Default::default(), [Some(&d), None, None, None], lost, now);
    }

    #[test]
    fn readings_come_back_from_the_values() {
        let mut s = settings();
        (s.ch[0].offset_div, s.ch[0].invert, s.ch[0].probe) = (1.3, true, 10.0);
        for x in -128..=127 {
            assert_eq!(s.ch[0].counts(s.ch[0].volts(x as f64) as f32 as f64) as i16, x as i16);
        }
    }

    #[test]
    fn sixteen_bit_readings_are_kept_whole() {
        let mut capabilities = ownoscope_instruments::owon_vds::device::capabilities(5);
        capabilities.bits = 16;
        let mut s = settings();
        s.limits = crate::limits::Limits::of(&capabilities);
        s.ch[0].invert = true;
        let per_div = s.counts_per_div();
        for x in [-32768i32, -20000, -257, -1, 0, 1, 255, 256, 12345, 32767] {
            let volts = s.ch[0].volts_at(x as f64, per_div) as f32;
            assert_eq!(i32::from(s.ch[0].counts_at(volts as f64, per_div)), x);
        }
        let d: Vec<i16> = (0..5000).map(|i| (i * 13 % 60000 - 30000) as i16).collect();
        let mut t = Timeline::default();
        t.add_stream(&s, SourceKind::Demo, &Default::default(), [Some(&d), None, None, None], 0, 100.0);
        let got = t.samples(t.span().unwrap().0, 5000);
        assert_eq!(got[0].as_deref(), Some(&d[..]));
    }

    #[test]
    fn a_stretch_is_joined_and_a_loss_is_a_gap() {
        let s = settings();
        let mut t = Timeline::default();
        let mut done = 0;
        for k in 0..100 {
            feed(&mut t, &s, done, 1000, 0, 1000.0 + k as f64 * 0.013);
            done += 1000;
        }
        let (a, b) = t.span().unwrap();
        assert!((b - a - 1.0).abs() < 1e-6, "{a} {b}");
        // Across the boundary of two pieces.
        let at = a + 65_000.0 * 1e-5;
        let v = t.view(at, 0.05, 100_000).unwrap();
        assert!(v.capture.is_none());
        let d = v.ch[0].clone().unwrap();
        assert_eq!(d.len(), 5000);
        let first = ((v.start - a) / 1e-5).round() as usize;
        assert!(d.iter().enumerate().all(|(i, &x)| x == ((first + i) % 100) as i16));
        // 0.5 s missing: the view stops at the gap.
        feed(&mut t, &s, done, 1000, 50_000, 1002.0);
        assert!((t.span().unwrap().1 - b - 0.51).abs() < 1e-6);
        let v = t.view(b - 0.001, 0.05, 100_000).unwrap();
        assert!((v.start + v.ch[0].as_ref().unwrap().len() as f64 * v.dt - b).abs() < 1e-6);
        let seen: Vec<bool> = t.envelope(0, b - 0.25, b + 0.75, 4).iter().map(Option::is_some).collect();
        assert_eq!(seen, [true, false, false, true]);
    }

    #[test]
    fn what_lies_before_and_after_is_told() {
        let s = settings();
        let mut t = Timeline::default();
        let mut f = frame(s, [Some(vec![0.0; 1000]), None]);
        (f.time, f.dt) = (10.0, 1e-5);
        t.add_capture(&f, &Default::default(), Some(Flags::default()));
        feed(&mut t, &s, 0, 70_000, 0, 20.0);
        feed(&mut t, &s, 0, 1000, 0, 20.01);
        f.time = 30.0;
        t.add_capture(&f, &Default::default(), Some(Flags::default()));
        let a = t.around(19.9).unwrap();
        assert!(a.here.continuous && (a.here.to - a.here.from - 0.71).abs() < 1e-6, "{a:?}");
        let (before, after) = (a.before.unwrap(), a.after.unwrap());
        assert!(!before.continuous && (before.to - 10.0).abs() < 1e-6);
        assert!(!after.continuous && (after.to - 30.0).abs() < 1e-6);
        let first = t.around(0.0).unwrap();
        assert_eq!((first.here, first.before, first.after), (before, None, Some(a.here)));
    }

    #[test]
    fn other_settings_make_another_stretch_that_keeps_its_own() {
        let mut s = settings();
        let mut t = Timeline::default();
        feed(&mut t, &s, 0, 1000, 0, 10.0);
        s.step_volts(0, 1);
        t.cut();
        feed(&mut t, &s, 0, 1000, 0, 20.0);
        let (old, new) = (t.view(9.995, 0.01, 10_000).unwrap(), t.view(19.995, 0.01, 10_000).unwrap());
        assert_eq!(new.made.settings, s);
        assert_ne!(old.made.settings, s);
        // In the gap between them, the nearer.
        assert_eq!(t.view(12.0, 0.01, 10_000).unwrap().made.settings, old.made.settings);
    }

    #[test]
    fn the_oldest_leave_when_the_memory_is_full() {
        let s = settings();
        let mut t = Timeline::default();
        t.set_limit(600_000);
        for k in 0..100 {
            feed(&mut t, &s, k * 5000, 5000, 0, 100.0 + k as f64 * 0.05);
        }
        assert!(t.bytes() <= 600_000, "{}", t.bytes());
        let (a, b) = t.span().unwrap();
        assert!(b - a > 1.5 && b - a < 3.0, "{}", b - a);
        let all: usize = t.pieces.iter().map(Piece::bytes).sum();
        assert_eq!(all, t.bytes());
        t.clear();
        assert!(t.is_empty() && t.bytes() == 0 && t.span().is_none());
    }

    #[test]
    fn captures_stand_apart_and_are_stepped_through() {
        let s = Settings::default();
        let mut t = Timeline::default();
        for k in 0..5u64 {
            let mut f = frame(s, [Some(vec![k as f32 * 0.1; 1000]), None]);
            f.time = 10.0 + k as f64;
            f.t0 = -2e-4;
            f.seq = k + 1;
            t.add_capture(&f, &Default::default(), Some(Flags::default()));
        }
        let v = t.view(12.1, 1.0, 10_000).unwrap();
        assert_eq!(v.capture, Some((-2e-4, true)));
        assert!((v.start - 11.999).abs() < 1e-6);
        // A short step goes to the next capture, a long one passes several.
        let at = t.step(12.0 - 5e-4, -0.01);
        assert!((at - 10.9995).abs() < 1e-6, "{at}");
        assert!((t.step(at, 0.01) - 11.9995).abs() < 1e-6);
        assert!((t.step(13.9995, -3.0) - 10.9995).abs() < 1e-6);
        // At the ends it stays.
        assert!(t.step(9.9995, -1.0) <= 9.9995);
        assert!(t.step(13.9995, 1.0) >= 13.9995);
        // Drawn over the whole time, each capture is seen.
        assert_eq!(t.envelope(0, 9.5, 14.5, 5).iter().flatten().count(), 5);
        assert_eq!(t.envelope(1, 9.5, 14.5, 5).iter().flatten().count(), 0);
    }

    #[test]
    fn captures_of_a_rolling_trace_share_their_samples() {
        let s = Settings { time_per_div: 1.0, ..Settings::default() };
        let mut t = Timeline::default();
        for k in 0..3u64 {
            // 1000 samples of 1 ms each, taken half a second apart.
            let mut f = frame(s, [Some((0..1000).map(|i| ((i + 500 * k as usize) % 50) as f32 * 0.1).collect()), None]);
            (f.seq, f.time, f.dt) = (k, 100.0 + 0.5 * k as f64, 1e-3);
            t.add_capture(&f, &Default::default(), Some(Flags::default()));
        }
        let (a, b) = t.span().unwrap();
        assert!((a - 99.0).abs() < 1e-3 && (b - 101.0).abs() < 1e-3, "{a} {b}");
        let (first, last) = (t.capture(0).unwrap(), t.capture(2).unwrap());
        assert_eq!(first.ch[0].as_ref().unwrap().len(), 1000);
        assert_eq!(last.ch[0].as_ref().unwrap().len(), 1000);
        assert_eq!(last.ch[0].as_ref().unwrap()[500], first.ch[0].as_ref().unwrap()[1500 % 1000]);
    }

    #[test]
    fn a_capture_is_cut_out_of_a_stretch() {
        let mut s = settings();
        let mut t = Timeline::default();
        let corrections = Default::default();
        let d: Vec<i16> = (0..200_000).map(|i| (i % 100) as i16).collect();
        // Over the end of a piece.
        for part in d.chunks(30_000) {
            t.add_stream(&s, SourceKind::Demo, &corrections, [Some(part), None, None, None], 0, 50.0);
        }
        let mut f = frame(s, [Some(vec![0.0; 5000]), None]);
        (f.seq, f.t0, f.dt) = (7, -0.01, 1e-5);
        t.mark_stream(&f, 150_000, &corrections, Flags { matched: true, failed: false });
        let c = t.capture(0).unwrap();
        assert_eq!((c.seq, c.t0, t.marks()[0].flags.matched), (7, -0.01, true));
        let got = c.ch[0].as_ref().unwrap();
        assert_eq!(got.len(), 5000);
        let want = |i: usize| s.ch[0].volts(((200_000 - 150_000 + i) % 100) as f64) as f32;
        assert!(got.iter().enumerate().all(|(i, &v)| v == want(i)));
        // Averaged: the average is the trace, the samples as taken beside it.
        s.average = 4;
        let mut f = frame(s, [Some(vec![0.5; 5000]), None]);
        (f.seq, f.dt) = (8, 1e-5);
        t.mark_stream(&f, 10_000, &corrections, Flags::default());
        let c = t.capture(1).unwrap();
        // In 8 bits like the samples.
        let eight = s.ch[0].volts(s.ch[0].counts(0.5) as f64) as f32;
        assert_eq!(c.ch[0].as_ref().unwrap()[3], eight);
        assert!(c.unprocessed[0].as_ref().is_some_and(|u| u.len() == 5000 && u[3] != eight));
        assert_eq!((t.position(8), t.mark_at(0.0), t.marks_between(0.0, 100.0).len()), (Some(1), None, 2));
        // Longer ago than the timeline reaches: no mark.
        t.mark_stream(&f, 300_000, &corrections, Flags::default());
        assert_eq!(t.marks().len(), 2);
    }

    #[test]
    fn captures_leave_with_their_samples_and_unwanted_ones_are_not_marked() {
        let s = Settings::default();
        let mut t = Timeline::default();
        for k in 0..100u64 {
            let mut f = frame(s, [Some(vec![0.0; 1000]), None]);
            (f.seq, f.time) = (k, 10.0 + k as f64);
            t.add_capture(&f, &Default::default(), (k % 2 == 0).then(Flags::default));
        }
        assert_eq!(t.marks().len(), 50);
        t.set_limit(t.bytes() / 2);
        assert!(t.marks().len() < 30 && !t.marks().is_empty());
        let newest = t.marks().len() - 1;
        assert_eq!(t.mark_at(t.marks()[newest].start), Some(newest));
        let all: usize =
            t.pieces.iter().map(Piece::bytes).sum::<usize>() + t.marks.iter().map(Mark::bytes).sum::<usize>();
        assert_eq!(all, t.bytes());
        assert!(t.marks()[0].start >= t.span().unwrap().0 - 1e-3);
    }
}

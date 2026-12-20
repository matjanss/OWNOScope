//! What the settings may be on the scope they are for: its `Capabilities`, carried by
//! the `Settings` themselves, so that whoever has the settings (a front end, auto set,
//! auto ranging) goes by the lists of the scope that is open. The core sets them when
//! it opens a device (`Shared::on_scope`); they stay when it goes, and are not saved.

use crate::settings::Chan;
use std::sync::Mutex;

use ownoscope_instruments::lock::Locked;
use ownoscope_instruments::owon_vds::device;
use ownoscope_instruments::scope::capabilities::nearest;
use ownoscope_instruments::scope::setup::{Coupling as C, TriggerKind};
use ownoscope_instruments::scope::{Capabilities, Scope};

use crate::settings::{Acquire, Coupling, HOLDOFF_RANGE, Settings, TrigKind, WIDTH_RANGE};

/// Divisions from the centre that the position knob goes.
pub const KNOB: f64 = 4.0;

/// The capabilities of the scope the settings are for. Until one has been opened they
/// are the VDS1022's, and nothing is brought to them (`Settings::fit`): what was saved
/// with a scope that is yet to be opened stays as it was.
#[derive(Clone, Copy)]
pub struct Limits {
    of: &'static Capabilities,
    known: bool,
}

/// Every scope's capabilities seen so far. `Settings` are copied about, so they point
/// here; a session sees few different scopes, and the same one is kept once.
static SEEN: Mutex<Vec<&'static Capabilities>> = Mutex::new(Vec::new());

impl Limits {
    pub fn of(scope: &Capabilities) -> Limits {
        let mut seen = SEEN.locked();
        let of = match seen.iter().find(|c| **c == scope) {
            Some(c) => c,
            None => {
                let kept: &'static Capabilities = Box::leak(Box::new(scope.clone()));
                seen.push(kept);
                kept
            }
        };
        Limits { of, known: true }
    }

    /// Whether these are the same scope's, or both nobody's.
    pub fn same(&self, other: &Limits) -> bool {
        self.known == other.known && std::ptr::eq(self.of, other.of)
    }

    /// Whether a scope has been opened, and these are its.
    pub fn known(&self) -> bool {
        self.known
    }

    /// Bits of the converter.
    pub fn bits(&self) -> u8 {
        self.of.bits
    }

    pub fn volts(&self) -> &'static [f64] {
        &self.of.volts_per_div
    }

    pub fn times(&self) -> &'static [f64] {
        &self.of.time_per_div
    }

    /// The record lengths there are to choose from, empty if there is no choice.
    pub fn records(&self) -> &'static [usize] {
        &self.of.records
    }

    /// How many channels the scope has (at most `MAX_CHANNELS`, at least one).
    pub fn channels(&self) -> usize {
        self.of.channels.clamp(1, ownoscope_instruments::scope::MAX_CHANNELS)
    }

    pub fn widest(&self) -> f64 {
        self.volts().last().copied().unwrap_or(1.0)
    }

    /// The finest range of at least `volts` per division, the widest if none is.
    pub fn volts_at_least(&self, volts: f64) -> f64 {
        self.volts().iter().copied().find(|&v| v >= volts * 0.999).unwrap_or(self.widest())
    }

    /// The fastest timebase of at least `seconds` per division, the slowest if none is.
    pub fn time_at_least(&self, seconds: f64) -> f64 {
        let times = self.times();
        times.iter().copied().find(|&t| t >= seconds * 0.999).or(times.last().copied()).unwrap_or(seconds)
    }

    pub fn offers(&self, kind: TrigKind) -> bool {
        self.of.trigger.offers(match kind {
            TrigKind::Edge => TriggerKind::Edge,
            TrigKind::Pulse => TriggerKind::Pulse,
            TrigKind::Slope => TriggerKind::Slope,
            TrigKind::Video => TriggerKind::Video,
        })
    }

    pub fn couples(&self, coupling: Coupling) -> bool {
        self.of.couplings.contains(&match coupling {
            Coupling::DC => C::DC,
            Coupling::AC => C::AC,
            Coupling::GND => C::Ground,
        })
    }

    /// Divisions from the centre the position of a channel goes at `volts_per_div`.
    pub fn position(&self, volts_per_div: f64) -> f64 {
        (self.of.offset_limit_at(volts_per_div) / volts_per_div).min(KNOB)
    }

    /// The holdoffs and the pulse widths this scope takes, of those the program sets.
    pub fn holdoff(&self) -> std::ops::RangeInclusive<f64> {
        common(&self.of.trigger.holdoff, &HOLDOFF_RANGE)
    }

    pub fn width(&self) -> std::ops::RangeInclusive<f64> {
        common(&self.of.trigger.width, &WIDTH_RANGE)
    }
}

type Range = std::ops::RangeInclusive<f64>;

fn common(a: &Range, b: &Range) -> Range {
    let (from, to) = (a.start().max(*b.start()), a.end().min(*b.end()));
    if from <= to { from..=to } else { b.clone() }
}

impl Default for Limits {
    fn default() -> Limits {
        static VDS1022: std::sync::OnceLock<Limits> = std::sync::OnceLock::new();
        *VDS1022.get_or_init(|| Limits { known: false, ..Limits::of(&device::capabilities(5)) })
    }
}

impl std::ops::Deref for Limits {
    type Target = Capabilities;
    fn deref(&self) -> &Capabilities {
        self.of
    }
}

/// Always equal: `Settings` are compared to see whether a setting was changed, or a
/// capture was made with them, and which scope they are for is neither. `same` tells
/// two of them apart.
impl PartialEq for Limits {
    fn eq(&self, _: &Limits) -> bool {
        true
    }
}

impl std::fmt::Debug for Limits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Limits({} ranges, {} timebases)", self.volts().len(), self.times().len())
    }
}

/// `value`, or the one of `list` it is nearest to where the list has not got it. One
/// that is only rounded differently counts as had.
fn snapped(list: &[f64], value: f64) -> f64 {
    match list.get(nearest(list, value)) {
        Some(&v) => v,
        None => value,
    }
}

/// The place `by` steps from the one nearest to `value`, and no further than the ends.
fn stepped(list: &[f64], value: f64, by: isize) -> f64 {
    let place = nearest(list, value).saturating_add_signed(by).min(list.len().saturating_sub(1));
    list.get(place).copied().unwrap_or(value)
}

impl Settings {
    /// The settings for a scope just opened, where no core keeps them: its limits, and
    /// the probe factors it has.
    pub fn for_scope(mut self, scope: &dyn Scope) -> Settings {
        self.limits = Limits::of(scope.capabilities());
        self.take_probes(scope);
        self.fit();
        self
    }

    /// Take over the probe factors a scope keeps itself. True if that changed any.
    pub fn take_probes(&mut self, scope: &dyn Scope) -> bool {
        let mut changed = false;
        for (ch, probe) in self.ch.iter_mut().zip(scope.probes().unwrap_or_default()) {
            changed |= ch.probe != probe;
            ch.probe = probe;
        }
        changed
    }

    /// Go `by` ranges wider (below 0: finer).
    pub fn step_volts(&mut self, c: usize, by: isize) {
        let ch = &mut self.ch[c];
        ch.volts_per_div = stepped(self.limits.volts(), ch.volts_per_div, by);
    }

    /// Go `by` timebases slower (below 0: faster).
    pub fn step_time(&mut self, by: isize) {
        self.time_per_div = stepped(self.limits.times(), self.time_per_div, by);
    }

    /// The place of a channel's range in `Limits::volts`.
    pub fn range(&self, c: usize) -> usize {
        nearest(self.limits.volts(), self.ch[c].volts_per_div)
    }

    /// The place of the timebase in `Limits::times`.
    pub fn timebase(&self) -> usize {
        nearest(self.limits.times(), self.time_per_div)
    }

    /// Bring everything to what the scope has: the nearest range and timebase, and the
    /// usual choice for one it has not got. Nothing until a scope has been opened.
    pub fn fit(&mut self) {
        let has = self.limits;
        if !has.known {
            return;
        }
        for (c, ch) in self.ch.iter_mut().enumerate() {
            if c >= has.channels() {
                ch.on = false;
            }
            ch.volts_per_div = snapped(has.volts(), ch.volts_per_div);
            let reach = has.position(ch.volts_per_div);
            ch.offset_div = ch.offset_div.clamp(-reach, reach);
            if !has.couples(ch.coupling) {
                ch.coupling = Coupling::DC;
            }
        }
        self.time_per_div = snapped(has.times(), self.time_per_div);
        if self.acquire == Acquire::Peak && !has.peak_detect {
            self.acquire = Acquire::Sample;
        }
        let (holdoff, width) = (has.holdoff(), has.width());
        let t = &mut self.trigger;
        t.source = Chan::new(t.source.index(), has.channels());
        t.external &= has.trigger.external;
        t.alternate &= has.trigger.alternate;
        for kind in [&mut t.kind, &mut t.second.kind] {
            if !has.offers(*kind) {
                *kind = TrigKind::Edge;
            }
        }
        for v in [&mut t.holdoff, &mut t.second.holdoff] {
            *v = v.clamp(*holdoff.start(), *holdoff.end());
        }
        for v in [&mut t.width, &mut t.second.width] {
            *v = v.clamp(*width.start(), *width.end());
        }
    }

    /// These settings on a scope that can do this.
    pub fn on(mut self, scope: &Capabilities) -> Settings {
        self.limits = Limits::of(scope);
        self.fit();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ownoscope_instruments::scope::mock;

    #[test]
    fn settings_for_the_vds1022_stay_as_they_are_on_it() {
        let mut s = Settings { limits: Limits::of(&device::capabilities(5)), ..Settings::default() };
        (s.trigger.external, s.trigger.kind, s.acquire) = (true, TrigKind::Slope, Acquire::Peak);
        for &v in s.limits.volts() {
            for &t in s.limits.times() {
                (s.ch[0].volts_per_div, s.time_per_div) = (v, t);
                let mut fitted = s;
                fitted.fit();
                assert_eq!(fitted, s);
            }
        }
    }

    #[test]
    fn another_scope_gets_the_nearest_it_has() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].coupling, s.ch[0].offset_div) = (0.005, Coupling::GND, 3.0);
        (s.ch[1].volts_per_div, s.time_per_div) = (20.0, 100.0);
        (s.trigger.kind, s.trigger.alternate, s.acquire) = (TrigKind::Video, true, Acquire::Peak);
        s.trigger.holdoff = 20.0;
        let got = s.on(&mock::capabilities());
        assert_eq!((got.ch[0].volts_per_div, got.ch[0].coupling), (0.005, Coupling::DC));
        assert_eq!((got.ch[1].volts_per_div, got.time_per_div), (10.0, 10.0));
        // 10 V of offset at 10 V/div is one division.
        assert_eq!((got.ch[0].offset_div, got.ch[1].offset_div), (3.0, -1.0));
        assert_eq!((got.trigger.kind, got.trigger.alternate, got.acquire), (TrigKind::Edge, false, Acquire::Sample));
        assert_eq!(got.trigger.holdoff, 10.0);
        // Before a scope is there nothing is moved, whatever was saved.
        let mut waiting = s;
        waiting.fit();
        assert_eq!(waiting, s);
    }

    #[test]
    fn steps_stop_at_the_ends() {
        let mut s = Settings::default().on(&mock::capabilities());
        s.step_volts(0, 100);
        s.step_time(-100);
        assert_eq!((s.ch[0].volts_per_div, s.time_per_div), (10.0, 1e-9));
        s.step_volts(0, -1);
        s.step_time(1);
        assert_eq!((s.ch[0].volts_per_div, s.time_per_div), (5.0, 2e-9));
        assert_eq!((s.range(0), s.timebase()), (10, 1));
    }

    #[test]
    fn the_same_scope_is_kept_once() {
        let caps = mock::capabilities();
        assert!(Limits::of(&caps).same(&Limits::of(&caps.clone())));
        assert!(!Limits::of(&caps).same(&Limits::default()));
        assert!(!Limits::default().known());
    }
}

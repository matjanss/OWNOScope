//! The user's `Settings` as the instrument layer's `Setup`, and back. A `Setup` holds
//! what the scope's inputs see: the probe factor, the current display and inversion
//! stay here. Inversion mirrors the position, the levels and the edge before they reach
//! the driver, as `Vds1022::configure` has always done. Averaging and high resolution
//! are the program's, and so is the time per division: the scope is given a sample
//! rate and where the trigger sits in its record.
//!
//! `take` brings back what a scope took or what was changed on it: only the parts that
//! differ from what `setup` makes of the settings are written, so settings that went
//! through unchanged stay exactly as they were.

#[cfg(test)]
use ownoscope_instruments::scope::Acquisition;
use ownoscope_instruments::scope::Setup;
use ownoscope_instruments::scope::setup::{
    Channel, Condition, Coupling as C, Kind, Slope as S, Sweep, Trigger, TriggerOn, Video, VideoStandard as VS,
    VideoSync as VY, WidthIs as W,
};

use crate::limits::Limits;
#[cfg(test)]
use crate::settings::MultiOut;
use crate::settings::{
    Acquire, ChannelSettings, Coupling, Settings, Slope, TrigKind, TrigMode, TriggerSettings, VideoStandard, VideoSync,
    WidthIs,
};
#[cfg(test)]
use crate::vds1022::{PortUse, Vds1022};

/// How the scope captures for these settings: in roll mode at the slow timebases.
#[cfg(test)]
pub fn acquisition(s: &Settings) -> Acquisition {
    if s.roll() { Acquisition::Roll } else { Acquisition::Triggered }
}

/// What the scope is set to for streaming: the trigger is not used, so it is the
/// source channel's edge in auto; peak detect as asked.
pub fn streaming(s: &Settings, peak: bool) -> Setup {
    let mut s = *s;
    (s.acquire, s.trigger.mode) = (if peak { Acquire::Peak } else { Acquire::Sample }, TrigMode::Auto);
    (s.trigger.kind, s.trigger.alternate, s.trigger.external) = (TrigKind::Edge, false, false);
    setup(&s)
}

/// What the VDS1022's multi port puts out when it is not the trigger input.
#[cfg(test)]
pub fn multi_port(s: &Settings) -> PortUse {
    match s.multi {
        MultiOut::Trigger => PortUse::TriggerOut,
        MultiOut::PassFail | MultiOut::Level => PortUse::Level,
    }
}

/// Set the VDS1022 up for these settings, as the capture thread does through `Scope`:
/// the command lists are checked against this.
#[cfg(test)]
pub fn configure(d: &mut Vds1022, s: &Settings) -> Result<(), String> {
    d.set_multi_output(multi_port(s));
    d.configure(&setup(s), acquisition(s))
}

/// Set the VDS1022 up to stream at the rate of these settings. The capture thread
/// goes through `Scope`; the command lists are checked against this.
#[cfg(test)]
pub fn configure_stream(d: &mut Vds1022, s: &Settings, peak: bool) -> Result<(), String> {
    d.set_multi_output(multi_port(s));
    d.configure(&streaming(s, peak), Acquisition::Stream)
}

/// What the scope is to be set to for these settings.
pub fn setup(s: &Settings) -> Setup {
    let t = &s.trigger;
    let sweep = match t.mode {
        TrigMode::Auto => Sweep::Auto,
        TrigMode::Normal => Sweep::Normal,
        // Averaging a single shot needs the scope to keep capturing.
        TrigMode::Single if s.averaged() > 1 => Sweep::Normal,
        TrigMode::Single => Sweep::Single,
    };
    let on = if s.alternating() {
        TriggerOn::Alternate((0..s.channels()).map(|c| condition(&s.triggering_on(c))).collect())
    } else if t.external {
        TriggerOn::External { slope: slope(t.slope), holdoff: t.holdoff }
    } else {
        TriggerOn::Channel { channel: t.source.index(), condition: condition(s) }
    };
    Setup {
        channels: s.ch.iter().take(s.channels()).map(|c| channel(c, &s.limits)).collect(),
        time_per_div: s.tdiv(),
        sample_rate: s.sample_rate(),
        trigger_at: s.hpos,
        peak_detect: s.peak(),
        trigger: Trigger { sweep, on },
    }
}

fn channel(c: &ChannelSettings, has: &Limits) -> Channel {
    let volts_per_div = c.volts_per_div;
    Channel {
        on: c.on,
        coupling: match c.coupling {
            Coupling::DC => C::DC,
            Coupling::AC => C::AC,
            Coupling::GND => C::Ground,
        },
        volts_per_div,
        // The centre line is `hardware_offset_div` below the 0 V line.
        offset: -c.hardware_offset_div() * volts_per_div,
        // Only where the scope is to be told.
        probe: if has.own_probe { c.probe } else { 1.0 },
        bandwidth_limit: c.bandwidth_limit && has.bandwidth_limit.is_some(),
    }
}

/// What the source channel of `s` waits for, as its input sees it.
fn condition(s: &Settings) -> Condition {
    let t = &s.trigger;
    let ch = &s.ch[t.source];
    let input = |value: f64| ch.sign() * value / ch.scale();
    let kind = match t.kind {
        TrigKind::Edge => Kind::Edge,
        TrigKind::Pulse => Kind::Pulse { width_is: width_is(t.width_is), width: t.width },
        TrigKind::Slope => Kind::Slope { other_level: input(t.level2), width_is: width_is(t.width_is), width: t.width },
        TrigKind::Video => Kind::Video(Video { standard: standard(t.standard), sync: sync(t.sync), line: t.line }),
    };
    let edge = if ch.invert { slope(t.slope).other() } else { slope(t.slope) };
    Condition { kind, slope: edge, level: input(t.level), holdoff: t.holdoff }
}

/// Take into `s` what differs in `got` from `setup(s)`: what the scope took, or what
/// was changed on the scope itself.
pub fn take(s: &mut Settings, got: &Setup) {
    let mine = setup(s);
    if mine == *got {
        return;
    }
    for ((cs, now), want) in s.ch.iter_mut().zip(&mine.channels).zip(&got.channels) {
        take_channel(cs, now, want);
    }
    // The rate, not `time_per_div`: what can be changed from its own side goes by that.
    if got.sample_rate != mine.sample_rate {
        s.time_per_div = tdiv_for(got.sample_rate, s);
    }
    if got.trigger_at != mine.trigger_at {
        s.hpos = got.trigger_at.clamp(0.0, 1.0);
    }
    if got.peak_detect != mine.peak_detect {
        s.acquire = if got.peak_detect { Acquire::Peak } else { Acquire::Sample };
    }
    if got.trigger.sweep != mine.trigger.sweep {
        s.trigger.mode = match got.trigger.sweep {
            Sweep::Auto => TrigMode::Auto,
            Sweep::Normal => TrigMode::Normal,
            Sweep::Single => TrigMode::Single,
        };
    }
    if got.trigger.on == mine.trigger.on {
        return;
    }
    match (&got.trigger.on, &mine.trigger.on) {
        (TriggerOn::Alternate(want), now) => {
            let now: Vec<_> = match now {
                TriggerOn::Alternate(now) => now.iter().map(Some).collect(),
                _ => vec![None; want.len()],
            };
            (s.trigger.alternate, s.trigger.external) = (true, false);
            for (c, (want, now)) in want.iter().zip(now).enumerate().take(s.channels()) {
                let ch = s.ch[c];
                s.edit_trigger_of(c, |t| take_condition(t, &ch, now, want));
            }
        }
        (TriggerOn::External { slope: edge, holdoff }, _) => {
            (s.trigger.alternate, s.trigger.external) = (false, true);
            (s.trigger.slope, s.trigger.holdoff) = (back_slope(*edge), *holdoff);
        }
        (TriggerOn::Channel { channel, condition: want }, now) => {
            if s.alternating() {
                s.trigger.alternate = false;
            }
            s.trigger.external = false;
            let c = (*channel).min(s.channels() - 1);
            let now = match now {
                TriggerOn::Channel { channel, condition } if *channel == c => Some(condition),
                _ => None,
            };
            s.set_trigger_source(c);
            let ch = s.ch[c];
            take_condition(&mut s.trigger, &ch, now, want);
        }
    }
}

fn take_channel(cs: &mut ChannelSettings, now: &Channel, want: &Channel) {
    if want == now {
        return;
    }
    cs.on = want.on;
    cs.coupling = match want.coupling {
        C::DC => Coupling::DC,
        C::AC => Coupling::AC,
        C::Ground => Coupling::GND,
    };
    if want.probe != now.probe {
        cs.probe = want.probe;
    }
    if want.bandwidth_limit != now.bandwidth_limit {
        cs.bandwidth_limit = want.bandwidth_limit;
    }
    if want.volts_per_div != now.volts_per_div {
        cs.volts_per_div = want.volts_per_div;
    }
    if want.volts_per_div != now.volts_per_div || want.offset != now.offset {
        cs.offset_div = -cs.sign() * want.offset / cs.volts_per_div;
    }
}

/// The timebase whose sample rate is nearest to `rate`, the one nearest to `now` among
/// equals (all fast timebases sample at the highest rate).
fn tdiv_for(rate: f64, now: &Settings) -> f64 {
    let distance = |t: f64| {
        let s = Settings { time_per_div: t, ..*now };
        ((s.sample_rate() / rate).ln().abs(), (t / now.time_per_div).ln().abs())
    };
    let order = |a: &f64, b: &f64| distance(*a).partial_cmp(&distance(*b)).unwrap_or(std::cmp::Ordering::Equal);
    now.limits.times().iter().copied().min_by(order).unwrap_or(now.time_per_div)
}

/// Write into `t`, the trigger of channel `ch`, what differs in `want` from `now` (all
/// of it without `now`).
fn take_condition(t: &mut TriggerSettings, ch: &ChannelSettings, now: Option<&Condition>, want: &Condition) {
    let tip = |value: f64| ch.sign() * value * ch.scale();
    let differs = |f: fn(&Condition) -> Option<f64>| now.is_none_or(|n| f(n) != f(want));
    if differs(|c| Some(c.level)) {
        t.level = tip(want.level);
    }
    if now.is_none_or(|n| n.slope != want.slope) {
        let edge = back_slope(want.slope);
        t.slope = if ch.invert { edge.other() } else { edge };
    }
    if differs(|c| Some(c.holdoff)) {
        t.holdoff = want.holdoff;
    }
    if now.is_some_and(|n| n.kind == want.kind) {
        return;
    }
    match want.kind {
        Kind::Edge => t.kind = TrigKind::Edge,
        Kind::Pulse { width_is, width } => {
            (t.kind, t.width_is, t.width) = (TrigKind::Pulse, back_width_is(width_is), width);
        }
        Kind::Slope { other_level, width_is, width } => {
            (t.kind, t.width_is, t.width) = (TrigKind::Slope, back_width_is(width_is), width);
            let other = |c: &Condition| match c.kind {
                Kind::Slope { other_level, .. } => Some(other_level),
                _ => None,
            };
            if differs(other) {
                t.level2 = tip(other_level);
            }
        }
        Kind::Video(v) => {
            t.kind = TrigKind::Video;
            t.standard = match v.standard {
                VS::Ntsc => VideoStandard::Ntsc,
                VS::Pal => VideoStandard::Pal,
                VS::Secam => VideoStandard::Secam,
            };
            t.sync = match v.sync {
                VY::Line => VideoSync::Line,
                VY::Field => VideoSync::Field,
                VY::Odd => VideoSync::Odd,
                VY::Even => VideoSync::Even,
                VY::LineNumber => VideoSync::LineNumber,
            };
            t.line = v.line;
        }
    }
}

fn slope(s: Slope) -> S {
    match s {
        Slope::Rising => S::Rising,
        Slope::Falling => S::Falling,
    }
}

fn back_slope(s: S) -> Slope {
    match s {
        S::Rising => Slope::Rising,
        S::Falling => Slope::Falling,
    }
}

fn width_is(w: WidthIs) -> W {
    match w {
        WidthIs::Longer => W::Longer,
        WidthIs::Equal => W::Equal,
        WidthIs::Shorter => W::Shorter,
    }
}

fn back_width_is(w: W) -> WidthIs {
    match w {
        W::Longer => WidthIs::Longer,
        W::Equal => WidthIs::Equal,
        W::Shorter => WidthIs::Shorter,
    }
}

fn standard(v: VideoStandard) -> VS {
    match v {
        VideoStandard::Ntsc => VS::Ntsc,
        VideoStandard::Pal => VS::Pal,
        VideoStandard::Secam => VS::Secam,
    }
}

fn sync(v: VideoSync) -> VY {
    match v {
        VideoSync::Line => VY::Line,
        VideoSync::Field => VY::Field,
        VideoSync::Odd => VY::Odd,
        VideoSync::Even => VY::Even,
        VideoSync::LineNumber => VY::LineNumber,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Chan;
    use crate::settings::{COUNTS_PER_DIV, PROBES, VDIV};
    use crate::vds1022;

    #[test]
    fn the_driver_has_the_programs_lists() {
        assert_eq!(vds1022::COUNTS_PER_DIV, COUNTS_PER_DIV);
    }

    #[test]
    fn streaming_triggers_on_the_source_channels_edge_in_auto() {
        let mut s = Settings::default();
        (s.trigger.alternate, s.trigger.kind, s.trigger.mode) = (true, TrigKind::Pulse, TrigMode::Normal);
        let got = streaming(&s, true);
        assert_eq!(got.trigger.sweep, Sweep::Auto);
        assert!(got.peak_detect);
        assert!(matches!(
            got.trigger.on,
            TriggerOn::Channel { channel: 0, condition: Condition { kind: Kind::Edge, .. } }
        ));
        assert_eq!(acquisition(&s), Acquisition::Triggered);
        s.time_per_div = 1.0;
        assert_eq!(acquisition(&s), Acquisition::Roll);
    }

    /// Settings covering what `setup` distinguishes.
    fn variety() -> Vec<Settings> {
        let mut all = vec![Settings::default()];
        let mut push = |edit: &dyn Fn(&mut Settings)| {
            let mut s = Settings::default();
            edit(&mut s);
            s.sanitize();
            all.push(s);
        };
        push(&|s| s.ch[0].invert = true);
        push(&|s| (s.ch[1].invert, s.trigger.source, s.ch[1].probe) = (true, Chan::CH2, 10.0));
        push(&|s| (s.ch[0].current, s.ch[0].volts_per_amp, s.ch[0].volts_per_div) = (true, 0.01, 0.02));
        push(&|s| {
            (s.trigger.kind, s.trigger.slope, s.trigger.width_is) = (TrigKind::Pulse, Slope::Falling, WidthIs::Equal)
        });
        push(&|s| (s.trigger.kind, s.trigger.level2, s.ch[0].invert) = (TrigKind::Slope, -0.7, true));
        push(&|s| (s.trigger.kind, s.trigger.sync, s.trigger.line) = (TrigKind::Video, VideoSync::LineNumber, 20));
        push(&|s| (s.trigger.alternate, s.trigger.second.kind, s.ch[1].invert) = (true, TrigKind::Pulse, true));
        push(&|s| (s.trigger.alternate, s.time_per_div) = (true, 2.0)); // rolling: not alternating
        push(&|s| (s.trigger.external, s.trigger.slope, s.trigger.holdoff) = (true, Slope::Falling, 1e-3));
        push(&|s| (s.trigger.mode, s.average) = (TrigMode::Single, 8));
        push(&|s| (s.trigger.mode, s.acquire, s.time_per_div) = (TrigMode::Normal, Acquire::Peak, 20e-3));
        push(&|s| (s.acquire, s.time_per_div, s.hpos) = (Acquire::Peak, 20e-9, 0.9)); // full rate: no peaks
        push(&|s| (s.acquire, s.ch[1].on, s.ch[1].coupling) = (Acquire::HighRes, false, Coupling::GND));
        push(&|s| (s.ch[0].coupling, s.ch[0].offset_div, s.ch[0].volts_per_div) = (Coupling::AC, -2.36, 5.0));
        all
    }

    #[test]
    fn settings_come_back_exactly_as_they_went() {
        for s in variety() {
            let mut back = s;
            take(&mut back, &setup(&s));
            assert_eq!(back, s);
        }
    }

    #[test]
    fn the_input_sees_volts_without_probe_or_inversion() {
        let mut s = Settings::default();
        (s.ch[0].probe, s.ch[0].volts_per_div, s.ch[0].offset_div) = (10.0, 1.0, 1.0); // 1 V/div at the input
        (s.trigger.level, s.trigger.slope) = (5.0, Slope::Rising);
        let got = setup(&s);
        assert_eq!(got.channels[0].volts_per_div, 1.0);
        assert_eq!(got.channels[0].offset, -1.0, "0 V one division above the centre");
        let TriggerOn::Channel { condition, .. } = got.trigger.on else { panic!() };
        assert_eq!((condition.level, condition.slope), (0.5, S::Rising));

        s.ch[0].invert = true;
        let got = setup(&s);
        assert_eq!(got.channels[0].offset, 1.0, "mirrored");
        let TriggerOn::Channel { condition, .. } = got.trigger.on else { panic!() };
        assert_eq!((condition.level, condition.slope), (-0.5, S::Falling));

        s.ch[0].current = true; // 0.1 V per amp: 5 A is 0.5 V at the probe
        let TriggerOn::Channel { condition, .. } = setup(&s).trigger.on else { panic!() };
        assert!((condition.level + 0.05).abs() < 1e-12);
    }

    #[test]
    fn the_program_keeps_its_own_parts() {
        let mut s = Settings { average: 8, ..Settings::default() };
        s.trigger.mode = TrigMode::Single;
        assert_eq!(setup(&s).trigger.sweep, Sweep::Normal, "averaging a single shot");
        s.acquire = Acquire::HighRes;
        assert!(!setup(&s).peak_detect);
        (s.trigger.alternate, s.trigger.second.level) = (true, -0.3);
        let TriggerOn::Alternate(both) = setup(&s).trigger.on else { panic!() };
        assert_eq!((both[0].level, both[1].level), (1.6, -0.3));
    }

    /// The converter counts the VDS1022's driver will compute from a `Setup`
    /// (`Channel::steps`, `Channel::divisions`) are the ones `configure` computes from
    /// the settings today, for the trigger level and for the zero position. Only a
    /// level exactly between two counts can differ: today float noise decides which
    /// way it goes, from a `Setup` it goes away from zero.
    #[test]
    fn counts_from_the_setup_are_the_ones_of_today() {
        let (mut checked, mut ties, mut ties_differing) = (0, 0, 0);
        for vb in 0..VDIV.len() {
            for &probe in &PROBES {
                for invert in [false, true] {
                    for step in -100..=100 {
                        let offset_div = step as f64 * 0.04 + if step % 3 == 0 { 0.02 } else { 0.0 };
                        let mut s = Settings::default();
                        s.ch[0] = ChannelSettings {
                            volts_per_div: VDIV[vb],
                            probe,
                            invert,
                            offset_div,
                            ..ChannelSettings::default()
                        };
                        let tc = s.ch[0];
                        // Divisions: whole and half counts, and values between.
                        for level in [-1.48, -0.48, -0.04, 0.0, 0.04, 0.28, 2.0, 3.96, 0.0137, -1.234567, 2.6081] {
                            s.trigger.level = level * tc.vdiv();
                            let raw = tc.sign() * (s.trigger.level / tc.vdiv() + tc.offset_div) * COUNTS_PER_DIV;
                            let got = setup(&s);
                            let ch = got.channels[0];
                            let TriggerOn::Channel { condition, .. } = got.trigger.on else { panic!() };
                            let new = ch.steps(condition.level, COUNTS_PER_DIV);
                            if (raw.abs().fract() - 0.5).abs() < 1e-6 {
                                ties += 1;
                                ties_differing += (new != raw.round()) as usize;
                                assert_eq!(new, raw.signum() * raw.abs().ceil(), "{s:?}");
                            } else {
                                assert_eq!(new, raw.round(), "{s:?}");
                            }
                            for (comp, ampl) in [(2048.0, 100.0), (1830.0, 137.0), (2400.0, 211.0)] {
                                let today = (comp - tc.hardware_offset_div() * COUNTS_PER_DIV * ampl / 100.0).round();
                                let new = (comp - ch.divisions(0.0) * COUNTS_PER_DIV * ampl / 100.0).round();
                                assert_eq!(new, today, "{s:?}");
                            }
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert!(checked > 30_000 && ties > 5_000, "{checked} {ties}");
        // Today float noise takes a good share of the ties towards zero.
        assert!(ties_differing > 0 && ties_differing < ties, "{ties_differing} of {ties}");
    }

    #[test]
    fn what_a_scope_rounded_or_changed_comes_back() {
        let s = Settings::default();
        let mut got = setup(&s);
        got.channels[1].volts_per_div = 0.2; // from 1 V/div
        got.channels[1].offset = 0.4;
        got.sample_rate = 2e6; // from 2.5 MS/s
        got.trigger.sweep = Sweep::Normal;
        let TriggerOn::Channel { condition, .. } = &mut got.trigger.on else { panic!() };
        condition.level = 1.5;
        let mut back = s;
        take(&mut back, &got);
        assert_eq!(back.ch[1].volts_per_div, 0.2);
        assert!((back.ch[1].offset_div + 2.0).abs() < 1e-12);
        // The timebases of the settings have no 2 MS/s: the nearest stays.
        assert_eq!(back.sample_rate(), 2.5e6);
        assert_eq!(back.trigger.mode, TrigMode::Normal);
        assert_eq!(back.trigger.level, 1.5);
        assert_eq!((back.ch[0], back.hpos), (s.ch[0], s.hpos), "untouched");

        // Alternate from the scope, and back to one channel.
        let mut got = setup(&back);
        let one = condition_of(&got);
        got.trigger.on = TriggerOn::Alternate(vec![one, Condition { level: -0.5, ..one }]);
        take(&mut back, &got);
        assert!(back.alternating());
        assert_eq!(back.triggering_on(1).trigger.level, -0.5);
        let mut got = setup(&back);
        got.trigger.on = TriggerOn::Channel { channel: 1, condition: Condition { level: -0.25, ..one } };
        take(&mut back, &got);
        assert!(!back.trigger.alternate);
        assert_eq!((back.trigger.source, back.trigger.level), (Chan::CH2, -0.25));
    }

    fn condition_of(s: &Setup) -> Condition {
        match &s.trigger.on {
            TriggerOn::Channel { condition, .. } => *condition,
            other => panic!("{other:?}"),
        }
    }

    /// The mock scope rounds the default settings to its own lists, and the settings
    /// take what they can hold of it. The sample rate is not among them (the timebase
    /// list is the VDS1022's until phase 7): the scope rounds it the same way again.
    #[test]
    fn through_the_mock_scope() {
        use ownoscope_instruments::clock::Stepping;
        use ownoscope_instruments::driver::{Driver, Env, MemoryStore, Opening, Scan};
        use ownoscope_instruments::scope::mock::MockDriver;

        let driver = MockDriver::default();
        let env = Env { log: Box::new(|_| {}), store: Box::new(MemoryStore::default()), clock: Stepping::new(0.0) };
        let Ok(Opening::Ready(mut scope)) = driver.open(driver.scan(&Scan::default()).remove(0), env) else { panic!() };
        let mut s = Settings::default();
        let got = scope.apply(&setup(&s)).unwrap();
        assert_eq!(got.sample_rate, 2e6, "2.5 MS/s is not among its rates");
        // -3.5 divisions at 1 V/div, in steps of 40 mV.
        assert!((got.channels[1].offset - 3.52).abs() < 1e-12);
        take(&mut s, &got);
        assert!((s.ch[1].offset_div + 3.52).abs() < 1e-12);
        assert_eq!(s.sample_rate(), 2.5e6);
        assert_eq!(scope.apply(&setup(&s)).unwrap(), got);
    }
}

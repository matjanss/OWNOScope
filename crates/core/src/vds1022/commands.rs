//! Every command the driver sends, for a large set of settings, against a file that
//! holds what was sent when it was written (`tests/data/commands.txt`). The layered
//! rebuild (ARCHITECTURE.md) must leave these lists as they are.
//!
//! Each base setup is listed in full, each change of it as what it changes. After a
//! deliberate change, `OWNOSCOPE_BLESS=1 cargo test vds1022::commands` writes the file
//! anew: look at its diff before committing it.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::calibration;
use crate::settings::{
    Acquire, Coupling, MultiOut, Settings, TDIV, TrigKind, TrigMode, VDIV, VideoStandard, VideoSync, WidthIs,
    nearest_tdiv,
};
use crate::setup::{acquisition, configure, configure_stream, multi_port, setup, streaming};
use ownoscope_instruments::clock::Stepping;
use ownoscope_instruments::driver::{Env, MemoryStore, Opening};
use ownoscope_instruments::link::fake::{Answer, Fake, Sent};
use ownoscope_instruments::owon_vds::device;
use ownoscope_instruments::owon_vds::firmware::Bitstream;
use ownoscope_instruments::scope::{Acquisition, PortOut, Scope};

const FILE: &str = "tests/data/commands.txt";

/// Every command, to name what is sent.
const ALL: &[Cmd] = &[
    READ_FLASH,
    QUERY_FPGA,
    LOAD_FPGA,
    GET_MACHINE,
    GET_DATA,
    GET_TRIGGERED,
    SET_MULTI,
    SET_PEAKMODE,
    SET_ROLLMODE,
    SET_CHL_ON,
    SET_FORCETRG,
    SET_PHASEFINE,
    SET_TRIGGER,
    SET_TIMEBASE,
    SET_SUF_TRG,
    SET_PRE_TRG,
    SET_DEEPMEMORY,
    SET_RUNSTOP,
    GET_DATAFINISHED,
    SET_CHANNEL[0],
    SET_CHANNEL[1],
    SET_ZERO_OFF[0],
    SET_ZERO_OFF[1],
    SET_VOLT_GAIN[0],
    SET_VOLT_GAIN[1],
    SET_EDGE_LEVEL[0],
    SET_EDGE_LEVEL[1],
    SET_TRG_HOLDOFF[0],
    SET_TRG_HOLDOFF[1],
    SET_SLOPE_THRED[0],
    SET_SLOPE_THRED[1],
    // Before `SET_TRG_CDT_EQU_H_CH1`, which has the same address.
    SET_VIDEOLINE,
    SET_TRG_CDT_EQU_H[0],
    SET_TRG_CDT_EQU_H[1],
    SET_TRG_CDT_EQU_L[0],
    SET_TRG_CDT_EQU_L[1],
    SET_TRG_CDT_GL[0],
    SET_TRG_CDT_GL[1],
    SET_TRG_CDT_HL[0],
    SET_TRG_CDT_HL[1],
    SET_FREQREF[0],
    SET_FREQREF[1],
    SET_EMPTY,
];

/// A command as a line of text; anything else (firmware blocks) by its length and a
/// checksum.
fn describe(data: &[u8]) -> String {
    let named = (data.len() >= 5).then(|| {
        let addr = u32::from_le_bytes(data[..4].try_into().unwrap());
        let cmd = ALL.iter().find(|c| c.addr == addr && data.len() == 5 + c.size as usize)?;
        let mut value = [0u8; 4];
        value[..cmd.size as usize].copy_from_slice(&data[5..]);
        Some(format!("{} {:#x}", cmd.name, u32::from_le_bytes(value)))
    });
    named.flatten().unwrap_or_else(|| {
        let sum = data.iter().fold(0x811c9dc5u32, |h, &b| (h ^ b as u32).wrapping_mul(0x01000193));
        format!("{} bytes {sum:08x}", data.len())
    })
}

/// The flash of a made-up scope: every range with its own values.
fn flash(version: &str) -> Vec<u8> {
    let mut f = vec![0u8; FLASH_SIZE];
    f[..2].copy_from_slice(&0x55aau16.to_le_bytes());
    f[2] = 2;
    let mut at = 6;
    for table in 0..3 {
        for c in 0..2 {
            for vb in 0..10 {
                let v: u16 = match table {
                    0 => 1300 - 60 * vb as u16 + 7 * c as u16,
                    1 => 150 + vb as u16 + c as u16,
                    _ => 400 + 40 * vb as u16 + c as u16,
                };
                f[at..at + 2].copy_from_slice(&v.to_le_bytes());
                at += 2;
            }
        }
    }
    let dev = format!("{version}\0TEST0001\0");
    f[207..207 + dev.len()].copy_from_slice(dev.as_bytes());
    let phase = 207 + dev.len() + 100;
    f[phase..phase + 2].copy_from_slice(&0x0123u16.to_le_bytes());
    f
}

/// What the made-up scope's inputs do: zero lines a little away from the flash's,
/// and a steady voltage on each input.
struct Front {
    flash: Vec<u8>,
    fpga: bool,
    /// Firmware blocks still to come.
    blocks: usize,
    zero: [u32; 2],
    gain: [u32; 2],
    channel: [u32; 2],
    /// The range of each channel, as told by the zero value of the last full setup.
    vb: [usize; 2],
    /// A full setup has begun and its zero values are still to come.
    setting_up: [bool; 2],
    volts: [f64; 2],
}

impl Front {
    fn table(&self, table: usize, c: usize, vb: usize) -> f64 {
        let at = 6 + ((table * 2 + c) * 10 + vb) * 2;
        u16::from_le_bytes([self.flash[at], self.flash[at + 1]]) as f64
    }

    /// Where the zero line is, and what the input adds, in counts.
    fn mean(&self, c: usize) -> f64 {
        let vb = self.vb[c];
        let (comp, ampl, gain) = (self.table(2, c, vb) + 6.0, self.table(1, c, vb) + 4.0, self.table(0, c, vb));
        let zero = (comp - self.zero[c] as f64) * 100.0 / ampl;
        let signal = match (self.channel[c] >> 5) & 3 {
            1 => self.volts[c] / VDIV[vb] * COUNTS_PER_DIV * 1.03 * 2f64.powf((self.gain[c] as f64 - gain) / 128.0),
            _ => 0.0,
        };
        zero + signal
    }

    fn block(&self, c: usize) -> Vec<u8> {
        let mut b = vec![0u8; FRAME_BYTES];
        b[0] = c as u8;
        // 1 kHz on the counter.
        b[1..5].copy_from_slice(&100_000u32.to_le_bytes());
        b[5..9].copy_from_slice(&1u32.to_le_bytes());
        let mean = self.mean(c);
        // Spread over two counts, so that the mean comes out as it is.
        for (i, x) in b[FRAME_HEADER + TRIGGER_BUF..].iter_mut().enumerate() {
            let dither = (i % 100) as f64 / 100.0 - 0.5;
            let v = (mean + dither + if i % 2 == 0 { 1.5 } else { -1.5 }).round().clamp(-128.0, 127.0);
            *x = v as i8 as u8;
        }
        b
    }

    fn answer(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        let reply = |v: u32| {
            let mut r = vec![b'S'];
            r.extend_from_slice(&v.to_le_bytes());
            vec![r]
        };
        if self.blocks > 0 {
            self.blocks -= 1;
            self.fpga = self.blocks == 0;
            return reply(u32::from_le_bytes(data[..4].try_into().unwrap()));
        }
        let addr = u32::from_le_bytes(data[..4].try_into().unwrap());
        let mut value = [0u8; 4];
        value[..data.len() - 5].copy_from_slice(&data[5..]);
        let value = u32::from_le_bytes(value);
        let is = |c: Cmd| c.addr == addr;
        match () {
            _ if is(READ_FLASH) => vec![self.flash.clone()],
            _ if is(GET_MACHINE) => reply(1),
            _ if is(QUERY_FPGA) => reply(self.fpga as u32),
            _ if is(LOAD_FPGA) => {
                self.blocks = (value as usize).div_ceil(508);
                reply(512)
            }
            _ if is(GET_DATA) => (0..2).filter(|&c| (value >> (8 * c)) & 0xff == 5).map(|c| self.block(c)).collect(),
            _ if is(GET_DATAFINISHED) || is(GET_TRIGGERED) => reply(1),
            _ => {
                if is(SET_PHASEFINE) {
                    self.setting_up = [true; 2];
                }
                for c in 0..2 {
                    if is(SET_ZERO_OFF[c]) {
                        self.zero[c] = value;
                        if std::mem::take(&mut self.setting_up[c])
                            && let Some(vb) = (0..10).find(|&vb| self.table(2, c, vb) == value as f64)
                        {
                            self.vb[c] = vb;
                        }
                    }
                    if is(SET_VOLT_GAIN[c]) {
                        self.gain[c] = value;
                    }
                    if is(SET_CHANNEL[c]) {
                        self.channel[c] = value;
                    }
                }
                reply(0)
            }
        }
    }
}

/// A driver on the made-up scope, its flash read, and what it sends.
fn scope(version: &str, volts: [f64; 2]) -> (Vds1022, Sent, Arc<Stepping>) {
    let clock = Stepping::new(0.0);
    let mut front = Front {
        flash: flash(version),
        fpga: false,
        blocks: 0,
        zero: [0; 2],
        gain: [0; 2],
        channel: [0; 2],
        vb: [0; 2],
        setting_up: [false; 2],
        volts,
    };
    let answer: Answer = Box::new(move |d| front.answer(d));
    let link = Fake::new(clock.clone(), 64, answer);
    let wrote = link.wrote.clone();
    let mut d = Vds1022::open_link(Box::new(link), Box::new(|_| {})).unwrap();
    d.set_clock(clock.clone());
    d.read_flash().unwrap();
    (d, wrote, clock)
}

/// What was sent since the last call, a command a line, with the time where it moved.
fn taken(wrote: &Mutex<Vec<(Duration, Vec<u8>)>>) -> Vec<String> {
    let mut last = None;
    std::mem::take(&mut *wrote.lock().unwrap())
        .into_iter()
        .map(|(at, d)| {
            let time = match last.replace(at) {
                Some(l) if l == at => String::new(),
                _ => format!("@{:.0}ms ", at.as_secs_f64() * 1000.0),
            };
            format!("{time}{}", describe(&d))
        })
        .collect()
}

/// How `b` differs from `a`: the lines left out and put in, with their places in `b`.
fn diff(a: &[String], b: &[String]) -> Vec<String> {
    // Longest common subsequence, from the end.
    let mut len = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            len[i][j] = if a[i] == b[j] { len[i + 1][j + 1] + 1 } else { len[i + 1][j].max(len[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
        } else if j < b.len() && (i == a.len() || len[i][j + 1] >= len[i + 1][j]) {
            out.push(format!("  {j:>3} + {}", b[j]));
            j += 1;
        } else {
            out.push(format!("  {j:>3} - {}", a[i]));
            i += 1;
        }
    }
    out
}

type Change = (String, Box<dyn Fn(&mut Settings)>);

fn change(name: impl Into<String>, f: impl Fn(&mut Settings) + 'static) -> Change {
    (name.into(), Box::new(f))
}

/// Each setting varied on its own.
fn changes() -> Vec<Change> {
    use TrigKind::*;
    let mut v = Vec::new();
    for (i, t) in TDIV.iter().enumerate() {
        v.push(change(format!("tdiv {t:e}"), move |s| s.tdiv_idx = i));
    }
    for c in 0..2 {
        for vb in 0..VDIV.len() {
            v.push(change(format!("CH{} {} V/div", c + 1, VDIV[vb]), move |s| s.ch[c].vdiv_idx = vb));
        }
        for coupling in [Coupling::AC, Coupling::DC, Coupling::GND] {
            v.push(change(format!("CH{} {coupling:?}", c + 1), move |s| s.ch[c].coupling = coupling));
        }
        for at in [-4.0, 0.0, 2.3, 4.0] {
            v.push(change(format!("CH{} position {at}", c + 1), move |s| s.ch[c].offset_div = at));
        }
        v.push(change(format!("CH{} inverted", c + 1), move |s| s.ch[c].invert = true));
        v.push(change(format!("CH{} off", c + 1), move |s| s.ch[c].on = false));
        v.push(change(format!("CH{} probe x10", c + 1), move |s| s.ch[c].probe = 10.0));
        v.push(change(format!("CH{} current", c + 1), move |s| s.ch[c].current = true));
    }
    v.push(change("both off", |s| s.ch.iter_mut().for_each(|c| c.on = false)));
    for at in [0.0, 0.5, 1.0] {
        v.push(change(format!("trigger at {at} of the screen"), move |s| s.hpos = at));
    }
    for mode in [TrigMode::Auto, TrigMode::Normal, TrigMode::Single] {
        v.push(change(format!("{mode:?}"), move |s| s.trigger.mode = mode));
    }
    v.push(change("Single averaging 4", |s| (s.trigger.mode, s.average) = (TrigMode::Single, 4)));
    v.push(change("averaging 16", |s| s.average = 16));
    for kind in [Edge, Pulse, Slope, Video] {
        for slope in [crate::settings::Slope::Rising, crate::settings::Slope::Falling] {
            for source in 0..2 {
                let name = format!("{kind:?} {slope:?} CH{}", source + 1);
                v.push(change(name, move |s| {
                    (s.trigger.kind, s.trigger.slope) = (kind, slope);
                    s.set_trigger_source(source);
                }));
            }
        }
    }
    for kind in [Pulse, Slope] {
        for is in [WidthIs::Longer, WidthIs::Equal, WidthIs::Shorter] {
            for width in [20e-9, 3.3e-6, 1e-3, 2.5] {
                let name = format!("{kind:?} {is:?} {width:e} s");
                v.push(change(name, move |s| {
                    (s.trigger.kind, s.trigger.width_is, s.trigger.width) = (kind, is, width)
                }));
            }
        }
    }
    for level in [-30.0, -6.0, -0.4, 0.0, 0.3, 6.0, 30.0] {
        v.push(change(format!("level {level}"), move |s| s.trigger.level = level));
        v.push(change(format!("Slope, second level {level}"), move |s| {
            (s.trigger.kind, s.trigger.level2) = (Slope, level)
        }));
    }
    for holdoff in [100e-9, 1e-3, 0.5, 10.0, 30.0] {
        v.push(change(format!("holdoff {holdoff:e}"), move |s| s.trigger.holdoff = holdoff));
    }
    for mode in [TrigMode::Auto, TrigMode::Normal, TrigMode::Single] {
        for slope in [crate::settings::Slope::Rising, crate::settings::Slope::Falling] {
            v.push(change(format!("external {mode:?} {slope:?}"), move |s| {
                (s.trigger.external, s.trigger.mode, s.trigger.slope) = (true, mode, slope)
            }));
        }
    }
    v.push(change("external holdoff 1 ms on CH2's", |s| {
        (s.trigger.external, s.trigger.holdoff) = (true, 1e-3);
        s.set_trigger_source(1);
    }));
    for acquire in [Acquire::Sample, Acquire::Peak, Acquire::HighRes] {
        v.push(change(format!("{acquire:?}"), move |s| s.acquire = acquire));
    }
    for multi in [MultiOut::Trigger, MultiOut::PassFail, MultiOut::Level] {
        v.push(change(format!("multi {multi:?}"), move |s| s.multi = multi));
    }
    for standard in VideoStandard::ALL {
        for sync in [VideoSync::Line, VideoSync::Field, VideoSync::Odd, VideoSync::Even, VideoSync::LineNumber] {
            v.push(change(format!("Video {standard:?} {sync:?} line 17"), move |s| {
                (s.trigger.kind, s.trigger.standard, s.trigger.sync, s.trigger.line) = (Video, standard, sync, 17)
            }));
        }
    }
    // The combinations that act on each other.
    for kind in [Edge, Pulse, Slope, Video] {
        for second in [Edge, Pulse, Slope, Video] {
            for source in 0..2 {
                let name = format!("alternate {kind:?} and {second:?}, CH{} first", source + 1);
                v.push(change(name, move |s| {
                    s.trigger.alternate = true;
                    s.set_trigger_source(source);
                    (s.trigger.kind, s.trigger.second.kind) = (kind, second);
                    (s.trigger.second.slope, s.trigger.second.level) = (crate::settings::Slope::Falling, -0.7);
                    (s.trigger.second.width_is, s.trigger.second.width) = (WidthIs::Shorter, 5e-6);
                    s.trigger.second.holdoff = 2e-3;
                }));
            }
        }
    }
    v.push(change("alternate, external", |s| (s.trigger.alternate, s.trigger.external) = (true, true)));
    v.push(change("alternate, CH2 off", |s| (s.trigger.alternate, s.ch[1].on) = (true, false)));
    for kind in [Edge, Slope] {
        for slope in [crate::settings::Slope::Rising, crate::settings::Slope::Falling] {
            for level in [-1.2, 2.0] {
                let name = format!("CH1 inverted, {kind:?} {slope:?} level {level}");
                v.push(change(name, move |s| {
                    s.ch[0].invert = true;
                    (s.trigger.kind, s.trigger.slope, s.trigger.level) = (kind, slope, level);
                }));
            }
        }
    }
    for tdiv in [0.5, 2.0, 100.0] {
        v.push(change(format!("roll {tdiv} s/div, peak"), move |s| {
            (s.tdiv_idx, s.acquire) = (nearest_tdiv(tdiv), Acquire::Peak)
        }));
        v.push(change(format!("roll {tdiv} s/div, Normal Pulse"), move |s| {
            (s.tdiv_idx, s.trigger.mode, s.trigger.kind) = (nearest_tdiv(tdiv), TrigMode::Normal, Pulse)
        }));
    }
    v
}

/// The setups the changes are made to.
fn bases() -> Vec<(&'static str, Settings)> {
    let mut normal = Settings { tdiv_idx: nearest_tdiv(1e-3), ..Settings::default() };
    normal.trigger.mode = TrigMode::Normal;
    normal.ch[0].vdiv_idx = 7;
    normal.ch[1].vdiv_idx = 3;
    let fast = Settings { tdiv_idx: 0, ..Settings::default() };
    let roll = Settings { tdiv_idx: nearest_tdiv(1.0), ..Settings::default() };
    vec![("default", Settings::default()), ("Normal 1 ms/div", normal), ("5 ns/div", fast), ("roll 1 s/div", roll)]
}

fn write_case(out: &mut String, name: &str, base: &[String], list: &[String]) {
    let d = diff(base, list);
    if d.is_empty() {
        let _ = writeln!(out, "{name}: the same");
    } else {
        let _ = writeln!(out, "{name}:");
        d.iter().for_each(|l| {
            let _ = writeln!(out, "{l}");
        });
    }
}

/// All the lists, as the file has them.
fn lists() -> String {
    let mut out = String::new();
    let (mut d, wrote, clock) = scope("V5.0.1", [0.0; 2]);
    let _ = writeln!(out, "# Opening and reading the flash");
    taken(&wrote).iter().for_each(|l| {
        let _ = writeln!(out, "{l}");
    });

    let _ = writeln!(out, "\n# The FPGA image");
    assert!(!d.fpga_loaded().unwrap());
    let data = (0..2000u32).map(|i| (i * 7 % 251) as u8).collect();
    d.upload_fpga(&Bitstream { name: "test".into(), data }).unwrap();
    assert!(d.fpga_loaded().unwrap());
    taken(&wrote).iter().for_each(|l| {
        let _ = writeln!(out, "{l}");
    });

    for (name, base) in bases() {
        let _ = writeln!(out, "\n# {name}");
        configure(&mut d, &base).unwrap();
        let first = taken(&wrote);
        first.iter().for_each(|l| {
            let _ = writeln!(out, "{l}");
        });
        let mut d2 = scope("V2.6.0", [0.0; 2]);
        taken(&d2.1);
        for (what, f) in changes() {
            let mut s = base;
            f(&mut s);
            configure(&mut d, &s).unwrap();
            write_case(&mut out, what.as_str(), &first, &taken(&wrote));
            // The older FPGA sets the width of pulse and slope triggers its own way.
            if matches!(s.trigger.kind, TrigKind::Pulse | TrigKind::Slope) && !s.roll() {
                configure(&mut d2.0, &s).unwrap();
                write_case(&mut out, &format!("{what}, FPGA generation 2"), &first, &taken(&d2.1));
            }
        }
        for peak in [false, true] {
            configure_stream(&mut d, &base, peak).unwrap();
            write_case(&mut out, &format!("streaming, peak {peak}"), &first, &taken(&wrote));
        }
    }

    let _ = writeln!(out, "\n# The multi port's level");
    d.set_multi_output(PortUse::Level);
    for high in [true, true, false, true] {
        d.set_multi_level(high).unwrap();
    }
    d.set_multi_level(false).unwrap();
    taken(&wrote).iter().for_each(|l| {
        let _ = writeln!(out, "{l}");
    });

    let _ = writeln!(out, "\n# Captures in Normal mode, forced, and fetched");
    assert!(d.capture_ready().unwrap());
    d.force_trigger().unwrap();
    assert!(d.capture_finished().unwrap());
    assert_eq!(d.triggered_channels().unwrap(), 1);
    let blocks = d.get_data([true, false]).unwrap().unwrap();
    assert!(blocks[0].is_some() && blocks[1].is_none());
    assert!((blocks[0].as_ref().unwrap().freq.unwrap() - 1000.0).abs() < 1e-6);
    d.get_data([false, true]).unwrap().unwrap();
    d.get_data([true, true]).unwrap().unwrap();
    taken(&wrote).iter().for_each(|l| {
        let _ = writeln!(out, "{l}");
    });

    let _ = writeln!(out, "\n# Self-calibration");
    let factory = d.factory_zeros();
    let start = clock.passed();
    let found = calibration::calibrate(&factory, &mut d, |_| true).unwrap();
    assert!(found.after < 1.0, "{}", found.after);
    let _ = writeln!(out, "({:.1} s)", (clock.passed() - start).as_secs_f64());
    taken(&wrote).iter().for_each(|l| {
        let _ = writeln!(out, "{l}");
    });
    let _ = writeln!(out, "found {:?} {:?}", found.zeros.comp, found.zeros.ampl);

    let _ = writeln!(out, "\n# Gain from 3.3 V on CH2");
    let (mut d, wrote, _) = scope("V5.0.1", [0.0, 3.3]);
    taken(&wrote);
    let found = calibration::calibrate_gain(1, 3.3, &mut d, |_| true).unwrap();
    taken(&wrote).iter().for_each(|l| {
        let _ = writeln!(out, "{l}");
    });
    for f in found {
        let _ = writeln!(out, "found {f:?}");
    }

    let _ = writeln!(out, "\n# Closing");
    drop(d);
    taken(&wrote).iter().for_each(|l| {
        let _ = writeln!(out, "{l}");
    });
    out
}

#[test]
fn commands_stay_as_they_were() {
    let now = lists();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(FILE);
    if std::env::var_os("OWNOSCOPE_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    if now != before {
        let new = path.with_extension("txt.new");
        std::fs::write(&new, &now).unwrap();
        let (a, b): (Vec<_>, Vec<_>) = (before.lines().collect(), now.lines().collect());
        let at = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        panic!(
            "the commands differ from {FILE} at line {}: {:?} now {:?}. All of them are in {}",
            at + 1,
            a.get(at),
            b.get(at),
            new.display()
        );
    }
}

#[test]
fn diffs_name_what_changed() {
    let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(diff(&l(&["a", "b"]), &l(&["a", "b"])).is_empty());
    assert_eq!(diff(&l(&["a", "b", "c"]), &l(&["a", "x", "c", "d"])), ["    1 + x", "    2 - b", "    3 + d"]);
}

/// The made-up scope with its FPGA loaded, opened through the `Scope` interface, with
/// its device store and what it sends.
fn interface(volts: [f64; 2]) -> (Box<dyn Scope>, Sent, MemoryStore) {
    let clock = Stepping::new(0.0);
    let mut front = Front {
        flash: flash("V5.0.1"),
        fpga: true,
        blocks: 0,
        zero: [0; 2],
        gain: [0; 2],
        channel: [0; 2],
        vb: [0; 2],
        setting_up: [false; 2],
        volts,
    };
    let answer: Answer = Box::new(move |d| front.answer(d));
    let link = Fake::new(clock.clone(), 64, answer);
    let wrote = link.wrote.clone();
    let store = MemoryStore::default();
    let env = Env { log: Box::new(|_| {}), store: Box::new(store.clone()), clock };
    let Opening::Ready(scope) = device::open_link(Box::new(link), env).unwrap() else { panic!("not ready") };
    wrote.lock().unwrap().clear();
    (scope, wrote, store)
}

/// What was sent, without the times.
fn sent(wrote: &Sent) -> Vec<String> {
    std::mem::take(&mut *wrote.lock().unwrap()).iter().map(|(_, d)| describe(d)).collect()
}

/// Set the scope up through the interface as `configure` does.
fn through_interface(
    scope: &mut Box<dyn Scope>,
    setup: &ownoscope_instruments::scope::Setup,
    how: Acquisition,
    s: &Settings,
) {
    let out = match multi_port(s) {
        PortUse::TriggerOut => PortOut::Trigger,
        PortUse::Level => PortOut::Level(false),
    };
    scope.multi_port().unwrap().output(out).unwrap();
    scope.apply(setup).unwrap();
    scope.start(how).unwrap();
}

#[test]
fn the_scope_interface_sends_what_configure_sends() {
    let (mut d, wrote, _) = scope("V5.0.1", [0.0; 2]);
    let (mut scope, through, _) = interface([0.0; 2]);
    sent(&wrote);
    for (name, base) in bases() {
        for (what, f) in changes() {
            let mut s = base;
            f(&mut s);
            configure(&mut d, &s).unwrap();
            through_interface(&mut scope, &setup(&s), acquisition(&s), &s);
            assert_eq!(sent(&through), sent(&wrote), "{name}: {what}");
        }
        for peak in [false, true] {
            configure_stream(&mut d, &base, peak).unwrap();
            if base.sample_rate() > crate::stream::MOST_RATE {
                // The program does not stream that fast, and the driver refuses to.
                sent(&wrote);
                scope.apply(&streaming(&base, peak)).unwrap();
                assert!(matches!(
                    scope.start(Acquisition::Stream),
                    Err(ownoscope_instruments::scope::Error::Unsupported(_))
                ));
                continue;
            }
            through_interface(&mut scope, &streaming(&base, peak), Acquisition::Stream, &base);
            assert_eq!(sent(&through), sent(&wrote), "{name}: streaming, peak {peak}");
        }
    }
}

#[test]
fn calibration_through_the_interface_is_kept_in_the_device_store() {
    let (mut d, wrote, _) = scope("V5.0.1", [0.0; 2]);
    let (mut iface, through, store) = interface([0.0; 2]);
    sent(&wrote);
    let found = calibration::calibrate(&d.factory_zeros(), &mut d, |_| true).unwrap();
    let cal = iface.calibration().unwrap();
    assert!(!cal.own_values());
    let done = cal.zero(&mut |_| true).unwrap();
    assert_eq!(sent(&through), sent(&wrote));
    assert_eq!((done.before, done.after, done.unit), (found.before, found.after, "counts"));
    let kept = store.files.lock().unwrap().get("calibration-TEST0001.json").cloned().unwrap();
    assert_eq!(serde_json::from_slice::<calibration::Zeros>(&kept).unwrap(), found.zeros);
    assert!(cal.own_values());

    // The gain, from 3.3 V on CH2.
    let (mut d, wrote, _) = scope("V5.0.1", [0.0, 3.3]);
    let (mut iface, through, store) = interface([0.0, 3.3]);
    sent(&wrote);
    let found = calibration::calibrate_gain(1, 3.3, &mut d, |_| true).unwrap();
    let cal = iface.calibration().unwrap();
    assert!(cal.gain_fits(3.3) && !cal.gain_fits(100.0));
    let done = cal.gain(1, 3.3, &mut |_| true).unwrap();
    assert_eq!(sent(&through), sent(&wrote));
    assert_eq!(done.details.len(), found.len());
    let kept = store.files.lock().unwrap().get("gain-calibration-TEST0001.json").cloned().unwrap();
    let gains: calibration::Gains = serde_json::from_slice(&kept).unwrap();
    assert!(found.iter().all(|f| gains[1][f.vb] == Some(f.gain)));
    cal.forget().unwrap();
    assert!(!cal.own_values() && store.files.lock().unwrap().is_empty());
}

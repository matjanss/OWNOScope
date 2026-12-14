//! USB driver for the OWON VDS1022 / VDS1022i.
//!
//! Protocol facts follow FlorentBR's open documentation of the scope
//! (github.com/florentbr/OWON-VDS1022, `api/python/vds1022/vds1022.py`):
//!
//! * every command is `addr (u32 LE) | size (u8) | value (size bytes LE)` on the
//!   bulk OUT endpoint, answered by 5 bytes `status (u8) | value (u32 LE)`;
//! * `READ_FLASH` answers 2002 bytes: header 0x55AA/0xAA55, version 2, then the
//!   calibration tables gain/amplitude/compensation `[2][10] u16`, and from offset
//!   206 the OEM byte, the device version and serial strings, 100 locale bytes and
//!   the phase-fine word;
//! * the FPGA bitstream is chosen by the board version string and uploaded in
//!   blocks prefixed with their index;
//! * `GET_DATA` answers one 5211-byte block per enabled channel:
//!   `ch u8 | time_sum u32 | period_num u32 | cursor u16 | 100 trigger bytes |
//!   5100 samples (50 pre + 5000 + 50 post)`, or 5 bytes when nothing is ready;
//! * with peak detect each pair of samples is the highest and the lowest reading of
//!   the time they span, at 50 MS/s and slower, in roll mode too; which of the two
//!   comes first differs from capture to capture;
//! * in roll mode `GET_DATA` always answers, with the newest 5100 samples, the
//!   latest at the end (measured on a VDS1022, board V5.0.1; they move on by single
//!   samples, while the cursor in the header counts in eights, so it is not used).
//!
//! USB goes through `usb` in `ownoscope-instruments`. Linux needs a udev rule,
//! Windows needs the WinUSB driver (see docs/installation.md).

pub mod calibration;
pub mod device;
pub mod firmware;
pub mod stream;

use crate::clock::{self, Clock};
use crate::link::Link;
use crate::{hex, usb};
use calibration::{Applied, Gains, Inputs, Reading, Zeros};
use firmware::Bitstream;
use std::sync::Arc;
use std::time::Duration;

use crate::scope::Acquisition;
use crate::scope::Setup;
use crate::scope::setup::{
    Channel, Condition, Coupling, Kind, Slope, Sweep, Trigger, TriggerKind, TriggerOn, VideoStandard, VideoSync,
    WidthIs,
};

pub const VID: u16 = 0x5345;
pub const PID: u16 = 0x1234;

pub const FRAME_BYTES: usize = 5211;
pub const FRAME_HEADER: usize = 11;
pub const TRIGGER_BUF: usize = 100;
/// Volts per division of the ranges, from the smallest; the flash's tables have one
/// value for each.
pub const VOLTS_PER_DIV: [f64; 10] = [5e-3, 10e-3, 20e-3, 50e-3, 100e-3, 200e-3, 500e-3, 1.0, 2.0, 5.0];
/// Converter steps in a division.
pub const COUNTS_PER_DIV: f64 = 25.0;
/// Seconds per division offered. Faster than 5 µs/div the trace is drawn between the
/// samples; from 500 ms/div on the scope runs in roll mode.
pub const TIME_PER_DIV: [f64; 32] = [
    5e-9, 10e-9, 20e-9, 50e-9, 100e-9, 200e-9, 500e-9, 1e-6, 2e-6, 5e-6, 10e-6, 20e-6, 50e-6, 100e-6, 200e-6, 500e-6,
    1e-3, 2e-3, 5e-3, 10e-3, 20e-3, 50e-3, 100e-3, 200e-3, 500e-3, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0,
];
/// The shortest holdoff, which a channel not triggered on is given.
const HOLDOFF_MIN: f64 = 100e-9;
/// Sample rates below this are captured in roll mode.
pub const ROLL_BELOW: f64 = 2500.0;
/// ADC samples per block: 50 pre + 5000 + 50 post.
pub const ADC_SIZE: usize = 5100;
pub const SAMPLES: usize = 5000;
/// Samples at the start of a block that are no good in roll mode.
pub const ROLL_JUNK: usize = 3;
/// Samples of a block that can be used in roll mode.
pub const ROLL_SAMPLES: usize = ADC_SIZE - ROLL_JUNK;
/// Samples by which a new trace begins late: after the settings are sent, this many
/// of the ones counted since are still older. Four were seen, doubled for safety.
pub const ROLL_LAG: u64 = 8;
/// Samples before the 5000-sample window inside the ADC buffer.
pub const ADC_LEAD: usize = 50;

/// Where the trigger is in a record of `ADC_SIZE` samples, for a `Setup::trigger_at`
/// of the 5000 samples after the first `ADC_LEAD`, the ones the screen shows.
pub fn trigger_place(trigger_at: f64) -> f64 {
    ADC_LEAD as f64 + trigger_at * SAMPLES as f64
}

/// Of the newest samples roll mode hands out, how many belong to a trace begun `taken`
/// samples ago (counted by the clock since the settings were sent): neither the junk at
/// the start of a block nor the ones still older than the settings.
pub fn roll_fresh(taken: u64) -> usize {
    taken.saturating_sub(ROLL_LAG).min(ROLL_SAMPLES as u64) as usize
}

/// Horizontal trigger position correction.
const HTP_ERR: i64 = 11;
/// Furthest a trigger level can be from the centre of the screen: five divisions,
/// in converter counts.
const LEVEL_LIMIT: i32 = 125;
/// Counts between the two levels the trigger switches at.
const LEVEL_BAND: i32 = 10;
/// Furthest the arming level may be. A signal that runs off the converter's range
/// stays at its end and must still get beyond this: with -128 the scope never armed.
const ARM_LIMIT: i32 = 126;
/// V/div index from which the input attenuation relay is used (500 mV/div).
const ATTENUATION_THRESHOLD: usize = 6;
/// Bytes `READ_FLASH` answers.
pub const FLASH_SIZE: usize = 2002;

#[derive(Clone, Copy, Debug)]
pub struct Cmd {
    pub name: &'static str,
    pub addr: u32,
    pub size: u8,
}

const fn c(name: &'static str, addr: u32, size: u8) -> Cmd {
    Cmd { name, addr, size }
}

pub const READ_FLASH: Cmd = c("READ_FLASH", 0x01b0, 1);
pub const QUERY_FPGA: Cmd = c("QUERY_FPGA", 0x0223, 1);
pub const LOAD_FPGA: Cmd = c("LOAD_FPGA", 0x4000, 4);
pub const GET_MACHINE: Cmd = c("GET_MACHINE", 0x4001, 1);
pub const GET_DATA: Cmd = c("GET_DATA", 0x1000, 2);
pub const GET_TRIGGERED: Cmd = c("GET_TRIGGERED", 0x01, 1);
pub const SET_MULTI: Cmd = c("SET_MULTI", 0x06, 2);
pub const SET_PEAKMODE: Cmd = c("SET_PEAKMODE", 0x09, 1);
pub const SET_ROLLMODE: Cmd = c("SET_ROLLMODE", 0x0a, 1);
pub const SET_CHL_ON: Cmd = c("SET_CHL_ON", 0x0b, 1);
pub const SET_FORCETRG: Cmd = c("SET_FORCETRG", 0x0c, 1);
pub const SET_PHASEFINE: Cmd = c("SET_PHASEFINE", 0x18, 2);
pub const SET_TRIGGER: Cmd = c("SET_TRIGGER", 0x24, 2);
pub const SET_TIMEBASE: Cmd = c("SET_TIMEBASE", 0x52, 4);
pub const SET_SUF_TRG: Cmd = c("SET_SUF_TRG", 0x56, 4);
pub const SET_PRE_TRG: Cmd = c("SET_PRE_TRG", 0x5a, 2);
pub const SET_DEEPMEMORY: Cmd = c("SET_DEEPMEMORY", 0x5c, 2);
pub const SET_RUNSTOP: Cmd = c("SET_RUNSTOP", 0x61, 1);
pub const GET_DATAFINISHED: Cmd = c("GET_DATAFINISHED", 0x7a, 1);
pub const SET_CHANNEL: [Cmd; 2] = [c("SET_CHANNEL_CH1", 0x0111, 1), c("SET_CHANNEL_CH2", 0x0110, 1)];
pub const SET_ZERO_OFF: [Cmd; 2] = [c("SET_ZERO_OFF_CH1", 0x010a, 2), c("SET_ZERO_OFF_CH2", 0x0108, 2)];
pub const SET_VOLT_GAIN: [Cmd; 2] = [c("SET_VOLT_GAIN_CH1", 0x0116, 2), c("SET_VOLT_GAIN_CH2", 0x0114, 2)];
pub const SET_EDGE_LEVEL: [Cmd; 2] = [c("SET_EDGE_LEVEL_CH1", 0x2e, 2), c("SET_EDGE_LEVEL_CH2", 0x30, 2)];
pub const SET_TRG_HOLDOFF: [Cmd; 2] = [c("SET_TRG_HOLDOFF_CH1", 0x26, 2), c("SET_TRG_HOLDOFF_CH2", 0x2a, 2)];
pub const SET_SLOPE_THRED: [Cmd; 2] = [c("SET_SLOPE_THRED_CH1", 0x10, 2), c("SET_SLOPE_THRED_CH2", 0x12, 2)];
/// Width of the pulse and slope triggers, up to FPGA generation 2 …
pub const SET_TRG_CDT_EQU_H: [Cmd; 2] = [c("SET_TRG_CDT_EQU_H_CH1", 0x32, 2), c("SET_TRG_CDT_EQU_H_CH2", 0x3a, 2)];
pub const SET_TRG_CDT_EQU_L: [Cmd; 2] = [c("SET_TRG_CDT_EQU_L_CH1", 0x36, 2), c("SET_TRG_CDT_EQU_L_CH2", 0x3e, 2)];
pub const SET_TRG_CDT_GL: [Cmd; 2] = [c("SET_TRG_CDT_GL_CH1", 0x42, 2), c("SET_TRG_CDT_GL_CH2", 0x46, 2)];
/// … and from generation 3, which takes it as one 32-bit number in two halves.
pub const SET_TRG_CDT_HL: [Cmd; 2] = [c("SET_TRG_CDT_HL_CH1", 0x44, 2), c("SET_TRG_CDT_HL_CH2", 0x48, 2)];
pub const SET_FREQREF: [Cmd; 2] = [c("SET_FREQREF_CH1", 0x4a, 1), c("SET_FREQREF_CH2", 0x4b, 1)];
/// Closes the trigger setup of one channel when alternating (as OWON's program does).
pub const SET_EMPTY: Cmd = c("SET_EMPTY", 0x010c, 1);
/// The line of a video trigger, times 64. The address is also that of CH1's
/// `SET_TRG_CDT_EQU_H`.
pub const SET_VIDEOLINE: Cmd = c("SET_VIDEOLINE", 0x32, 2);
/// `SET_MULTI`: b0-1 the port's use, b8 the level of the pass/fail output.
const MULTI_TRIGGER_OUT: u32 = 0;
const MULTI_PASS_FAIL: u32 = 1;
const MULTI_TRIGGER_IN: u32 = 2;

const CMD_TIMEOUT: Duration = Duration::from_millis(500);
const DATA_TIMEOUT: Duration = Duration::from_millis(1000);
const DRAIN_TIMEOUT: Duration = Duration::from_millis(20);

#[derive(Clone, Debug)]
pub struct Calibration {
    pub gain: [[u16; 10]; 2],
    pub ampl: [[u16; 10]; 2],
    pub comp: [[u16; 10]; 2],
}

#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    pub version: String,
    pub serial: String,
    pub fpga_gen: u32,
    pub phasefine: u16,
}

/// One data block for one channel.
pub struct Block {
    pub samples: Vec<i8>,
    /// Hardware frequency counter result, if any.
    pub freq: Option<f64>,
    /// How far the scope has written its memory, in eights of samples; counts only
    /// while streaming.
    pub cursor: u16,
}

/// What the multi port puts out when it is not the trigger input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortUse {
    /// A pulse at every trigger.
    TriggerOut,
    /// A level the program sets (`Vds1022::set_multi_level`).
    Level,
}

pub struct Vds1022 {
    link: Box<dyn Link>,
    /// The calibration in use: the flash's, or its zero values replaced by the user's.
    pub cal: Calibration,
    /// The zero values and amplification values as the flash has them.
    factory: Zeros,
    factory_gain: [[u16; VOLTS_PER_DIV.len()]; 2],
    /// The gain values last sent.
    gain: [u32; 2],
    /// What the multi port does when it is not the trigger input.
    multi: PortUse,
    /// The level of the multi port when it is the program's to set.
    multi_high: bool,
    /// Whether the last setup triggers on the multi port.
    external: bool,
    pub dev: DeviceInfo,
    log: Box<dyn FnMut(String) + Send>,
    /// Log every command (setup) or stay quiet (streaming).
    pub verbose: bool,
    /// What the pauses go by.
    clock: Arc<dyn Clock>,
}

pub fn find() -> Option<usb::Found> {
    usb::find(VID, PID)
}

/// FPGA generation from the board version string (e.g. "V2.7.0" -> 3, "V5.1" -> 5).
pub fn fpga_gen(version: &str) -> Option<u32> {
    let v = version.trim().to_ascii_uppercase();
    if v.starts_with("V2.7.0") {
        Some(3)
    } else if v.starts_with("V2.4.623") || v.starts_with("V2.6.0") {
        Some(2)
    } else if v.starts_with("V2.") || v.starts_with("V1.") {
        Some(1)
    } else if let Some(rest) = v.strip_prefix('V') {
        rest.split('.').next()?.parse().ok()
    } else {
        None
    }
}

/// A command reply is a status byte followed by a 32-bit value.
fn parse_reply(r: &[u8]) -> Option<(u8, u32)> {
    let [status, a, b, c, d, ..] = *r else { return None };
    Some((status, u32::from_le_bytes([a, b, c, d])))
}

/// The text that starts at `pos`, ended by a 0 byte; `pos` moves past it.
pub fn read_cstr(buf: &[u8], pos: &mut usize) -> String {
    let start = (*pos).min(buf.len());
    let end = buf[start..].iter().position(|&b| b == 0).map(|e| start + e).unwrap_or(buf.len());
    *pos = end + 1;
    String::from_utf8_lossy(&buf[start..end]).into_owned()
}

pub fn parse_flash(flash: &[u8]) -> Result<(Calibration, DeviceInfo), String> {
    if flash.len() < 320 {
        return Err(format!("flash answer too short ({} bytes)", flash.len()));
    }
    let header = u16::from_le_bytes([flash[0], flash[1]]);
    if header != 0x55aa && header != 0xaa55 {
        return Err(format!("unexpected flash header {header:#06x}"));
    }
    let version = u32::from_le_bytes([flash[2], flash[3], flash[4], flash[5]]);
    if version != 2 {
        return Err(format!("unexpected flash version {version}"));
    }
    let rd = |off: usize| u16::from_le_bytes([flash[off], flash[off + 1]]);
    let mut cal = Calibration { gain: [[0; 10]; 2], ampl: [[0; 10]; 2], comp: [[0; 10]; 2] };
    let mut off = 6;
    for table in 0..3 {
        for ch in 0..2 {
            for i in 0..10 {
                let v = rd(off);
                off += 2;
                match table {
                    0 => cal.gain[ch][i] = v,
                    1 => cal.ampl[ch][i] = v,
                    _ => cal.comp[ch][i] = v,
                }
            }
        }
    }
    // Device block: OEM byte, version, serial, 100 locale bytes, phase fine.
    // FlorentBR reads it at 206; another write-up places it at 1006. Try both.
    let mut found = None;
    for base in [206usize, 1006] {
        if base + 2 >= flash.len() {
            continue;
        }
        let mut pos = base + 1;
        let version = read_cstr(flash, &mut pos);
        if !version.to_ascii_uppercase().starts_with('V') {
            continue;
        }
        let serial = read_cstr(flash, &mut pos);
        pos += 100;
        let phasefine = if pos + 2 <= flash.len() { rd(pos) } else { 0 };
        found = Some((version, serial, phasefine));
        break;
    }
    let (version, serial, phasefine) = found.ok_or("board version not found in flash")?;
    let fpga_gen = fpga_gen(&version).ok_or_else(|| format!("unknown board version {version:?}"))?;
    Ok((cal, DeviceInfo { version, serial, fpga_gen, phasefine }))
}

impl Vds1022 {
    pub fn open(found: usb::Found, log: Box<dyn FnMut(String) + Send>) -> Result<Self, String> {
        Self::open_link(Box::new(usb::Link::open(found)?), log)
    }

    /// Start talking to a scope over this link: drain what an earlier program left,
    /// and check that it answers like a VDS1022.
    pub fn open_link(link: Box<dyn Link>, log: Box<dyn FnMut(String) + Send>) -> Result<Self, String> {
        let described = link.describe();
        let mut me = Vds1022 {
            link,
            cal: Calibration { gain: [[0; 10]; 2], ampl: [[0; 10]; 2], comp: [[0; 10]; 2] },
            factory: Zeros { comp: [[0; 10]; 2], ampl: [[0; 10]; 2] },
            factory_gain: [[0; 10]; 2],
            gain: [0; 2],
            multi: PortUse::TriggerOut,
            multi_high: false,
            external: false,
            dev: DeviceInfo::default(),
            log,
            verbose: true,
            clock: clock::system(),
        };
        (me.log)(format!("opened USB device, {described}"));
        // A program that was stopped may have left samples waiting to be fetched.
        me.drain();
        let machine = me.cmd(GET_MACHINE, b'V' as u32)?.1;
        if machine != 1 {
            return Err(format!("this USB device does not answer like a VDS1022 (machine type {machine})"));
        }
        Ok(me)
    }

    /// Pause by this clock from now on.
    pub fn set_clock(&mut self, clock: Arc<dyn Clock>) {
        self.clock = clock;
    }

    fn log(&mut self, s: String) {
        (self.log)(s)
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        self.link.write(data, CMD_TIMEOUT)
    }

    fn read(&mut self, max: usize, timeout: Duration) -> Result<Vec<u8>, String> {
        let packet = self.link.in_packet();
        self.link.read(max.div_ceil(packet) * packet, timeout)
    }

    /// The bytes of a command.
    pub fn packet(cmd: Cmd, value: u32) -> Vec<u8> {
        let mut pkt = Vec::with_capacity(5 + cmd.size as usize);
        pkt.extend_from_slice(&cmd.addr.to_le_bytes());
        pkt.push(cmd.size);
        pkt.extend_from_slice(&value.to_le_bytes()[..cmd.size as usize]);
        pkt
    }

    /// Send a command and return the (status, value) reply. Retries twice on USB errors
    /// and short replies; a refused setting is an error.
    pub fn cmd(&mut self, cmd: Cmd, value: u32) -> Result<(u8, u32), String> {
        let pkt = Self::packet(cmd, value);
        let mut tries = 0;
        let (r, status, value_back) = loop {
            let reply = self.write(&pkt).and_then(|_| self.read(64, CMD_TIMEOUT)).and_then(|r| {
                let (status, v) = parse_reply(&r).ok_or_else(|| format!("short reply [{}]", hex(&r)))?;
                Ok((r, status, v))
            });
            match reply {
                Ok(x) => break x,
                Err(e) => {
                    tries += 1;
                    if tries > 2 {
                        return Err(format!("{}: {e}", cmd.name));
                    }
                    self.clock.sleep(Duration::from_millis(10 * tries));
                    self.drain();
                }
            }
        };
        if self.verbose {
            self.log(format!("> {:<20} {:<8} < {}", cmd.name, format!("{value:#x}"), hex(&r)));
        }
        if cmd.name.starts_with("SET_") && status == b'E' {
            return Err(format!("{}: the scope refused the value {value:#x}", cmd.name));
        }
        Ok((status, value_back))
    }

    /// Throw away replies that arrive late, so they are not taken for the next one.
    fn drain(&mut self) {
        for _ in 0..8 {
            match self.read(FRAME_BYTES, DRAIN_TIMEOUT) {
                Ok(r) => self.log(format!("discarded a late reply of {} bytes", r.len())),
                Err(_) => break,
            }
        }
    }

    /// Read flash: calibration and board version.
    pub fn read_flash(&mut self) -> Result<(), String> {
        let mut tries = 0;
        let (cal, dev) = loop {
            let parsed = self.write(&Self::packet(READ_FLASH, 1)).and_then(|_| {
                let flash = self.read(FLASH_SIZE, DATA_TIMEOUT)?;
                parse_flash(&flash)
            });
            match parsed {
                Ok(x) => break x,
                Err(e) if tries < 2 => {
                    self.log(format!("flash: {e}; reading it again"));
                    tries += 1;
                    self.drain();
                }
                Err(e) => return Err(e),
            }
        };
        self.log(format!(
            "board {} serial {} → FPGA generation {} (phase fine {})",
            dev.version, dev.serial, dev.fpga_gen, dev.phasefine
        ));
        self.log(format!("calibration gain CH1 {:?} CH2 {:?}", cal.gain[0], cal.gain[1]));
        self.log(format!("calibration ampl CH1 {:?} CH2 {:?}", cal.ampl[0], cal.ampl[1]));
        self.log(format!("calibration comp CH1 {:?} CH2 {:?}", cal.comp[0], cal.comp[1]));
        self.factory = Zeros { comp: cal.comp, ampl: cal.ampl };
        self.factory_gain = cal.gain;
        self.cal = cal;
        self.dev = dev;
        Ok(())
    }

    pub fn factory_zeros(&self) -> Zeros {
        self.factory
    }

    /// Use these zero values from the next `configure` on.
    pub fn set_zeros(&mut self, zeros: &Zeros) {
        (self.cal.comp, self.cal.ampl) = (zeros.comp, zeros.ampl);
    }

    /// Use these amplification values from the next `configure` on, and the flash's
    /// where there is none.
    pub fn set_gains(&mut self, gains: &Gains) {
        let factory = self.factory_gain;
        self.cal.gain = std::array::from_fn(|c| std::array::from_fn(|vb| gains[c][vb].unwrap_or(factory[c][vb])));
    }

    /// The FPGA loses its image at every power-off.
    pub fn fpga_loaded(&mut self) -> Result<bool, String> {
        Ok(self.cmd(QUERY_FPGA, 0)?.1 == 1)
    }

    /// What the pauses go by.
    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    pub fn upload_fpga(&mut self, bitstream: &Bitstream) -> Result<(), String> {
        let (name, fw) = (&bitstream.name, &bitstream.data);
        self.log(format!("uploading FPGA firmware {name} ({} bytes)", fw.len()));
        let frame = self.cmd(LOAD_FPGA, fw.len() as u32)?.1 as usize;
        if frame <= 4 || frame > 1 << 20 {
            return Err(format!("scope refused the firmware upload (block size {frame})"));
        }
        let payload = frame - 4;
        for (i, part) in fw.chunks(payload).enumerate() {
            let mut pkt = Vec::with_capacity(frame);
            pkt.extend_from_slice(&(i as u32).to_le_bytes());
            pkt.extend_from_slice(part);
            self.write(&pkt)?;
            let r = self.read(64, CMD_TIMEOUT)?;
            let idx = r.get(1..5).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            if r.first() != Some(&b'S') || idx != Some(i as u32) {
                return Err(format!("firmware block {i} rejected: {}", hex(&r)));
            }
        }
        self.log("FPGA firmware uploaded".into());
        Ok(())
    }

    /// Push all settings to the scope, for capturing as `how` says. Streaming takes
    /// the trigger as it is, but the scope hands out samples whether it fires or not.
    pub fn configure(&mut self, s: &Setup, how: Acquisition) -> Result<(), String> {
        // Streaming below the roll rate sets the scope up for rolling first (the
        // record size sent first differs: the command lists stay as they were).
        let roll = match how {
            Acquisition::Triggered => false,
            Acquisition::Roll => true,
            Acquisition::Stream => s.sample_rate < ROLL_BELOW,
        };
        self.send_setup(s, roll)?;
        if how == Acquisition::Stream {
            self.cmd(SET_ROLLMODE, 1)?;
            self.cmd(SET_DEEPMEMORY, stream::MEMORY as u32)?;
            self.cmd(SET_PRE_TRG, stream::MEMORY as u32)?;
            self.cmd(SET_SUF_TRG, 0)?;
            self.cmd(SET_RUNSTOP, 0)?;
        }
        Ok(())
    }

    fn send_setup(&mut self, s: &Setup, roll: bool) -> Result<(), String> {
        let rate = s.sample_rate;
        let prescaler = (100e6 / rate).round().max(1.0) as u32;
        let external = matches!(s.trigger.on, TriggerOn::External { .. });
        self.external = external;

        self.cmd(SET_PHASEFINE, self.dev.phasefine as u32)?;
        self.cmd(SET_PEAKMODE, s.peak_detect as u32)?;
        self.cmd(SET_ROLLMODE, roll as u32)?;
        // In roll mode the scope is asked for the junk samples on top.
        self.cmd(SET_DEEPMEMORY, (ADC_SIZE + if roll { ROLL_JUNK } else { 0 }) as u32)?;
        self.cmd(SET_TIMEBASE, prescaler)?;
        self.cmd(SET_MULTI, multi_word(self.multi, external, self.multi_high))?;

        // The channel whose trigger is timed and set, unless alternating.
        let single = match &s.trigger.on {
            TriggerOn::Channel { channel, condition } => Some((*channel, Some(condition.holdoff))),
            // The external trigger takes the first channel's holdoff.
            TriggerOn::External { holdoff, .. } => Some((0, Some(*holdoff))),
            TriggerOn::Alternate(_) => None,
        };
        let mut on_mask = 0u32;
        for ch in 0..2 {
            let cs = s.channels[ch];
            if cs.on {
                on_mask |= 1 << ch;
            }
            let vb = range_index(cs.volts_per_div);
            let pos0 = cs.divisions(0.0) * COUNTS_PER_DIV;
            let comp = self.cal.comp[ch][vb] as f64;
            let ampl = self.cal.ampl[ch][vb] as f64;
            let zero = (comp - pos0 * ampl / 100.0).round().clamp(0.0, 4095.0) as u32;
            self.cmd(SET_ZERO_OFF[ch], zero)?;
            self.gain[ch] = (self.cal.gain[ch][vb] as u32).min(4095);
            self.cmd(SET_VOLT_GAIN[ch], self.gain[ch])?;
            // b1 attenuation relay, b5-6 coupling (AC 0, DC 1, GND 2), b7 on.
            let coupling = match cs.coupling {
                Coupling::AC => 0,
                Coupling::DC => 1,
                Coupling::Ground => 2,
            };
            let attenuate = (vb >= ATTENUATION_THRESHOLD) as u32;
            self.cmd(SET_CHANNEL[ch], (attenuate << 1) | (coupling << 5) | ((cs.on as u32) << 7))?;
            if let Some((timed, holdoff)) = single {
                let holdoff = if ch == timed { holdoff.unwrap_or(HOLDOFF_MIN) } else { HOLDOFF_MIN };
                self.cmd(SET_TRG_HOLDOFF[ch], holdoff_word(holdoff))?;
                if external || ch != timed {
                    self.cmd(SET_EDGE_LEVEL[ch], u16le(127, -128))?; // off
                    self.cmd(SET_FREQREF[ch], 20)?;
                }
            }
        }
        self.cmd(SET_CHL_ON, on_mask)?;

        // Samples before / after the trigger.
        let htp = (SAMPLES as f64 * (0.5 - s.trigger_at).clamp(-0.5, 0.5)).round() as i64;
        let half = (ADC_SIZE / 2) as i64;
        self.cmd(SET_PRE_TRG, (half - htp - HTP_ERR).max(0) as u32)?;
        self.cmd(SET_SUF_TRG, (half + htp + HTP_ERR).max(0) as u32)?;

        let sweep = match s.trigger.sweep {
            // In roll mode the program triggers by itself.
            _ if roll => 0,
            Sweep::Auto => 0u32,
            Sweep::Normal => 1,
            Sweep::Single => 2,
        };
        match &s.trigger.on {
            TriggerOn::Alternate(conditions) => {
                // A trigger word and its values for each channel. There is no sweep
                // mode: the scope hands out captures whether a channel triggered or not.
                for (ch, own) in conditions.iter().enumerate().take(2) {
                    let falling = own.slope == Slope::Falling;
                    let mut word = alternate_word(ch, own.kind.name(), falling, width_is(&own.kind));
                    if let Kind::Video(v) = own.kind {
                        word |= video_bits(v.standard, v.sync);
                    }
                    self.cmd(SET_TRIGGER, word)?;
                    self.set_condition(ch, &s.channels[ch], own)?;
                    self.cmd(SET_TRG_HOLDOFF[ch], holdoff_word(own.holdoff))?;
                    self.cmd(SET_EMPTY, 0)?;
                }
            }
            TriggerOn::External { slope, .. } => {
                self.cmd(SET_TRIGGER, external_word(*slope == Slope::Falling, sweep))?;
            }
            TriggerOn::Channel { channel, condition } => {
                let ch = *channel;
                self.set_condition(ch, &s.channels[ch], condition)?;
                let falling = condition.slope == Slope::Falling;
                let word = match condition.kind {
                    Kind::Video(v) => video_word(ch, v.standard, v.sync),
                    k => trigger_word(ch, k.name(), falling, width_is(&k), sweep),
                };
                self.cmd(SET_TRIGGER, word)?;
            }
        }
        self.cmd(SET_RUNSTOP, 0)?; // run
        Ok(())
    }

    /// The levels, widths and video line of channel `ch`'s trigger. The setup has
    /// mirrored the levels and the edge of an inverted channel already.
    fn set_condition(&mut self, ch: usize, input: &Channel, c: &Condition) -> Result<(), String> {
        let counts = |level: f64| input.steps(level, COUNTS_PER_DIV) as i32;
        let falling = c.slope == Slope::Falling;
        if let Kind::Slope { other_level, .. } = c.kind {
            let (a, b) = (counts(c.level), counts(other_level));
            let clamp = |v: i32| v.clamp(-LEVEL_LIMIT, LEVEL_LIMIT);
            let (high, low) = (clamp(a.max(b)), clamp(a.min(b)));
            self.cmd(SET_EDGE_LEVEL[ch], u16le(127, -128))?; // off
            self.cmd(SET_SLOPE_THRED[ch], u16le(high, low))?;
            self.cmd(SET_FREQREF[ch], (((high + low) / 2) & 0xff) as u32)?;
        } else {
            let (high, low) = edge_levels(counts(c.level), falling);
            self.cmd(SET_EDGE_LEVEL[ch], u16le(high, low))?;
            self.cmd(SET_FREQREF[ch], (((high + low) / 2) & 0xff) as u32)?;
        }
        match c.kind {
            Kind::Video(v) => {
                self.cmd(SET_VIDEOLINE, v.line << 6)?;
            }
            Kind::Pulse { width_is, width } | Kind::Slope { width_is, width, .. } => {
                for (cmd, value) in width_commands(self.dev.fpga_gen, ch, width_is, width) {
                    self.cmd(cmd, value)?;
                }
            }
            Kind::Edge => {}
        }
        Ok(())
    }

    /// What the multi port does when it is not the trigger input. Sent with the next
    /// `configure`.
    pub fn set_multi_output(&mut self, out: PortUse) {
        self.multi = out;
    }

    /// Set the level the multi port puts out when it is the program's to set
    /// (`SET_MULTI` b8, from FlorentBR's description: not measured on a scope).
    pub fn set_multi_level(&mut self, high: bool) -> Result<(), String> {
        if self.multi_high != high {
            self.multi_high = high;
            self.cmd(SET_MULTI, multi_word(self.multi, self.external, high))?;
        }
        Ok(())
    }

    /// Which channels the last capture triggered on: b0 CH1, b1 CH2.
    pub fn triggered_channels(&mut self) -> Result<u32, String> {
        Ok(self.cmd(GET_TRIGGERED, 0)?.1)
    }

    /// Normal/Single: has a triggered capture finished?
    pub fn capture_ready(&mut self) -> Result<bool, String> {
        Ok(self.capture_finished()? && self.cmd(GET_TRIGGERED, 0)?.1 != 0)
    }

    /// Take a capture now, without waiting for the trigger. `GET_DATAFINISHED`
    /// reports it when done; `GET_TRIGGERED` stays 0.
    pub fn force_trigger(&mut self) -> Result<(), String> {
        self.cmd(SET_FORCETRG, 3)?;
        Ok(())
    }

    /// Has a capture finished, triggered or not?
    pub fn capture_finished(&mut self) -> Result<bool, String> {
        Ok(self.cmd(GET_DATAFINISHED, 0)?.1 != 0)
    }

    /// Fetch one block per enabled channel. `Ok(None)` when the scope is busy.
    pub fn get_data(&mut self, on: [bool; 2]) -> Result<Option<[Option<Block>; 2]>, String> {
        if !on[0] && !on[1] {
            return Ok(Some([None, None]));
        }
        // b0-7 CH1, b8-15 CH2: 0x04 off, 0x05 on.
        let arg = (if on[0] { 0x05 } else { 0x04 }) | (if on[1] { 0x05 } else { 0x04 }) << 8;
        self.write(&Self::packet(GET_DATA, arg))?;
        let n = on.iter().filter(|&&x| x).count();
        let mut out: [Option<Block>; 2] = [None, None];
        for i in 0..n {
            let r = self.read(FRAME_BYTES, DATA_TIMEOUT)?;
            if self.verbose {
                self.log(format!("data block: {} bytes, header {}", r.len(), hex(&r[..r.len().min(FRAME_HEADER)])));
            }
            if r.len() != FRAME_BYTES {
                if i == 0 && r.len() <= 64 {
                    return Ok(None); // 'E': not ready yet
                }
                return Err(format!("unexpected data block of {} bytes", r.len()));
            }
            let ch = (r[0] as usize).min(1);
            let time_sum = u32::from_le_bytes([r[1], r[2], r[3], r[4]]);
            let periods = u32::from_le_bytes([r[5], r[6], r[7], r[8]]);
            let freq = (time_sum > 0 && periods > 0).then(|| periods as f64 / time_sum as f64 * 100e6);
            let start = FRAME_HEADER + TRIGGER_BUF;
            let samples = r[start..start + ADC_SIZE].iter().map(|&x| x as i8).collect();
            let cursor = u16::from_le_bytes([r[9], r[10]]);
            out[ch] = Some(Block { samples, freq, cursor });
        }
        Ok(Some(out))
    }
}

/// Sample rate for self-calibration: a record of 20 ms takes in a whole period of
/// the mains.
const CAL_RATE: f64 = 250e3;

/// Both channels on in range `vb`, centred on 0 V, free running.
fn calibration_setup(vb: usize, couplings: [Coupling; 2]) -> Setup {
    let channel = |coupling| Channel {
        on: true,
        coupling,
        volts_per_div: VOLTS_PER_DIV[vb],
        offset: 0.0,
        probe: 1.0,
        bandwidth_limit: false,
    };
    let condition = Condition { kind: Kind::Edge, slope: Slope::Rising, level: 1.6, holdoff: HOLDOFF_MIN };
    Setup {
        channels: couplings.map(channel).to_vec(),
        time_per_div: SAMPLES as f64 / (10.0 * CAL_RATE),
        sample_rate: CAL_RATE,
        trigger_at: 0.15,
        peak_detect: false,
        trigger: Trigger { sweep: Sweep::Auto, on: TriggerOn::Channel { channel: 0, condition } },
    }
}
/// Relays need this long after a change of range.
const CAL_RANGE_SETTLE: Duration = Duration::from_millis(500);
/// A new offset has been in place for a whole record after this long.
const CAL_SETTLE: Duration = Duration::from_millis(80);
/// A capture begun after another was fetched is ready after this long.
const CAL_NEXT: Duration = Duration::from_millis(50);

/// Self-calibration: both channels AC coupled, free running.
impl Inputs for Vds1022 {
    fn range(&mut self, vb: usize) -> Result<(), String> {
        let s = calibration_setup(vb, [Coupling::AC; 2]);
        self.verbose = false;
        self.configure(&s, Acquisition::Triggered)?;
        self.clock.sleep(CAL_RANGE_SETTLE);
        Ok(())
    }

    fn read(&mut self, dac: [u16; 2]) -> Result<[Reading; 2], String> {
        // The range is the one last set up: its gain, sent again, discards old samples.
        for c in 0..2 {
            self.cmd(SET_ZERO_OFF[c], dac[c] as u32)?;
            self.cmd(SET_VOLT_GAIN[c], self.gain[c])?;
        }
        self.clock.sleep(CAL_SETTLE);
        // The capture waiting by now may have been made while the offset was moving.
        self.next_blocks()?;
        self.clock.sleep(CAL_NEXT);
        Ok(self.next_blocks()?.map(|block| reading(&block.samples[ADC_LEAD..ADC_LEAD + SAMPLES])))
    }
}

/// Gain calibration: the channel DC coupled or grounded, free running.
impl Applied for Vds1022 {
    fn factory_gain(&self, c: usize, vb: usize) -> u16 {
        self.factory_gain[c][vb]
    }

    fn read_gain(&mut self, c: usize, vb: usize, gain: u16, grounded: bool) -> Result<Reading, String> {
        let mut couplings = [Coupling::DC; 2];
        if grounded {
            couplings[c] = Coupling::Ground;
        }
        let s = calibration_setup(vb, couplings);
        self.verbose = false;
        let before = std::mem::replace(&mut self.cal.gain[c][vb], gain);
        let set = self.configure(&s, Acquisition::Triggered);
        self.cal.gain[c][vb] = before;
        set?;
        self.clock.sleep(CAL_RANGE_SETTLE);
        // The capture waiting by now may be older than the change.
        self.next_blocks()?;
        self.clock.sleep(CAL_NEXT);
        let blocks = self.next_blocks()?;
        Ok(reading(&blocks[c].samples[ADC_LEAD..ADC_LEAD + SAMPLES]))
    }
}

impl Vds1022 {
    /// The next capture of both channels.
    fn next_blocks(&mut self) -> Result<[Block; 2], String> {
        for _ in 0..100 {
            if let Some([Some(a), Some(b)]) = self.get_data([true, true])? {
                return Ok([a, b]);
            }
            self.clock.sleep(Duration::from_millis(10));
        }
        Err("the scope sent no data".into())
    }
}

fn reading(samples: &[i8]) -> Reading {
    let mean = samples.iter().map(|&x| x as f64).sum::<f64>() / samples.len().max(1) as f64;
    let low = samples.iter().min().copied().unwrap_or(0) as f64;
    let high = samples.iter().max().copied().unwrap_or(0) as f64;
    Reading { mean, swing: high - low }
}

impl Drop for Vds1022 {
    fn drop(&mut self) {
        // Leave the scope stopped, like the vendor software does on exit.
        self.verbose = false;
        let _ = self.cmd(SET_RUNSTOP, 1);
    }
}

/// The upper and lower level of the edge trigger for a level in converter counts.
/// The edge fires at the level; the other of the two arms it, as far away as the
/// converter's range allows.
fn edge_levels(level: i32, falling: bool) -> (i32, i32) {
    let level = level.clamp(-LEVEL_LIMIT, LEVEL_LIMIT);
    if falling { ((level + LEVEL_BAND).min(ARM_LIMIT), level) } else { (level, (level - LEVEL_BAND).max(-ARM_LIMIT)) }
}

/// A time as the scope takes it: in units of 10 ns, as a mantissa of up to ten bits
/// and the power of ten to multiply it by.
fn mantissa_exponent(seconds: f64) -> (u32, u32) {
    let (mut m, mut e) = (seconds * 1e8, 0);
    while m > 1023.0 && e < 7 {
        m /= 10.0;
        e += 1;
    }
    (m.round().clamp(0.0, 1023.0) as u32, e)
}

/// The argument of `SET_TRG_HOLDOFF`: mantissa and exponent, high byte first.
fn holdoff_word(seconds: f64) -> u32 {
    let (m, e) = mantissa_exponent(seconds);
    ((m << 6 | e) as u16).swap_bytes() as u32
}

/// The argument of `SET_TRIGGER`: b13 channel, b10-11 sweep (0 auto, 1 normal,
/// 2 once). An edge trigger has b12 for falling. A slope (b8) or pulse trigger (b8
/// and b14) has its condition in b5-6, longer, equal or shorter, and b7 for falling
/// edges and negative pulses.
///
/// Measured on a VDS1022 (board V5.0.1). FlorentBR's description differs: it has
/// b14 for the slope trigger, which then never fires, and 3 to 5 for the falling
/// conditions, which then do not time negative pulses.
fn trigger_word(source: usize, kind: TriggerKind, falling: bool, is: WidthIs, sweep: u32) -> u32 {
    let common = ((source as u32 & 1) << 13) | (sweep << 10);
    let condition = match is {
        WidthIs::Longer => 0,
        WidthIs::Equal => 1,
        WidthIs::Shorter => 2,
    } + 4 * falling as u32;
    common
        | match kind {
            TriggerKind::Edge => (falling as u32) << 12,
            TriggerKind::Slope => 0x0100 | condition << 5,
            TriggerKind::Pulse => 0x4100 | condition << 5,
            // `video_word` adds the rest, which takes the place of the sweep mode.
            TriggerKind::Video => 0x4000,
        }
}

/// The standard and sync of a video trigger, in the bits both kinds of trigger word
/// share: the standard in b7 and b9, the sync in b10-12.
fn video_bits(standard: VideoStandard, sync: VideoSync) -> u32 {
    let standard = standard as u32;
    (standard & 1) << 7 | (standard >> 1) << 9 | (sync as u32) << 10
}

/// The trigger word of a video trigger on a channel: b14 set, b8 clear, b13 the
/// channel; no sweep mode. As OWON's program 1.1.5-cf19 builds it, which allows CH1
/// only. Not tried with a video signal; sync-like pulses did not trigger it.
fn video_word(source: usize, standard: VideoStandard, sync: VideoSync) -> u32 {
    0x4000 | (source as u32 & 1) << 13 | video_bits(standard, sync)
}

/// The trigger word of the multi port as the input: b0 set, b13 clear, b12 for a
/// falling edge, b10-11 sweep. Built as OWON's program 1.1.5-cf19 builds it; with
/// nothing wired to the port a VDS1022 stops triggering on the channels. Not tried
/// with a signal on the port.
fn external_word(falling: bool, sweep: u32) -> u32 {
    1 | (falling as u32) << 12 | sweep << 10
}

/// The trigger word of one channel when alternating: b15 set, b14 channel, the type
/// in b13 (slope) and b8, the rest as in `trigger_word` but without a sweep mode.
/// Edge and pulse triggers measured on a VDS1022 (board V5.0.1).
fn alternate_word(ch: usize, kind: TriggerKind, falling: bool, is: WidthIs) -> u32 {
    let single = trigger_word(0, kind, falling, is, 0);
    let kind = match kind {
        TriggerKind::Edge => single & 0x1000,
        TriggerKind::Slope => 0x2000 | (single & 0x00e0),
        TriggerKind::Pulse => 0x2100 | (single & 0x00e0),
        // `configure` adds the standard and sync.
        TriggerKind::Video => 0x0100,
    };
    0x8000 | (ch as u32 & 1) << 14 | kind
}

/// The argument of `SET_MULTI`.
fn multi_word(out: PortUse, external: bool, high: bool) -> u32 {
    match out {
        _ if external => MULTI_TRIGGER_IN,
        PortUse::TriggerOut => MULTI_TRIGGER_OUT,
        PortUse::Level => MULTI_PASS_FAIL | (high as u32) << 8,
    }
}

/// The range nearest to `volts_per_div`.
fn range_index(volts_per_div: f64) -> usize {
    crate::scope::capabilities::nearest(&VOLTS_PER_DIV, volts_per_div)
}

/// How a pulse or slope trigger compares the width; what other kinds pass on.
fn width_is(kind: &Kind) -> WidthIs {
    match kind {
        Kind::Pulse { width_is, .. } | Kind::Slope { width_is, .. } => *width_is,
        _ => WidthIs::Longer,
    }
}

/// The commands that set the width of a pulse or slope trigger.
fn width_commands(fpga_gen: u32, ch: usize, is: WidthIs, seconds: f64) -> Vec<(Cmd, u32)> {
    if fpga_gen >= 3 {
        let ticks = (seconds * 1e8).round() as u32;
        return vec![(SET_TRG_CDT_GL[ch], ticks & 0xffff), (SET_TRG_CDT_HL[ch], ticks >> 16)];
    }
    if is == WidthIs::Equal {
        // A band of 5 % either side, both limits with the exponent of the upper.
        let (high, e) = mantissa_exponent(seconds * 1.05);
        let low = (seconds * 0.95 * 1e8 / 10f64.powi(e as i32)).round() as u32;
        vec![(SET_TRG_CDT_EQU_H[ch], high << 6 | e), (SET_TRG_CDT_EQU_L[ch], low)]
    } else {
        let (m, e) = mantissa_exponent(seconds);
        vec![(SET_TRG_CDT_GL[ch], m), (SET_TRG_CDT_EQU_H[ch], e)]
    }
}

/// Two signed bytes packed little-endian into a u16 argument.
fn u16le(lsb: i32, msb: i32) -> u32 {
    (lsb as u32 & 0xff) | ((msb as u32 & 0xff) << 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fpga_generation_from_version() {
        assert_eq!(fpga_gen("V2.7.0"), Some(3));
        assert_eq!(fpga_gen("V2.6.0"), Some(2));
        assert_eq!(fpga_gen("V2.5"), Some(1));
        assert_eq!(fpga_gen("V5.0.0"), Some(5));
        assert_eq!(fpga_gen("V4.1"), Some(4));
    }

    #[test]
    fn flash_parsing() {
        let mut f = vec![0u8; FLASH_SIZE];
        f[0] = 0xaa;
        f[1] = 0x55;
        f[2] = 2;
        f[6] = 0x34;
        f[7] = 0x12; // gain CH1 5 mV
        let dev = b"V2.7.0\0VDS1022I1809215\0";
        f[207..207 + dev.len()].copy_from_slice(dev);
        let (cal, info) = parse_flash(&f).unwrap();
        assert_eq!(cal.gain[0][0], 0x1234);
        assert_eq!(info.version, "V2.7.0");
        assert_eq!(info.serial, "VDS1022I1809215");
        assert_eq!(info.fpga_gen, 3);
    }

    #[test]
    fn replies() {
        assert_eq!(parse_reply(&[b'S', 1, 0, 0, 0]), Some((b'S', 1)));
        assert_eq!(parse_reply(&[b'S', 1]), None);
    }

    #[test]
    fn trigger_levels_reach_five_divisions() {
        assert_eq!(edge_levels(40, false), (40, 30));
        assert_eq!(edge_levels(40, true), (50, 40));
        assert_eq!(edge_levels(125, false), (125, 115));
        assert_eq!(edge_levels(-125, true), (-115, -125));
        // At the ends the arming level stops at the converter's range.
        assert_eq!(edge_levels(-125, false), (-125, -126));
        assert_eq!(edge_levels(125, true), (126, 125));
        assert_eq!(edge_levels(400, false), (125, 115));
    }

    #[test]
    fn holdoff_words() {
        // The value that was always sent for 100 ns.
        assert_eq!(holdoff_word(100e-9), 0x8002);
        assert_eq!(mantissa_exponent(10.23e-6), (1023, 0));
        assert_eq!(mantissa_exponent(1e-3), (1000, 2));
        assert_eq!(holdoff_word(1e-3), ((1000u16 << 6 | 2).swap_bytes()) as u32);
        assert_eq!(mantissa_exponent(10.0), (1000, 6));
    }

    #[test]
    fn trigger_words() {
        use TriggerKind::*;
        use WidthIs::*;
        assert_eq!(trigger_word(0, Edge, false, Longer, 0), 0);
        assert_eq!(trigger_word(1, Edge, true, Longer, 2), 0x3800);
        assert_eq!(trigger_word(0, Slope, false, Longer, 1), 0x0500);
        assert_eq!(trigger_word(0, Slope, true, Shorter, 0), 0x01c0);
        assert_eq!(trigger_word(0, Pulse, false, Shorter, 0), 0x4140);
        assert_eq!(trigger_word(1, Pulse, true, Equal, 1), 0x65a0);
    }

    #[test]
    fn external_and_alternate_words() {
        use TriggerKind::*;
        use WidthIs::*;
        assert_eq!(external_word(false, 1), 0x0401);
        assert_eq!(external_word(true, 2), 0x1801);
        assert_eq!(alternate_word(0, Edge, false, Longer), 0x8000);
        assert_eq!(alternate_word(1, Edge, true, Longer), 0xd000);
        assert_eq!(alternate_word(0, Slope, false, Equal), 0xa020);
        assert_eq!(alternate_word(1, Pulse, true, Shorter), 0xe1c0);
    }

    #[test]
    fn video_words() {
        use VideoStandard::*;
        use VideoSync::*;
        assert_eq!(video_word(0, Ntsc, Line), 0x4000);
        assert_eq!(video_word(0, Pal, Field), 0x4480);
        assert_eq!(video_word(0, Secam, LineNumber), 0x5200);
        assert_eq!(alternate_word(0, TriggerKind::Video, false, WidthIs::Longer) | video_bits(Pal, Odd), 0x8980);
    }

    #[test]
    fn multi_port_words() {
        assert_eq!(multi_word(PortUse::TriggerOut, false, true), 0);
        assert_eq!((multi_word(PortUse::Level, false, false), multi_word(PortUse::Level, false, true)), (1, 0x101));
        assert_eq!(multi_word(PortUse::Level, true, true), 2);
        assert_eq!(multi_word(PortUse::TriggerOut, true, false), 2);
    }

    #[test]
    fn trigger_widths() {
        // 1 ms is 100 000 units of 10 ns.
        let new = width_commands(5, 0, WidthIs::Longer, 1e-3);
        assert_eq!(new.iter().map(|c| (c.0.addr, c.1)).collect::<Vec<_>>(), [(0x42, 34464), (0x44, 1)]);
        let old = width_commands(2, 1, WidthIs::Shorter, 1e-3);
        assert_eq!(old.iter().map(|c| (c.0.addr, c.1)).collect::<Vec<_>>(), [(0x46, 1000), (0x3a, 2)]);
        let equal = width_commands(1, 0, WidthIs::Equal, 1e-5);
        assert_eq!(equal.iter().map(|c| (c.0.addr, c.1)).collect::<Vec<_>>(), [(0x32, 105 << 6 | 1), (0x36, 95)]);
    }

    #[test]
    fn packets() {
        assert_eq!(Vds1022::packet(GET_DATA, 0x0505), vec![0x00, 0x10, 0, 0, 2, 5, 5]);
        assert_eq!(u16le(127, -128), 0x807f);
    }
}

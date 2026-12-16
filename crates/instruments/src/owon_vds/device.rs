//! The VDS1022 behind the `Scope` interface, and its `Driver`.
//!
//! Opening reads the flash, takes the calibration kept in the device store and sees to
//! the FPGA image (`Opening::NeedsFirmware` when it has to be uploaded). Capturing
//! follows what the capture thread has always sent:
//!
//! * triggered: in Normal and Single the scope is asked whether a capture is ready
//!   (finished, when forced), then for the samples; which channels triggered is asked
//!   only where the samples cannot say (external, alternate, video). A capture holds
//!   all 5100 samples, `ADC_LEAD` of them before the 5000 that `Setup::trigger_at`
//!   counts in;
//! * roll mode: the scope always answers with its newest samples, and only the time
//!   says how many are new. A chunk holds those of the trace begun at `start`, without
//!   the junk and the lag (`roll_fresh`); it overlaps the one before;
//! * streaming: blocks are joined by the cursor and their samples (`Stitcher`), and the
//!   first samples, older than the settings or never written, are left out
//!   (`stream::unsettled`). The count of a stream begins after them.
//!
//! `poll` looks once and does not wait: the core paces. A setup taken while capturing
//! is sent with the next `poll` or `start`, so that a change of the acquisition right
//! after it sends it once. After a calibration the scope is stopped: start it again.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::calibration::{self as cal, Gains, Zeros};
use super::firmware::{self, Bitstream};
use super::stream::{self, Stitcher};
use super::{
    ADC_SIZE, Block, COUNTS_PER_DIV, PID, PortUse, ROLL_BELOW, SAMPLES, SET_RUNSTOP, TIME_PER_DIV, VID, VOLTS_PER_DIV,
    Vds1022, range_index, roll_fresh, trigger_place,
};
use crate::clock::Clock;
use crate::driver::{Candidate, DeviceStore, Driver, Env, Opening, Port, Request, Scan};
use crate::link::Link;
use crate::scope::capabilities::{KindOffered, Rates, Roll, Streaming, Triggering};
use crate::scope::setup::{Coupling, Kind, Setup, Sweep, TriggerKind, TriggerOn};
use crate::scope::{
    Acquisition, Calibrated, Calibration, Capabilities, Capture, Chunk, Error, Event, Identity, MultiPort, PortOut,
    Progress, Result, Samples, Scope,
};
use crate::usb;

/// The first part of the VDS1022's connection strings.
pub const NAME: &str = "owon-vds";
/// The scope's clock, which the sample rate divides.
const CLOCK: f64 = 100e6;
/// The slowest rate the program asks for: 5 S/s.
const MAX_DIVIDER: u32 = 20_000_000;
/// How far a channel's offset reaches either way, in divisions.
const OFFSET_DIVISIONS: f64 = 4.0;
/// Polls logged in full after the scope is set up.
const LOGGED_POLLS: u32 = 3;

/// The family of the OWON VDS1022 and VDS1022I.
pub struct OwonVdsDriver;

impl Driver for OwonVdsDriver {
    fn name(&self) -> &'static str {
        NAME
    }

    fn scan(&self, found: &Scan) -> Vec<Candidate> {
        let ours = found.usb.iter().filter(|d| d.vendor == VID && d.product == PID);
        // Every VDS1022 gives "VDS1022" as its USB serial number: which one it is shows
        // only in its flash, once it is open.
        ours.map(|d| Candidate {
            driver: NAME,
            connection: format!("{NAME}:usb"),
            unique: false,
            label: "OWON VDS1022".into(),
            port: Port::Usb(Box::new(d.clone())),
        })
        .collect()
    }

    fn open(&self, candidate: Candidate, env: Env) -> Result<Opening> {
        let Port::Usb(device) = candidate.port else {
            return Err(Error::Unsupported("the VDS1022 is reached over USB only".into()));
        };
        let found = device.found.ok_or_else(|| Error::Failed("this USB device cannot be opened".into()))?;
        open_link(Box::new(usb::Link::open(found)?), env)
    }
}

/// Open a VDS1022 on this link: drain what an earlier program left, check that it
/// answers like one, read its flash, take the calibration kept in the device store and
/// see to the FPGA.
pub fn open_link(link: Box<dyn Link>, env: Env) -> Result<Opening> {
    let Env { log, store, clock } = env;
    let mut d = Vds1022::open_link(link, log)?;
    d.set_clock(clock);
    d.read_flash()?;
    let own = take_own(&mut d, &*store);
    if d.fpga_loaded()? {
        d.log("FPGA firmware already loaded".into());
        return Ok(Opening::Ready(Box::new(OwonVds::new(d, store, own))));
    }
    let generation = d.dev.fpga_gen;
    let image = firmware::image(generation)
        .ok_or_else(|| Error::Unsupported(format!("no FPGA firmware known for board generation {generation}")))?;
    let request = Request {
        name: image.name.into(),
        size: image.size,
        sha256: image.sha256().into(),
        url: image.url(),
        why: format!(
            "The scope (board {}) forgets its FPGA image when it is switched off, and OWNO Scope does not \
             carry OWON's images.",
            d.dev.version
        ),
    };
    let resume = Box::new(move |data: Vec<u8>| -> Result<Opening> {
        image.verify(&data)?;
        d.upload_fpga(&Bitstream { name: image.name.into(), data })?;
        Ok(Opening::Ready(Box::new(OwonVds::new(d, store, own))))
    });
    Ok(Opening::NeedsFirmware(request, resume))
}

/// Use the values kept in the store in place of the flash's. True if there were any.
fn take_own(d: &mut Vds1022, store: &dyn DeviceStore) -> bool {
    let serial = d.dev.serial.clone();
    let mut any = false;
    match read_json::<Zeros>(store, &cal::zeros_file(&serial)) {
        Ok(Some(zeros)) => {
            d.set_zeros(&zeros);
            d.log("using the self-calibration kept on this computer".into());
            any = true;
        }
        Err(e) => d.log(format!("{e}; using the factory calibration")),
        Ok(None) => {}
    }
    match read_json::<Gains>(store, &cal::gains_file(&serial)) {
        Ok(Some(gains)) => {
            d.set_gains(&gains);
            d.log("using the amplification set from a known voltage".into());
            any = true;
        }
        Err(e) => d.log(format!("{e}; using the factory amplification")),
        Ok(None) => {}
    }
    any
}

/// `Ok(None)` when the store has no such file.
fn read_json<T: serde::de::DeserializeOwned>(store: &dyn DeviceStore, name: &str) -> Result<Option<T>> {
    let Some(data) = store.read(name)? else { return Ok(None) };
    serde_json::from_slice(&data).map(Some).map_err(|e| Error::Failed(format!("could not read {name}: {e}")))
}

fn write_json<T: serde::Serialize>(store: &mut dyn DeviceStore, name: &str, value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(|e| Error::Failed(e.to_string()))?;
    store.write(name, text.as_bytes())
}

/// What the VDS1022 can do.
pub fn capabilities(fpga_gen: u32) -> Capabilities {
    let kind = |kind, trusted| KindOffered { kind, trusted };
    Capabilities {
        channels: 2,
        volts_per_div: VOLTS_PER_DIV.to_vec(),
        offset_limit: VOLTS_PER_DIV.iter().map(|v| v * OFFSET_DIVISIONS).collect(),
        couplings: vec![
            crate::scope::setup::Coupling::DC,
            crate::scope::setup::Coupling::AC,
            crate::scope::setup::Coupling::Ground,
        ],
        time_per_div: TIME_PER_DIV.to_vec(),
        sample_rates: Rates::Divided { clock: CLOCK, max_divider: MAX_DIVIDER },
        record: ADC_SIZE,
        on_screen: SAMPLES,
        bits: 8,
        trigger: Triggering {
            // The edge is checked against the samples. A pulse can be too short for
            // them to show, and a video signal's sync is not found in them: there the
            // scope's word is taken.
            kinds: vec![
                kind(TriggerKind::Edge, false),
                kind(TriggerKind::Pulse, true),
                kind(TriggerKind::Slope, true),
                kind(TriggerKind::Video, true),
            ],
            video_channels: vec![0, 1],
            external: true,
            alternate: true,
            holdoff: 100e-9..=102.0,
            // From generation 3 the width is one 32-bit count of 10 ns.
            width: 10e-9..=if fpga_gen >= 3 { 42.0 } else { 102.0 },
            level_divisions: 5.0,
        },
        peak_detect: true,
        roll: Some(Roll { below: ROLL_BELOW }),
        streaming: Some(Streaming { up_to: stream::MOST_RATE }),
        counter: true,
        calibration: true,
        firmware: true,
        multi_port: true,
        own_probe: false,
        bandwidth_limit: None,
        fetch_pause: false,
        records: vec![],
    }
}

/// An open VDS1022.
pub struct OwonVds {
    d: Vds1022,
    identity: Identity,
    capabilities: Capabilities,
    store: Box<dyn DeviceStore>,
    /// The zero or amplification values in use are the scope's own.
    own: bool,
    /// The setup last taken.
    setup: Option<Setup>,
    /// How it captures, from `start` until `stop`.
    how: Option<Acquisition>,
    /// A setup taken while capturing is still to be sent.
    pending: bool,
    /// When the setup was last sent.
    started: Instant,
    /// A capture without a trigger has been asked for and not handed out yet.
    forcing: bool,
    /// The scope still has to be told: sending the setup drops an earlier force.
    send_force: bool,
    stitcher: Stitcher,
    /// Samples of the stream still to be left out.
    stale: usize,
    /// Samples of the stream handed out or missed.
    end: u64,
    /// Captures and chunks handed out since the setup was sent.
    polls: u32,
}

impl OwonVds {
    fn new(d: Vds1022, store: Box<dyn DeviceStore>, own: bool) -> OwonVds {
        let identity = Identity {
            maker: "OWON".into(),
            model: "VDS1022".into(),
            serial: d.dev.serial.clone(),
            firmware: firmware::image(d.dev.fpga_gen).map_or_else(String::new, |i| i.name.to_string()),
            hardware: d.dev.version.clone(),
        };
        let now = d.clock().now();
        OwonVds {
            capabilities: capabilities(d.dev.fpga_gen),
            identity,
            d,
            store,
            own,
            setup: None,
            how: None,
            pending: false,
            started: now,
            forcing: false,
            send_force: false,
            stitcher: Stitcher::new(1.0),
            stale: 0,
            end: 0,
            polls: 0,
        }
    }

    /// The driver underneath, for what the interface does not offer yet.
    pub fn device(&mut self) -> &mut Vds1022 {
        &mut self.d
    }

    fn clock(&self) -> &Arc<dyn Clock> {
        self.d.clock()
    }

    /// `want` as the scope takes it.
    fn rounded(&self, want: &Setup) -> Result<Setup> {
        if want.channels.len() != 2 {
            return Err(Error::Unsupported(format!("the VDS1022 has 2 channels, not {}", want.channels.len())));
        }
        let mut got = want.clone();
        for c in &mut got.channels {
            c.volts_per_div = VOLTS_PER_DIV[range_index(c.volts_per_div)];
        }
        if want.sample_rate.is_nan() || want.sample_rate <= 0.0 {
            return Err(Error::Unsupported(format!("no sample rate of {} S/s", want.sample_rate)));
        }
        got.sample_rate = CLOCK / (CLOCK / want.sample_rate).round().clamp(1.0, MAX_DIVIDER as f64);
        got.trigger_at = want.trigger_at.clamp(0.0, 1.0);
        match &want.trigger.on {
            TriggerOn::Channel { channel, .. } if *channel >= 2 => {
                return Err(Error::Unsupported(format!("there is no channel {}", channel + 1)));
            }
            TriggerOn::Alternate(conditions) if conditions.len() != 2 => {
                return Err(Error::Unsupported("alternating takes one condition for each channel".into()));
            }
            _ => {}
        }
        Ok(got)
    }

    /// Send the setup for capturing as `how` says, and begin anew.
    fn send(&mut self, how: Acquisition) -> Result<()> {
        let Some(setup) = self.setup.clone() else {
            return Err(Error::Failed("the scope has not been given a setup".into()));
        };
        self.d.verbose = true;
        self.pending = false;
        self.d.configure(&setup, how)?;
        let rate = setup.sample_rate;
        self.started = self.clock().now();
        self.send_force = self.forcing;
        self.stitcher = Stitcher::new(rate);
        self.stale = if how == Acquisition::Stream { stream::unsettled(rate) } else { 0 };
        self.end = 0;
        self.polls = 0;
        Ok(())
    }

    /// Samples taken since the setup was sent, by the clock.
    fn taken(&self, rate: f64) -> u64 {
        (self.clock().since(self.started).as_secs_f64() * rate) as u64
    }

    fn on(&self) -> [bool; 2] {
        let s = self.setup.as_ref().expect("a setup while capturing");
        [s.channels[0].on, s.channels[1].on]
    }

    /// The last `len` samples of each block, with what turns them into volts.
    ///
    /// The scope does not ground the input of a channel set to Ground: its samples
    /// go on showing the signal, AC coupled. OWON's program overwrites them with the
    /// zero position, and so does this.
    fn samples(&self, blocks: &[Option<Block>; 2], len: usize) -> Vec<Option<Samples>> {
        let s = self.setup.as_ref().expect("a setup while capturing");
        blocks
            .iter()
            .zip(&s.channels)
            .map(|(b, c)| {
                let b = b.as_ref()?;
                let newest = &b.samples[b.samples.len() - len.min(b.samples.len())..];
                if c.coupling == Coupling::Ground {
                    let volts_per_step = c.volts_per_div / COUNTS_PER_DIV;
                    return Some(Samples { raw: vec![0; newest.len()], volts_per_step, volts_at_zero: 0.0 });
                }
                let raw = newest.iter().map(|&x| x as i16).collect();
                Some(Samples { raw, volts_per_step: c.volts_per_div / COUNTS_PER_DIV, volts_at_zero: c.offset })
            })
            .collect()
    }

    /// The hardware counter's result for each channel; none for a grounded one, as
    /// it counts on what the input still sees.
    fn frequencies(&self, blocks: &[Option<Block>; 2]) -> Vec<Option<f64>> {
        let s = self.setup.as_ref().expect("a setup while capturing");
        blocks
            .iter()
            .zip(&s.channels)
            .map(|(b, c)| b.as_ref().and_then(|b| b.freq).filter(|_| c.coupling != Coupling::Ground))
            .collect()
    }

    fn handed_out(&mut self) {
        self.polls += 1;
        self.d.verbose = self.polls < LOGGED_POLLS;
    }

    fn poll_capture(&mut self) -> Result<Event> {
        let setup = self.setup.clone().expect("a setup while capturing");
        let forced = self.forcing;
        let auto = setup.trigger.sweep == Sweep::Auto;
        if !auto {
            // Normal and Single: a finished capture, and a triggered one unless forced.
            let ready = if forced {
                if std::mem::take(&mut self.send_force) {
                    self.d.force_trigger()?;
                }
                self.d.capture_finished()?
            } else {
                self.d.capture_ready()?
            };
            if !ready {
                return Ok(Event::Idle);
            }
        }
        // Which channel triggered, or whether the multi port did, only the scope knows.
        let by_scope = match &setup.trigger.on {
            TriggerOn::Channel { condition, .. } => matches!(condition.kind, Kind::Video(_)),
            TriggerOn::External { .. } | TriggerOn::Alternate(_) => true,
        };
        let seen = if by_scope { Some(self.d.triggered_channels()?) } else { None };
        let Some(blocks) = self.d.get_data(self.on())? else { return Ok(Event::Idle) };
        let triggered = match (seen, &setup.trigger.on) {
            // Which bit the multi port sets is not known: any.
            (Some(bits), TriggerOn::External { .. }) => Some(vec![bits != 0; 2]),
            (Some(bits), _) => Some(vec![bits & 1 != 0, bits & 2 != 0]),
            _ if forced => Some(vec![false; 2]),
            // It said that a channel triggered, and only this one was armed.
            (None, TriggerOn::Channel { channel, .. }) if !auto => Some((0..2).map(|c| c == *channel).collect()),
            _ => None,
        };
        self.forcing = false;
        self.handed_out();
        Ok(Event::Capture(Capture {
            channels: self.samples(&blocks, ADC_SIZE),
            sample_rate: setup.sample_rate,
            trigger_at: trigger_place(setup.trigger_at),
            triggered,
            frequency: self.frequencies(&blocks),
        }))
    }

    fn poll_roll(&mut self) -> Result<Event> {
        let rate = self.setup.as_ref().expect("a setup while capturing").sample_rate;
        // Counted before the samples are fetched, so none older than the trace get in.
        let len = roll_fresh(self.taken(rate));
        let Some(blocks) = self.d.get_data(self.on())? else { return Ok(Event::Idle) };
        // The last sample is the one just taken.
        let end = self.taken(rate);
        self.handed_out();
        Ok(Event::Chunk(Chunk {
            channels: self.samples(&blocks, len),
            sample_rate: rate,
            end,
            frequency: self.frequencies(&blocks),
        }))
    }

    fn poll_stream(&mut self) -> Result<Event> {
        let rate = self.setup.as_ref().expect("a setup while capturing").sample_rate;
        let at = self.clock().since(self.started).as_secs_f64();
        let Some(blocks) = self.d.get_data(self.on())? else { return Ok(Event::Idle) };
        let cursor = blocks.iter().flatten().next().map_or(0, |b| b.cursor);
        let samples = blocks.each_ref().map(|b| b.as_ref().map(|b| &b.samples[..]));
        // The first block only says where to go on from.
        let piece = self.stitcher.push(cursor, samples, at);
        let new = piece.map_or(0, |p| p.new);
        // A block that does not join is a gap, however short.
        let lost = piece.map_or(0, |p| p.lost.max(p.gap as u64));
        let old = self.stale.min(new);
        self.stale -= old;
        let new = new - old;
        self.end += lost + new as u64;
        self.handed_out();
        Ok(Event::Chunk(Chunk {
            channels: self.samples(&blocks, new),
            sample_rate: rate,
            end: self.end,
            frequency: self.frequencies(&blocks),
        }))
    }

    /// The scope was set up for something else: capturing has to be started again.
    fn interrupted(&mut self) {
        self.how = None;
        self.pending = false;
    }
}

impl Scope for OwonVds {
    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        let got = self.rounded(want)?;
        self.setup = Some(got.clone());
        self.pending = self.how.is_some();
        Ok(got)
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        let rate = self.setup.as_ref().map_or(0.0, |s| s.sample_rate);
        match how {
            Acquisition::Roll if rate >= ROLL_BELOW => {
                return Err(Error::Unsupported(format!("no roll mode at {rate} S/s")));
            }
            Acquisition::Stream if rate > stream::MOST_RATE => {
                return Err(Error::Unsupported(format!("no streaming at {rate} S/s")));
            }
            _ => {}
        }
        self.how = Some(how);
        let sent = self.send(how);
        if sent.is_err() {
            self.how = None;
        }
        sent
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        let Some(how) = self.how else {
            self.clock().sleep(wait);
            return Ok(Event::Idle);
        };
        if self.pending {
            self.send(how)?;
        }
        match how {
            Acquisition::Triggered => self.poll_capture(),
            Acquisition::Roll => self.poll_roll(),
            Acquisition::Stream => self.poll_stream(),
        }
    }

    fn force_trigger(&mut self) -> Result<()> {
        (self.forcing, self.send_force) = (true, true);
        Ok(())
    }

    fn cancel_force(&mut self) {
        (self.forcing, self.send_force) = (false, false);
    }

    fn stop(&mut self) -> Result<()> {
        self.interrupted();
        self.forcing = false;
        self.d.cmd(SET_RUNSTOP, 1)?;
        Ok(())
    }

    fn calibration(&mut self) -> Option<&mut dyn Calibration> {
        Some(self)
    }

    fn multi_port(&mut self) -> Option<&mut dyn MultiPort> {
        Some(self)
    }
}

/// The ranges as the program names them: "5 mV", "1 V".
fn range_name(volts: f64) -> String {
    match volts < 1.0 {
        true => format!("{} mV", (volts * 1e3).round()),
        false => format!("{volts} V"),
    }
}

impl Calibration for OwonVds {
    fn zero(&mut self, progress: Progress) -> Result<Calibrated> {
        self.interrupted();
        let factory = self.d.factory_zeros();
        let found = cal::calibrate(&factory, &mut self.d, progress)?;
        let mut details = Vec::new();
        for (name, new, old) in
            [("zero", &found.zeros.comp, &factory.comp), ("offset", &found.zeros.ampl, &factory.ampl)]
        {
            for c in 0..2 {
                details.push(format!("{name} CH{}: {:?}, factory {:?}", c + 1, new[c], old[c]));
            }
        }
        write_json(&mut *self.store, &cal::zeros_file(&self.d.dev.serial), &found.zeros)?;
        self.d.set_zeros(&found.zeros);
        self.own = true;
        Ok(Calibrated { before: found.before, after: found.after, unit: "counts", details })
    }

    fn gain_fits(&self, volts: f64) -> bool {
        !cal::gain_ranges(volts).is_empty()
    }

    fn gain(&mut self, channel: usize, volts: f64, progress: Progress) -> Result<Calibrated> {
        self.interrupted();
        let file = cal::gains_file(&self.d.dev.serial);
        // Ranges set from other voltages before stay.
        let mut gains: Gains = read_json(&*self.store, &file)?.unwrap_or_default();
        let found = cal::calibrate_gain(channel, volts, &mut self.d, progress)?;
        let mut details = Vec::new();
        for f in &found {
            gains[channel][f.vb] = Some(f.gain);
            details.push(format!(
                "gain CH{} {}/div: {}, factory {}; was {:.1} % off, now {:.1} %",
                channel + 1,
                range_name(VOLTS_PER_DIV[f.vb]),
                f.gain,
                cal::Applied::factory_gain(&self.d, channel, f.vb),
                f.before * 100.0,
                f.after * 100.0
            ));
        }
        write_json(&mut *self.store, &file, &gains)?;
        self.d.set_gains(&gains);
        self.own = true;
        let worst = |of: fn(&cal::GainFound) -> f64| found.iter().map(|f| of(f).abs() * 100.0).fold(0.0, f64::max);
        Ok(Calibrated { before: worst(|f| f.before), after: worst(|f| f.after), unit: "%", details })
    }

    fn forget(&mut self) -> Result<()> {
        self.interrupted();
        let serial = self.d.dev.serial.clone();
        self.store.remove(&cal::zeros_file(&serial))?;
        self.store.remove(&cal::gains_file(&serial))?;
        let factory = self.d.factory_zeros();
        self.d.set_zeros(&factory);
        self.d.set_gains(&Default::default());
        self.own = false;
        Ok(())
    }

    fn own_values(&self) -> bool {
        self.own
    }
}

/// The port's use is sent with the next setup; a level at once, when it changes.
impl MultiPort for OwonVds {
    fn output(&mut self, out: PortOut) -> Result<()> {
        match out {
            PortOut::Trigger => self.d.set_multi_output(PortUse::TriggerOut),
            PortOut::Level(high) => {
                self.d.set_multi_output(PortUse::Level);
                self.d.set_multi_level(high)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::lock::Locked;
    use std::sync::Mutex;

    use super::super::{
        FLASH_SIZE, FRAME_BYTES, FRAME_HEADER, GET_DATA, GET_DATAFINISHED, GET_MACHINE, GET_TRIGGERED, QUERY_FPGA,
        READ_FLASH, SET_FORCETRG, SET_MULTI, SET_PHASEFINE, SET_TIMEBASE, TRIGGER_BUF,
    };
    use super::*;
    use crate::clock::Stepping;
    use crate::driver::MemoryStore;
    use crate::link::fake::{Fake, Sent};
    use crate::scope::setup::{Channel, Condition, Slope, Trigger};

    /// A made-up flash: board V5.0.1, serial TEST0001.
    fn flash() -> Vec<u8> {
        let mut f = vec![0u8; FLASH_SIZE];
        f[..2].copy_from_slice(&0x55aau16.to_le_bytes());
        f[2] = 2;
        for (i, v) in f[6..126].chunks_mut(2).enumerate() {
            v.copy_from_slice(&(1000 + i as u16).to_le_bytes());
        }
        let dev = b"V5.0.1\0TEST0001\0";
        f[207..207 + dev.len()].copy_from_slice(dev);
        f
    }

    /// What the made-up scope does.
    #[derive(Default)]
    struct State {
        fpga: bool,
        /// What `GET_TRIGGERED` answers, the next ones first.
        triggered: Vec<u32>,
        /// The sample rate the timebase gives.
        rate: f64,
        /// When the settings were last sent, by the clock.
        since: Duration,
    }

    /// The samples it takes: a pattern that never repeats within a block.
    fn signal(i: u64) -> i8 {
        (((i * 7919) ^ (i >> 5)) % 200) as i8
    }

    fn scope(fpga: bool) -> (Arc<Stepping>, Fake, Arc<Mutex<State>>) {
        let clock = Stepping::new(0.0);
        let state = Arc::new(Mutex::new(State { fpga, rate: 1e6, ..State::default() }));
        let (st, c) = (state.clone(), clock.clone());
        let answer = Box::new(move |data: &[u8]| {
            let mut st = st.locked();
            let addr = u32::from_le_bytes(data[..4].try_into().unwrap());
            let mut value = [0u8; 4];
            value[..data.len() - 5].copy_from_slice(&data[5..]);
            let value = u32::from_le_bytes(value);
            let reply = |v: u32| {
                let mut r = vec![b'S'];
                r.extend_from_slice(&v.to_le_bytes());
                vec![r]
            };
            match addr {
                a if a == READ_FLASH.addr => vec![flash()],
                a if a == GET_MACHINE.addr => reply(1),
                a if a == QUERY_FPGA.addr => reply(st.fpga as u32),
                a if a == GET_TRIGGERED.addr => reply(if st.triggered.is_empty() { 1 } else { st.triggered.remove(0) }),
                a if a == GET_DATAFINISHED.addr => reply(1),
                a if a == GET_DATA.addr => {
                    // The newest samples, counted since the settings were sent.
                    let n = ((c.passed() - st.since).as_secs_f64() * st.rate) as u64 + 10_000;
                    (0..2u8)
                        .filter(|&ch| (value >> (8 * ch)) & 0xff == 5)
                        .map(|ch| {
                            let mut b = vec![0u8; FRAME_BYTES];
                            b[0] = ch;
                            b[1..5].copy_from_slice(&100_000u32.to_le_bytes());
                            b[5..9].copy_from_slice(&1u32.to_le_bytes());
                            b[9..11].copy_from_slice(&(((n / 8 * 8) % stream::MEMORY as u64) as u16).to_le_bytes());
                            for (k, x) in b[FRAME_HEADER + TRIGGER_BUF..].iter_mut().enumerate() {
                                *x = signal(n - ADC_SIZE as u64 + k as u64) as u8;
                            }
                            b
                        })
                        .collect()
                }
                a => {
                    if a == SET_TIMEBASE.addr {
                        st.rate = CLOCK / value as f64;
                    }
                    if a == SET_PHASEFINE.addr {
                        st.since = c.passed();
                    }
                    reply(0)
                }
            }
        });
        let link = Fake::new(clock.clone(), 64, answer);
        (clock, link, state)
    }

    fn env(clock: &Arc<Stepping>, store: &MemoryStore) -> Env {
        Env { log: Box::new(|_| {}), store: Box::new(store.clone()), clock: clock.clone() }
    }

    /// An open scope with its FPGA loaded, what it sends, its state and clock.
    fn open() -> (Box<dyn Scope>, Sent, Arc<Mutex<State>>, Arc<Stepping>) {
        let (clock, link, state) = scope(true);
        let sent = link.wrote.clone();
        let Opening::Ready(scope) = open_link(Box::new(link), env(&clock, &MemoryStore::default())).unwrap() else {
            panic!("not ready")
        };
        sent.locked().clear();
        (scope, sent, state, clock)
    }

    /// Both channels on at 1 V/div, the trigger on CH1 at 0.5 V.
    fn setup(rate: f64, sweep: Sweep) -> Setup {
        let channel = Channel {
            on: true,
            coupling: Coupling::DC,
            volts_per_div: 1.0,
            offset: -1.0,
            probe: 1.0,
            bandwidth_limit: false,
        };
        let condition = Condition { kind: Kind::Edge, slope: Slope::Rising, level: 0.5, holdoff: 100e-9 };
        Setup {
            channels: vec![channel; 2],
            time_per_div: 5000.0 / (10.0 * rate),
            sample_rate: rate,
            trigger_at: 0.15,
            peak_detect: false,
            trigger: Trigger { sweep, on: TriggerOn::Channel { channel: 0, condition } },
        }
    }

    /// How many of `cmd` were sent since the last look.
    fn count(sent: &Sent, cmd: super::super::Cmd) -> usize {
        let addr = cmd.addr.to_le_bytes();
        std::mem::take(&mut *sent.locked()).iter().filter(|(_, d)| d[..4] == addr).count()
    }

    #[test]
    fn opening_takes_the_kept_calibration() {
        let (clock, link, _) = scope(true);
        let store = MemoryStore::default();
        let zeros = Zeros { comp: [[2000; 10]; 2], ampl: [[150; 10]; 2] };
        store.files.locked().insert(cal::zeros_file("TEST0001"), serde_json::to_vec(&zeros).unwrap());
        let Opening::Ready(mut scope) = open_link(Box::new(link), env(&clock, &store)).unwrap() else { panic!() };
        assert_eq!((scope.identity().serial.as_str(), scope.identity().hardware.as_str()), ("TEST0001", "V5.0.1"));
        assert_eq!(scope.identity().firmware, "VDS1022_FPGAV5_gaoyun.bin");
        assert_eq!(scope.capabilities().record, 5100);
        assert!(scope.calibration().unwrap().own_values());
    }

    #[test]
    fn without_its_fpga_image_it_asks_for_it() {
        let (clock, link, _) = scope(false);
        let Opening::NeedsFirmware(request, resume) =
            open_link(Box::new(link), env(&clock, &MemoryStore::default())).unwrap()
        else {
            panic!("ready without firmware")
        };
        let image = firmware::image(5).unwrap();
        assert_eq!((request.name.as_str(), request.size), (image.name, image.size));
        assert_eq!((request.sha256.as_str(), request.url), (image.sha256(), image.url()));
        assert!(resume(vec![0; image.size]).is_err(), "a wrong image is refused before it is sent");
    }

    #[test]
    fn a_setup_comes_back_as_the_scope_takes_it() {
        let (mut scope, ..) = open();
        let mut want = setup(3e6, Sweep::Auto);
        (want.channels[1].volts_per_div, want.trigger_at) = (0.3, 1.4);
        let got = scope.apply(&want).unwrap();
        assert_eq!(got.sample_rate, 100e6 / 33.0);
        assert_eq!((got.channels[1].volts_per_div, got.trigger_at), (0.2, 1.0));
        want.channels.push(want.channels[0]);
        assert!(matches!(scope.apply(&want), Err(Error::Unsupported(_))));
        assert!(matches!(scope.start(Acquisition::Roll), Err(Error::Unsupported(_))));
    }

    #[test]
    fn a_setup_taken_while_capturing_is_sent_once() {
        let (mut scope, sent, ..) = open();
        scope.apply(&setup(1e6, Sweep::Auto)).unwrap();
        assert_eq!(count(&sent, SET_PHASEFINE), 0, "not before start");
        scope.start(Acquisition::Triggered).unwrap();
        assert_eq!(count(&sent, SET_PHASEFINE), 1);
        // A change of the acquisition after a change of the setup.
        scope.apply(&setup(1e3, Sweep::Auto)).unwrap();
        scope.start(Acquisition::Roll).unwrap();
        assert_eq!(count(&sent, SET_PHASEFINE), 1);
        scope.apply(&setup(500.0, Sweep::Auto)).unwrap();
        assert_eq!(count(&sent, SET_PHASEFINE), 0, "sent with the next poll");
        scope.poll(Duration::ZERO).unwrap();
        assert_eq!(count(&sent, SET_PHASEFINE), 1);
    }

    #[test]
    fn normal_mode_hands_out_triggered_captures() {
        let (mut scope, sent, state, _) = open();
        scope.apply(&setup(1e6, Sweep::Normal)).unwrap();
        scope.start(Acquisition::Triggered).unwrap();
        sent.locked().clear();
        state.locked().triggered = vec![0];
        assert_eq!(scope.poll(Duration::ZERO).unwrap(), Event::Idle);
        assert_eq!(count(&sent, GET_DATA), 0);
        let Event::Capture(c) = scope.poll(Duration::ZERO).unwrap() else { panic!("no capture") };
        assert_eq!((c.channels.len(), c.channels[0].as_ref().unwrap().len()), (2, ADC_SIZE));
        assert_eq!(c.trigger_at, 50.0 + 0.15 * 5000.0);
        assert_eq!(c.triggered, Some(vec![true, false]));
        assert!(c.frequency.iter().all(|f| f.is_some_and(|f| (f - 1000.0).abs() < 1e-9)), "{:?}", c.frequency);
        // 1 V a division, 25 steps, the centre line at -1 V.
        let s = c.channels[0].as_ref().unwrap();
        assert_eq!((s.volts_per_step, s.volts_at_zero), (0.04, -1.0));
        assert_eq!(s.volts(0), -1.0 + s.raw[0] as f64 * 0.04);
    }

    #[test]
    fn auto_mode_does_not_ask_whether_it_triggered() {
        let (mut scope, sent, ..) = open();
        scope.apply(&setup(1e6, Sweep::Auto)).unwrap();
        scope.start(Acquisition::Triggered).unwrap();
        sent.locked().clear();
        let Event::Capture(c) = scope.poll(Duration::ZERO).unwrap() else { panic!("no capture") };
        assert_eq!(c.triggered, None);
        assert_eq!(count(&sent, GET_TRIGGERED), 0);
    }

    #[test]
    fn a_forced_capture_is_asked_for_once_and_again_after_a_new_setup() {
        let (mut scope, sent, state, _) = open();
        scope.apply(&setup(1e6, Sweep::Normal)).unwrap();
        scope.start(Acquisition::Triggered).unwrap();
        sent.locked().clear();
        scope.force_trigger().unwrap();
        // The scope says it finished; the setup comes in between.
        scope.apply(&setup(2e6, Sweep::Normal)).unwrap();
        let Event::Capture(c) = scope.poll(Duration::ZERO).unwrap() else { panic!("no capture") };
        assert_eq!(c.triggered, Some(vec![false, false]));
        assert_eq!(count(&sent, SET_FORCETRG), 1);
        state.locked().triggered = vec![0];
        assert_eq!(scope.poll(Duration::ZERO).unwrap(), Event::Idle, "forced once only");
        assert_eq!(count(&sent, SET_FORCETRG), 0);
        // A force taken back before it was carried out is not sent with the next setup.
        scope.force_trigger().unwrap();
        scope.cancel_force();
        scope.apply(&setup(1e6, Sweep::Normal)).unwrap();
        state.locked().triggered = vec![0];
        assert_eq!(scope.poll(Duration::ZERO).unwrap(), Event::Idle);
        assert_eq!(count(&sent, SET_FORCETRG), 0);
    }

    #[test]
    fn the_external_trigger_counts_whatever_bit_it_sets() {
        let (mut scope, _, state, _) = open();
        let mut want = setup(1e6, Sweep::Normal);
        want.trigger.on = TriggerOn::External { slope: Slope::Rising, holdoff: 100e-9 };
        scope.apply(&want).unwrap();
        scope.start(Acquisition::Triggered).unwrap();
        state.locked().triggered = vec![4, 4];
        let Event::Capture(c) = scope.poll(Duration::ZERO).unwrap() else { panic!("no capture") };
        assert_eq!(c.triggered, Some(vec![true, true]));
    }

    #[test]
    fn a_grounded_channel_is_flat_at_zero_volts() {
        for how in [Acquisition::Triggered, Acquisition::Roll, Acquisition::Stream] {
            let (mut scope, _, _, clock) = open();
            let mut want = setup(if how == Acquisition::Roll { 50.0 } else { 10e3 }, Sweep::Auto);
            want.channels[0].coupling = Coupling::Ground;
            scope.apply(&want).unwrap();
            scope.start(how).unwrap();
            // A stream's first block only says where to go on from.
            let mut event = Event::Idle;
            for _ in 0..3 {
                clock.sleep(Duration::from_secs(1));
                event = scope.poll(Duration::ZERO).unwrap();
            }
            let (channels, frequency) = match event {
                Event::Capture(c) => (c.channels, c.frequency),
                Event::Chunk(c) => (c.channels, c.frequency),
                _ => panic!("nothing in {how:?}"),
            };
            let [ground, dc] = [0, 1].map(|c| channels[c].as_ref().unwrap());
            assert!(!ground.is_empty() && ground.len() == dc.len(), "{how:?}");
            assert!((0..ground.len()).all(|i| ground.volts(i) == 0.0), "{how:?}");
            assert!((0..dc.len()).any(|i| dc.volts(i) != 0.0), "{how:?}");
            assert_eq!(frequency[0], None, "{how:?}");
            assert!(frequency[1].is_some(), "{how:?}");
        }
    }

    #[test]
    fn roll_mode_hands_out_the_trace_since_the_start() {
        let (mut scope, _, _, clock) = open();
        scope.apply(&setup(50.0, Sweep::Auto)).unwrap();
        scope.start(Acquisition::Roll).unwrap();
        clock.sleep(Duration::from_secs(1));
        let Event::Chunk(c) = scope.poll(Duration::ZERO).unwrap() else { panic!("no chunk") };
        assert_eq!((c.len(), c.end), (50 - 8, 50));
        clock.sleep(Duration::from_secs(200));
        let Event::Chunk(c) = scope.poll(Duration::ZERO).unwrap() else { panic!("no chunk") };
        assert_eq!((c.len(), c.end), (ADC_SIZE - 3, 10_050));
    }

    #[test]
    fn a_stream_follows_on_without_its_unsettled_start() {
        let (mut scope, _, state, clock) = open();
        let rate = 10e3;
        scope.apply(&setup(rate, Sweep::Auto)).unwrap();
        scope.start(Acquisition::Stream).unwrap();
        let since = state.locked().since;
        let (mut all, mut end, mut first) = (Vec::new(), 0, None);
        for _ in 0..40 {
            clock.sleep(Duration::from_millis(50));
            let at = ((clock.passed() - since).as_secs_f64() * rate) as u64 + 10_000;
            let Event::Chunk(c) = scope.poll(Duration::ZERO).unwrap() else { panic!("no chunk") };
            assert_eq!(c.start(), end, "follows on");
            end = c.end;
            if !c.is_empty() && first.is_none() {
                first = Some(at - c.len() as u64);
            }
            all.extend(c.channels[0].as_ref().unwrap().raw.iter().map(|&x| x as i8));
        }
        let first = first.unwrap();
        let want: Vec<i8> = (first..first + all.len() as u64).map(signal).collect();
        assert_eq!(all, want);
        // The first block (at 50 ms) only says where to go on from; the unsettled
        // samples after it are left out.
        assert_eq!(first, 10_000 + 500 + stream::unsettled(rate) as u64);
    }

    #[test]
    fn the_multi_port_level_is_sent_when_it_changes() {
        let (mut scope, sent, ..) = open();
        let port = scope.multi_port().unwrap();
        port.output(PortOut::Level(true)).unwrap();
        port.output(PortOut::Level(true)).unwrap();
        assert_eq!(count(&sent, SET_MULTI), 1);
        port.output(PortOut::Trigger).unwrap();
        assert_eq!(count(&sent, SET_MULTI), 0, "with the next setup");
    }
}

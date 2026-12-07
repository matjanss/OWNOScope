//! Data blocks from a real scope, as test data: a triggered capture, roll mode and
//! streaming, with everything that went over USB on the way
//! (`tests/data/blocks.bin.gz`). The tests play them back through the driver.
//!
//! To record them anew, with the generator wired as in CLAUDE.md:
//! `OWNOSCOPE_RECORD=1 cargo test --release record_blocks -- --ignored`

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::settings::{Settings, TrigMode, nearest_tdiv};
use ownoscope_instruments::clock::Stepping;
use ownoscope_instruments::clock::{self, Clock};
use ownoscope_instruments::link::fake::{self, Exchange, Recorder, Replay, Tape};
use ownoscope_instruments::usb;

/// What the generator puts out while they are recorded.
const SIGNAL: [&str; 2] = ["square 1 1000", "square 2 250 duty=25"];

/// A file of `tests/data` at the workspace's root.
pub fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data").join(name)
}

/// Whether recordings are to be made: only when asked, so that `--ignored` alone
/// writes no test data.
pub fn recording_wanted() -> bool {
    std::env::var_os("OWNOSCOPE_RECORD").is_some()
}

/// The real scope, opened through a recorder from the start, with its FPGA loaded.
pub fn open_recorded(clock: Arc<dyn Clock>) -> (Vds1022, Arc<Mutex<Tape>>) {
    let found = find().expect("no scope on USB");
    let usb = usb::Link::open(found).expect("open the scope");
    let recorder = Recorder::new(Box::new(usb), clock.clone());
    let tape = recorder.tape.clone();
    let mut d = Vds1022::open_link(Box::new(recorder), Box::new(|_| {})).expect("the scope answers");
    d.set_clock(clock);
    d.read_flash().expect("flash");
    if !d.fpga_loaded().unwrap() {
        let image = firmware::image(d.dev.fpga_gen).unwrap();
        let request = crate::firmware::vds_request(image);
        let data = crate::firmware::load(&request, None).unwrap().expect("the FPGA image is not downloaded");
        d.upload_fpga(&firmware::Bitstream { name: image.name.into(), data }).unwrap();
    }
    (d, tape)
}

/// The same driver on a recording: opened the same way.
pub fn open_replayed(exchanges: Vec<Exchange>, clock: Arc<Stepping>) -> (Vds1022, Arc<Mutex<fake::Replayed>>) {
    let replay = Replay::new(exchanges, clock.clone(), 512);
    let state = replay.state.clone();
    let mut d = Vds1022::open_link(Box::new(replay), Box::new(|_| {})).unwrap();
    d.set_clock(clock);
    d.read_flash().unwrap();
    assert!(d.fpga_loaded().unwrap(), "the recording begins with the FPGA loaded");
    (d, state)
}

/// The scope's serial number taken out of the flash it sent, and the FPGA image out
/// of an upload: neither belongs in the repository.
pub fn anonymize(exchanges: &mut [Exchange]) {
    let flash = packet_of(READ_FLASH, 1);
    let mut after_flash = false;
    for e in exchanges.iter_mut() {
        match e {
            Exchange::Write(_, d) => after_flash = *d == flash,
            Exchange::Read(_, Ok(d)) if after_flash && d.len() == FLASH_SIZE => {
                let mut pos = 207;
                read_cstr(d, &mut pos);
                let start = pos;
                read_cstr(d, &mut pos);
                for (i, b) in d[start..pos - 1].iter_mut().enumerate() {
                    *b = b"TEST000000000000000000"[i.min(20)];
                }
                after_flash = false;
            }
            _ => after_flash = false,
        }
    }
    // An upload would be the image itself.
    let load = LOAD_FPGA.addr.to_le_bytes();
    assert!(
        !exchanges.iter().any(|e| matches!(e, Exchange::Write(_, d) if d.len() == 9 && d[..4] == load)),
        "the FPGA was loaded while recording: record again with it loaded"
    );
}

fn packet_of(cmd: Cmd, value: u32) -> Vec<u8> {
    Vds1022::packet(cmd, value)
}

/// What the recording does, on the real scope or played back.
fn steps(d: &mut Vds1022) -> Captured {
    let clock = d.clock().clone();
    // A triggered capture in Normal mode.
    let mut s = Settings { tdiv_idx: nearest_tdiv(200e-6), ..Settings::default() };
    s.trigger.mode = TrigMode::Normal;
    s.ch[1].offset_div = -1.0;
    crate::setup::configure(d, &s).unwrap();
    let mut polls = 0;
    while !d.capture_ready().unwrap() {
        polls += 1;
        assert!(polls < 200, "no trigger");
        clock.sleep(Duration::from_millis(10));
    }
    let triggered = d.get_data([true, true]).unwrap().expect("a capture");

    // Roll mode, a second and a half after the settings.
    let s = Settings { tdiv_idx: nearest_tdiv(1.0), ..Settings::default() };
    crate::setup::configure(d, &s).unwrap();
    clock.sleep(Duration::from_millis(1500));
    let roll = d.get_data([true, true]).unwrap().expect("roll mode always answers");

    // Streaming at 5 ms/div: two blocks a little apart.
    let s = Settings { tdiv_idx: nearest_tdiv(5e-3), ..Settings::default() };
    crate::setup::configure_stream(d, &s, false).unwrap();
    clock.sleep(Duration::from_millis(200));
    let mut streamed = Vec::new();
    for _ in 0..2 {
        let at = clock.now();
        let blocks = d.get_data([true, true]).unwrap().expect("streaming always answers");
        streamed.push((at, blocks));
        clock.sleep(Duration::from_millis(10));
    }
    Captured { triggered, roll, streamed }
}

struct Captured {
    triggered: [Option<Block>; 2],
    roll: [Option<Block>; 2],
    streamed: Vec<(std::time::Instant, [Option<Block>; 2])>,
}

#[test]
#[ignore]
fn record_blocks() {
    if !recording_wanted() {
        eprintln!("set OWNOSCOPE_RECORD=1 to record from the scope");
        return;
    }
    let port = ownoscope_instruments::generators::siggen::find_port().unwrap();
    let mut generator = ownoscope_instruments::generators::siggen::Generator::open(&port).unwrap();
    for c in ["off", "clear"].iter().chain(&SIGNAL) {
        generator.command(c).unwrap();
    }
    let clock = clock::system();
    // Once to load the FPGA if it has to be, so that no upload is recorded.
    drop(open_recorded(clock.clone()));
    let (mut d, tape) = open_recorded(clock);
    steps(&mut d);
    drop(d);
    let mut exchanges = std::mem::take(&mut tape.lock().unwrap().exchanges);
    anonymize(&mut exchanges);
    let header = format!("blocks; generator: {}", SIGNAL.join("; "));
    fake::save(&data("blocks.bin.gz"), &header, &exchanges).unwrap();
}

fn replayed() -> Captured {
    let (header, exchanges) = fake::load(&data("blocks.bin.gz")).unwrap();
    assert!(header.starts_with("blocks"), "{header}");
    let clock = Stepping::new(0.0);
    let (mut d, state) = open_replayed(exchanges, clock);
    let got = steps(&mut d);
    let state = state.lock().unwrap();
    assert!(state.diverged.is_none(), "{:?}", state.diverged);
    got
}

/// How many times the samples rise through the middle between their extremes.
fn rises(d: &[i8]) -> usize {
    let (lo, hi) = (*d.iter().min().unwrap() as i32, *d.iter().max().unwrap() as i32);
    let mid = (lo + hi) / 2;
    d.windows(2).filter(|w| (w[0] as i32) < mid && w[1] as i32 >= mid).count()
}

#[test]
fn a_triggered_capture_from_the_scope() {
    let got = replayed();
    let [Some(a), Some(b)] = &got.triggered else { panic!("two channels") };
    assert_eq!((a.samples.len(), b.samples.len()), (ADC_SIZE, ADC_SIZE));
    // 2 ms of 1 kHz and 250 Hz squares, 3.3 V at 1 V/div: about 3.3 divisions.
    let swing = |d: &[i8]| *d.iter().max().unwrap() as i32 - *d.iter().min().unwrap() as i32;
    assert!((70..95).contains(&swing(&a.samples)), "{}", swing(&a.samples));
    assert!((2..=3).contains(&rises(&a.samples[ADC_LEAD..ADC_LEAD + SAMPLES])));
    // The counter has nothing yet in the first capture after the settings.
    assert!(a.freq.is_none_or(|f| (f - 1000.0).abs() < 5.0), "{:?}", a.freq);
    // The trigger is where the settings put it: CH1 rises there.
    let at = ADC_LEAD + (SAMPLES as f64 * 0.15) as usize;
    let near = &a.samples[at - 40..at + 40];
    assert!(near[..20].iter().all(|&x| x < 20) && near[60..].iter().all(|&x| x > 40), "{near:?}");
}

#[test]
fn roll_mode_and_streamed_blocks_from_the_scope() {
    let got = replayed();
    let [Some(a), Some(_)] = &got.roll else { panic!("two channels") };
    assert_eq!(a.samples.len(), ADC_SIZE);
    // At 50 S/s a 1 kHz square is sampled anywhere in its period: both levels show.
    let (lo, hi) = (*a.samples[ROLL_JUNK..].iter().min().unwrap(), *a.samples[ROLL_JUNK..].iter().max().unwrap());
    assert!(hi as i32 - lo as i32 > 60, "{lo} {hi}");

    // The second streamed block joins the first.
    let rate = Settings { tdiv_idx: nearest_tdiv(5e-3), ..Settings::default() }.sample_rate();
    let mut joiner = stream::Stitcher::new(rate);
    let start = got.streamed[0].0;
    let mut pieces = Vec::new();
    for (at, blocks) in &got.streamed {
        let cursor = blocks[0].as_ref().unwrap().cursor;
        let samples = blocks.each_ref().map(|b| b.as_ref().map(|b| &b.samples[..]));
        pieces.push(joiner.push(cursor, samples, at.duration_since(start).as_secs_f64()));
    }
    assert!(pieces[0].is_none());
    let p = pieces[1].expect("joined");
    // 10 ms and the fetching at 100 kS/s.
    assert!(!p.gap && p.lost == 0 && (1000..4000).contains(&p.new), "{p:?}");
}

/// The recording played back through the `Scope` interface, set up as `steps` does.
#[test]
fn the_recorded_blocks_through_the_scope_interface() {
    use crate::setup::{acquisition, setup, streaming};
    use ownoscope_instruments::driver::{Env, MemoryStore, Opening};
    use ownoscope_instruments::scope::{Acquisition, Event, Scope};

    let direct = replayed();
    let (_, exchanges) = fake::load(&data("blocks.bin.gz")).unwrap();
    let total = exchanges.len();
    let clock = Stepping::new(0.0);
    let replay = Replay::new(exchanges, clock.clone(), 512);
    let state = replay.state.clone();
    let env = Env { log: Box::new(|_| {}), store: Box::new(MemoryStore::default()), clock: clock.clone() };
    let Opening::Ready(mut scope) = device::open_link(Box::new(replay), env).unwrap() else { panic!("not ready") };
    let poll = |scope: &mut Box<dyn Scope>| scope.poll(Duration::ZERO).unwrap();

    // A triggered capture in Normal mode: the same samples as the driver's own.
    let mut s = Settings { tdiv_idx: nearest_tdiv(200e-6), ..Settings::default() };
    s.trigger.mode = TrigMode::Normal;
    s.ch[1].offset_div = -1.0;
    scope.apply(&setup(&s)).unwrap();
    scope.start(acquisition(&s)).unwrap();
    let capture = loop {
        match poll(&mut scope) {
            Event::Capture(c) => break c,
            Event::Idle => clock.sleep(Duration::from_millis(10)),
            other => panic!("{other:?}"),
        }
    };
    for c in 0..2 {
        let want: Vec<i16> = direct.triggered[c].as_ref().unwrap().samples.iter().map(|&x| x as i16).collect();
        let got = capture.channels[c].as_ref().unwrap();
        assert_eq!(got.raw, want);
        // In volts as the program has them.
        for i in [0, 2500, 5099] {
            assert!((got.volts(i) - s.ch[c].volts(want[i] as f64)).abs() < 1e-12);
        }
    }
    assert_eq!(capture.trigger_at, trigger_place(s.hpos));
    assert_eq!(capture.triggered, Some(vec![true, false]));

    // Roll mode, a second and a half after the settings: the trace since then.
    let s = Settings { tdiv_idx: nearest_tdiv(1.0), ..Settings::default() };
    scope.apply(&setup(&s)).unwrap();
    scope.start(Acquisition::Roll).unwrap();
    clock.sleep(Duration::from_millis(1500));
    let Event::Chunk(roll) = poll(&mut scope) else { panic!("no chunk") };
    let rate = s.sample_rate();
    assert_eq!(roll.len(), roll_fresh((1.5 * rate) as u64));
    let block = &direct.roll[0].as_ref().unwrap().samples;
    let want: Vec<i16> = block[block.len() - roll.len()..].iter().map(|&x| x as i16).collect();
    assert_eq!(roll.channels[0].as_ref().unwrap().raw, want);

    // Streaming at 5 ms/div: the first block says where to go on from, and what the
    // second adds is all older than the settings or unwritten.
    let s = Settings { tdiv_idx: nearest_tdiv(5e-3), ..Settings::default() };
    scope.apply(&streaming(&s, false)).unwrap();
    scope.start(Acquisition::Stream).unwrap();
    clock.sleep(Duration::from_millis(200));
    for _ in 0..2 {
        let Event::Chunk(c) = poll(&mut scope) else { panic!("no chunk") };
        assert!(c.is_empty() && c.end == 0, "{} {}", c.len(), c.end);
        assert_eq!(c.frequency.len(), 2);
        clock.sleep(Duration::from_millis(10));
    }
    drop(scope);
    let state = state.lock().unwrap();
    assert!(state.diverged.is_none(), "{:?}", state.diverged);
    assert_eq!(state.used, total, "played back to the end");
}

/// The real scope through `Scope`, with the generator wired up: a triggered capture,
/// a forced one, roll mode and a stream. `OWNOSCOPE_LIVE=1 cargo test --release
/// scope_interface_on_the_scope -- --ignored`
#[test]
#[ignore]
fn the_scope_interface_on_the_scope() {
    use crate::setup::{setup, streaming};
    use ownoscope_instruments::driver::{Driver, Env, MemoryStore, Opening, Scan, UsbDevice};
    use ownoscope_instruments::owon_vds::device::OwonVdsDriver;
    use ownoscope_instruments::scope::{Acquisition, Event, Scope};

    if std::env::var_os("OWNOSCOPE_LIVE").is_none() {
        eprintln!("set OWNOSCOPE_LIVE=1 to use the scope");
        return;
    }
    let mut generator = ownoscope_instruments::generators::siggen::Generator::open(
        &ownoscope_instruments::generators::siggen::find_port().unwrap(),
    )
    .unwrap();
    for c in ["off", "clear"].iter().chain(&SIGNAL) {
        generator.command(c).unwrap();
    }
    let clock = clock::system();
    let device = UsbDevice { vendor: VID, product: PID, serial: None, found: find() };
    let candidate = OwonVdsDriver.scan(&Scan { usb: vec![device], ..Scan::default() }).remove(0);
    assert!(candidate.connection.starts_with("owon-vds:usb"));
    let env = Env { log: Box::new(|_| {}), store: Box::new(MemoryStore::default()), clock: clock.clone() };
    let mut scope = match OwonVdsDriver.open(candidate, env).unwrap() {
        Opening::Ready(scope) => scope,
        Opening::NeedsFirmware(request, resume) => {
            let data = crate::firmware::load(&request, None).unwrap().expect("the FPGA image is not downloaded");
            let Opening::Ready(scope) = resume(data).unwrap() else { panic!("not ready") };
            scope
        }
        other => panic!("{other:?}"),
    };
    let next = |scope: &mut Box<dyn Scope>| {
        for _ in 0..300 {
            match scope.poll(Duration::ZERO).unwrap() {
                Event::Idle => clock.sleep(Duration::from_millis(10)),
                event => return Some(event),
            }
        }
        None
    };

    // Normal mode, CH1's 1 kHz square: its rising edge at the trigger's place.
    let mut s = Settings { tdiv_idx: nearest_tdiv(200e-6), ..Settings::default() };
    s.trigger.mode = TrigMode::Normal;
    s.ch[1].offset_div = -1.0;
    scope.apply(&setup(&s)).unwrap();
    scope.start(Acquisition::Triggered).unwrap();
    let Some(Event::Capture(c)) = next(&mut scope) else { panic!("no capture") };
    assert_eq!(c.triggered, Some(vec![true, false]));
    let raw: Vec<i8> = c.channels[0].as_ref().unwrap().raw.iter().map(|&x| x as i8).collect();
    assert!((2..=3).contains(&rises(&raw[ADC_LEAD..ADC_LEAD + SAMPLES])));
    let at = c.trigger_at as usize;
    assert!(raw[at - 40..at - 20].iter().all(|&x| x < 20) && raw[at + 20..at + 40].iter().all(|&x| x > 40));

    // Far above the signal, nothing triggers until forced.
    s.trigger.level = 30.0;
    scope.apply(&setup(&s)).unwrap();
    for _ in 0..20 {
        assert_eq!(scope.poll(Duration::ZERO).unwrap(), Event::Idle);
        clock.sleep(Duration::from_millis(10));
    }
    scope.force_trigger().unwrap();
    let Some(Event::Capture(c)) = next(&mut scope) else { panic!("no forced capture") };
    assert_eq!(c.triggered, Some(vec![false, false]));

    // Roll mode at 500 S/s, on a 7 Hz square (1 kHz would alias to a level): the trace
    // since the start, ten periods of it.
    generator.command("square 1 7").unwrap();
    let s = Settings { tdiv_idx: nearest_tdiv(1.0), ..Settings::default() };
    scope.apply(&setup(&s)).unwrap();
    scope.start(Acquisition::Roll).unwrap();
    clock.sleep(Duration::from_millis(1500));
    let Some(Event::Chunk(roll)) = next(&mut scope) else { panic!("no chunk") };
    // 500 S/s: the samples counted before the fetch less the lag; the fetch takes a little.
    let (len, end) = (roll.len() as u64, roll.end);
    assert!((745..=790).contains(&end) && len + ROLL_LAG <= end && end - len - ROLL_LAG < 30, "{len} {end}");
    let raw = &roll.channels[0].as_ref().unwrap().raw;
    let raw: Vec<i8> = raw.iter().map(|&x| x as i8).collect();
    assert!((9..=11).contains(&rises(&raw)), "{}", rises(&raw));
    generator.command(SIGNAL[0]).unwrap();

    // A stream at 100 kS/s for half a second: every sample, joined.
    let s = Settings { tdiv_idx: nearest_tdiv(5e-3), ..Settings::default() };
    scope.apply(&streaming(&s, false)).unwrap();
    scope.start(Acquisition::Stream).unwrap();
    let start = clock.now();
    let (mut end, mut joined) = (0, Vec::new());
    while clock.since(start) < Duration::from_millis(500) {
        if let Event::Chunk(c) = scope.poll(Duration::ZERO).unwrap() {
            assert_eq!(c.start(), end, "a gap");
            end = c.end;
            joined.extend(c.channels[0].as_ref().unwrap().raw.iter().map(|&x| x as i8));
        }
        clock.sleep(Duration::from_millis(5));
    }
    let seconds = joined.len() as f64 / s.sample_rate();
    assert!(seconds > 0.35, "{seconds}");
    // 1 kHz: a rise a millisecond.
    assert!((rises(&joined) as f64 - seconds * 1000.0).abs() <= 2.0, "{} in {seconds} s", rises(&joined));
}

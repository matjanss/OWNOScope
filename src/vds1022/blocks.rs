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

pub fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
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
        let image = crate::firmware::load(d.dev.fpga_gen, None).unwrap().expect("the FPGA image is not downloaded");
        d.upload_fpga(&image).unwrap();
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
    let port = crate::generator::find_port().unwrap();
    let mut generator = crate::generator::Generator::open(&port).unwrap();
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

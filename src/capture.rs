//! `--capture`: captures taken without the window, for scripts. The captures go to a
//! file, their readings to standard output, and what happens to standard error.

use crate::settings::MAX_CHANNELS;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::acquisition::Corrections;
use crate::acquisition::{Frame, clock_text};
use crate::analysis::{self, Analysis};
use crate::export;
use crate::headless::Session;
use crate::measure::{DelaySettings, Metric};
use crate::settings::{Chan, MathOp, Settings, SourcePref, TrigMode, fmt_si};
use crate::stream;

/// How long to wait for the next capture unless told otherwise.
const TIMEOUT: f64 = 15.0;
const MOST: usize = 100_000;

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub struct Options {
    pub file: PathBuf,
    pub setup: Option<PathBuf>,
    pub auto_set: bool,
    pub count: usize,
    pub json: bool,
    pub demo: bool,
    /// A scope by its address, as typed in the window's source picker.
    pub source: Option<String>,
    /// Seconds to wait for each capture.
    pub timeout: f64,
}

impl Options {
    /// From the arguments after the program's name.
    pub fn parse(args: &[String]) -> Result<Options, String> {
        let mut o = Options {
            file: PathBuf::new(),
            setup: None,
            auto_set: false,
            count: 1,
            json: false,
            demo: false,
            source: None,
            timeout: TIMEOUT,
        };
        let mut rest = args.iter();
        while let Some(a) = rest.next() {
            let mut value = || rest.next().filter(|v| !v.starts_with("--")).ok_or_else(|| format!("{a} needs a value"));
            match a.as_str() {
                "--capture" => o.file = value()?.into(),
                "--setup" => o.setup = Some(value()?.into()),
                "--autoset" => o.auto_set = true,
                "--count" => {
                    o.count = value()?
                        .parse()
                        .ok()
                        .filter(|n| (1..=MOST).contains(n))
                        .ok_or_else(|| format!("--count takes a number from 1 to {MOST}"))?;
                }
                "--timeout" => {
                    o.timeout = value()?
                        .parse()
                        .ok()
                        .filter(|t: &f64| t.is_finite() && *t > 0.0)
                        .ok_or("--timeout takes a number of seconds")?;
                }
                "--json" => o.json = true,
                "--demo" => o.demo = true,
                "--source" => o.source = Some(value()?.clone()),
                other => return Err(format!("--capture does not take {other:?}")),
            }
        }
        if o.file.as_os_str().is_empty() {
            return Err("--capture needs a file name".into());
        }
        Ok(o)
    }
}

/// What `--record` is asked to do.
#[derive(Debug, PartialEq)]
pub struct Record {
    pub file: PathBuf,
    pub setup: Option<PathBuf>,
    pub seconds: f64,
    pub demo: bool,
}

impl Record {
    pub fn parse(args: &[String]) -> Result<Record, String> {
        let mut o = Record { file: PathBuf::new(), setup: None, seconds: 0.0, demo: false };
        let mut rest = args.iter();
        while let Some(a) = rest.next() {
            let mut value = || rest.next().filter(|v| !v.starts_with("--")).ok_or_else(|| format!("{a} needs a value"));
            match a.as_str() {
                "--record" => o.file = value()?.into(),
                "--setup" => o.setup = Some(value()?.into()),
                "--seconds" => {
                    o.seconds = value()?
                        .parse()
                        .ok()
                        .filter(|t: &f64| t.is_finite() && *t > 0.0)
                        .ok_or("--seconds takes a number of seconds")?;
                }
                "--demo" => o.demo = true,
                other => return Err(format!("--record does not take {other:?}")),
            }
        }
        if o.file.as_os_str().is_empty() || o.seconds == 0.0 {
            return Err("--record needs a file name and --seconds".into());
        }
        Ok(o)
    }
}

/// Record every sample with the settings given, at their timebase.
pub fn record(o: &Record, from: Settings) -> Result<String, String> {
    let mut s = from;
    s.source = if o.demo { SourcePref::Demo } else { SourcePref::Scope };
    s.running = true;
    s.sanitize();
    if s.sample_rate() > stream::MOST_RATE {
        return Err("recording needs 5 ms/div or slower: give a setup with such a timebase".into());
    }
    Session::start(s).record(&s, o.file.clone(), o.seconds)
}

/// What `--log-decoded` is asked to do.
#[derive(Debug, PartialEq)]
pub struct LogDecoded {
    pub file: PathBuf,
    pub setup: Option<PathBuf>,
    /// 0 for CH1, 1 for CH2.
    pub log: crate::declog::Setup,
    /// Zero: until interrupted.
    pub seconds: f64,
    pub demo: bool,
}

impl LogDecoded {
    pub fn parse(args: &[String]) -> Result<LogDecoded, String> {
        use crate::decode::Parity;
        use crate::decode::stack::ReadAs;
        let mut o = LogDecoded {
            file: PathBuf::new(),
            setup: None,
            log: crate::declog::Setup::default(),
            seconds: 0.0,
            demo: false,
        };
        let mut rest = args.iter();
        while let Some(a) = rest.next() {
            let mut value = || rest.next().filter(|v| !v.starts_with("--")).ok_or_else(|| format!("{a} needs a value"));
            let number = |v: &str, what: &str| v.parse::<u32>().map_err(|_| format!("{a} takes {what}"));
            match a.as_str() {
                "--log-decoded" => o.file = value()?.into(),
                "--setup" => o.setup = Some(value()?.into()),
                "--seconds" => {
                    o.seconds = value()?
                        .parse()
                        .ok()
                        .filter(|t: &f64| t.is_finite() && *t > 0.0)
                        .ok_or("--seconds takes a number of seconds")?;
                }
                "--channel" => {
                    let n = value()?.parse::<usize>().ok().filter(|n| (1..=MAX_CHANNELS).contains(n));
                    o.log.channel = Chan::of(n.ok_or("--channel takes 1 to 4")? - 1);
                }
                "--baud" => o.log.uart.baud = number(value()?, "a bit rate")?.max(1),
                "--data-bits" => {
                    o.log.uart.data_bits = number(value()?, "5 to 9")?.clamp(5, 9) as u8;
                }
                "--stop-bits" => {
                    o.log.uart.stop_bits = number(value()?, "1 or 2")?.clamp(1, 2) as u8;
                }
                "--parity" => {
                    o.log.uart.parity = match value()?.as_str() {
                        "none" => Parity::None,
                        "even" => Parity::Even,
                        "odd" => Parity::Odd,
                        _ => return Err("--parity takes none, even or odd".into()),
                    }
                }
                "--inverted" => o.log.uart.inverted = true,
                "--read-as" => {
                    let kind = match value()?.to_ascii_lowercase().as_str() {
                        "bytes" => ReadAs::Bytes,
                        "nmea" => ReadAs::Nmea,
                        "at" => ReadAs::At,
                        "midi" => ReadAs::Midi,
                        "modbus-rtu" => ReadAs::ModbusRtu,
                        "modbus-ascii" => ReadAs::ModbusAscii,
                        _ => return Err("--read-as takes bytes, nmea, at, midi, modbus-rtu or modbus-ascii".into()),
                    };
                    o.log.uart.read_as(kind);
                }
                "--format" => {
                    o.log.format =
                        crate::declog::Format::named(value()?).ok_or("--format takes csv, text, raw or json")?;
                }
                "--demo" => o.demo = true,
                other => return Err(format!("--log-decoded does not take {other:?}")),
            }
        }
        if o.file.as_os_str().is_empty() {
            return Err("--log-decoded needs a file name".into());
        }
        Ok(o)
    }
}

/// Follow a serial line and write its messages to the file, for `seconds` or until
/// interrupted (what was written by then stays: the file is flushed every quarter second).
pub fn log_decoded(o: &LogDecoded, from: Settings) -> Result<String, String> {
    let mut s = from;
    s.source = if o.demo { SourcePref::Demo } else { SourcePref::Scope };
    s.running = true;
    // The channel read, whatever the setup has on.
    s.ch[o.log.channel].on = true;
    s.sanitize();
    let log = crate::declog::DecodedLog::start(o.log, Some(o.file.clone()))?;
    if !log.follows(s.sample_rate()) {
        return Err(format!(
            "{} baud cannot be read at {} S/s: it takes 4 samples a bit, and reading without gaps stops at 100 kS/s",
            o.log.uart.baud,
            s.sample_rate()
        ));
    }
    let session = Session::start(s);
    session.next(&s, 0, Duration::from_secs(15))?.ok_or("no capture arrived")?;
    session.core.send(crate::acquisition::Command::DecodedLog(crate::acquisition::api::DecodedLogCommand::Start(
        Box::new(log),
    )));
    let began = Instant::now();
    let mut told = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(50));
        if let Some(log) = session.core.declog().read().as_ref() {
            if !log.running {
                return Err(log.note.clone());
            }
            if told.elapsed() >= Duration::from_secs(10) {
                told = Instant::now();
                let note = if log.note.is_empty() { String::new() } else { format!(" ({})", log.note) };
                eprintln!("{} s, {} written{note}", log.elapsed().round(), log.count());
            }
        }
        if o.seconds > 0.0 && began.elapsed().as_secs_f64() >= o.seconds {
            break;
        }
    }
    session.core.send(crate::acquisition::Command::DecodedLog(crate::acquisition::api::DecodedLogCommand::Stop));
    std::thread::sleep(Duration::from_millis(100));
    let log = session.core.declog().read();
    let log = log.as_ref().ok_or("no log")?;
    Ok(format!("{} written to {}", log.count(), o.file.display()))
}

/// Take the captures, write the file and return what goes to standard output.
/// `from` are the settings of the setup, `metrics` the readings chosen in it.
pub fn run(
    o: &Options,
    from: Settings,
    metrics: &[Metric],
    delay: DelaySettings,
    corrections: &Corrections,
) -> Result<String, String> {
    let mut s = from;
    s.source = if o.demo { SourcePref::Demo } else { SourcePref::Scope };
    if let Some(wanted) = &o.source {
        let typed = crate::devices::typed(wanted)?;
        s.source = SourcePref::parse(&typed).ok_or_else(|| format!("{wanted}: not a source"))?;
    }
    s.running = true;
    // A single shot would stop after the first.
    if s.trigger.mode == TrigMode::Single && o.count > 1 {
        s.trigger.mode = TrigMode::Normal;
    }
    s.sanitize();
    let session = Session::start(s);
    if o.auto_set {
        let (found, text) = session.auto_set(s, &|_| {})?;
        eprintln!("{text}");
        s = found;
        s.running = true;
    }
    session.correct(corrections);
    let frames = collect(&session, s, o.count, Duration::from_secs_f64(o.timeout))?;
    // One capture as "Save CSV" writes it; more as a series of whole records.
    let text = match frames.as_slice() {
        [one] => export::to_csv(one, &one.settings),
        many => export::to_series(many.iter().map(|f| &**f)),
    };
    std::fs::write(&o.file, text).map_err(|e| format!("{}: {e}", o.file.display()))?;
    eprintln!("{} capture{} written to {}", frames.len(), if frames.len() == 1 { "" } else { "s" }, o.file.display());
    let analyses: Vec<Analysis> = frames
        .iter()
        .map(|f| analysis::analyze(f, f.settings.t_left(), f.settings.t_right(), &delay, MathOp::Off))
        .collect();
    Ok(if o.json { as_json(&frames, &analyses, metrics) } else { as_text(&frames, &analyses, metrics) })
}

/// `count` captures in a row with these settings.
fn collect(session: &Session, s: Settings, count: usize, timeout: Duration) -> Result<Vec<Arc<Frame>>, String> {
    // With averaging, the first captures hold only part of the average.
    let skip = s.averaged() as usize - 1;
    session.core.send(crate::acquisition::Command::KeepRecent(count + skip + 16));
    // Only captures made from here on count. The first one also tells of errors.
    let first = session.seq();
    session.push(s);
    let mut s = s;
    // A scope that keeps its probe factors itself (the Siglent's) answers with its own:
    // take them over, as the window does, and ask again.
    let started = Instant::now();
    let probes = loop {
        session.trouble()?;
        if let Some(f) = session.latest().filter(|f| f.seq > first) {
            break Some(f.settings.ch.map(|c| c.probe));
        }
        if started.elapsed() > timeout {
            break None;
        }
        std::thread::sleep(Duration::from_millis(3));
    };
    if let Some(probes) = probes {
        for (ch, p) in s.ch.iter_mut().zip(probes) {
            ch.probe = p;
        }
        session.push(s);
    }
    session.next(&s, first, timeout)?.ok_or_else(|| waiting_failed(&s, 0, count))?;
    let s = session.on_scope(&s);
    let mut progress = (0, Instant::now());
    loop {
        let all = session.core.recent().read().newer_than(first);
        let mut own: Vec<Arc<Frame>> = all.into_iter().filter(|f| f.settings == s).collect();
        if own.len() >= count + skip {
            own.drain(..skip);
            own.truncate(count);
            return Ok(own);
        }
        if own.len() > progress.0 {
            progress = (own.len(), Instant::now());
        } else if progress.1.elapsed() > timeout {
            return Err(waiting_failed(&s, own.len().saturating_sub(skip), count));
        }
        // An error such as the scope being unplugged.
        session.next(&s, session.seq(), Duration::from_millis(20))?;
    }
}

fn waiting_failed(s: &Settings, got: usize, count: usize) -> String {
    let why = if s.trigger.mode == TrigMode::Auto { "" } else { "; does the signal reach the trigger?" };
    format!("{got} of {count} captures arrived{why}")
}

fn as_text(frames: &[Arc<Frame>], analyses: &[Analysis], metrics: &[Metric]) -> String {
    let mut out = String::new();
    for (n, (f, a)) in frames.iter().zip(analyses).enumerate() {
        let triggered = if f.triggered { "triggered" } else { "not triggered" };
        out.push_str(&format!("capture {} at {} UTC, {triggered}\n", n + 1, clock_text(f.time)));
        for c in 0..MAX_CHANNELS {
            let Some(m) = a.meas[c] else { continue };
            let unit = f.settings.ch[c].unit();
            let readings: Vec<String> = metrics
                .iter()
                .filter_map(|r| r.value(&m).map(|v| format!("{} {}", r.label(), r.format_in(v, unit))))
                .collect();
            let over = if a.clipped[c] { "  OVERLOAD" } else { "" };
            out.push_str(&format!("  {}: {}{over}\n", f.settings.channel_label(c), readings.join(", ")));
        }
        if let Some(d) = a.delay {
            out.push_str(&format!("  delay: {}\n", fmt_si(d.delay(), "s")));
        }
    }
    out
}

/// Values in volts, amps, seconds and hertz; ratios such as the duty cycle from 0 to
/// 1, the phase in degrees. A reading a capture lacks is null.
fn as_json(frames: &[Arc<Frame>], analyses: &[Analysis], metrics: &[Metric]) -> String {
    let captures: Vec<Value> = frames
        .iter()
        .zip(analyses)
        .map(|(f, a)| {
            let channels: Vec<Value> = (0..MAX_CHANNELS)
                .filter_map(|c| {
                    let m = a.meas[c]?;
                    let readings: serde_json::Map<String, Value> =
                        metrics.iter().map(|r| (format!("{r:?}"), json!(r.value(&m)))).collect();
                    Some(json!({
                        "channel": c + 1,
                        "name": f.settings.ch[c].name,
                        "unit": f.settings.ch[c].unit(),
                        "overload": a.clipped[c],
                        "readings": readings,
                    }))
                })
                .collect();
            json!({
                "unix_s": f.time,
                "triggered": f.triggered,
                "sample_interval_s": f.dt,
                "channels": channels,
                "delay_s": a.delay.map(|d| d.delay()),
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({ "captures": captures })).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Options, String> {
        Options::parse(&line.split(' ').map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn the_command_line_is_read() {
        let o = parse("--capture a.csv --setup s.json --autoset --count 5 --json --timeout 2.5").unwrap();
        assert!(o.auto_set && o.json && !o.demo);
        assert_eq!((o.count, o.timeout, o.setup), (5, 2.5, Some("s.json".into())));
        assert_eq!(parse("--demo --capture a.csv").unwrap().count, 1);
        for bad in
            ["--capture", "--demo", "--capture a.csv --count 0", "--capture a.csv --count x", "--capture a --open b"]
        {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn captures_of_the_demo_signal_are_written_and_read_out() {
        let file = std::env::temp_dir().join(format!("ownoscope-capture-{}.csv", std::process::id()));
        let mut o = parse("--capture x --demo --count 3 --json").unwrap();
        o.file = file.clone();
        let metrics = [Metric::Frequency, Metric::Vpp, Metric::Overshoot];
        let s = Settings { average: 4, ..Settings::default() };
        let out = run(&o, s, &metrics, DelaySettings::default(), &Default::default()).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        let captures = v["captures"].as_array().unwrap();
        assert_eq!(captures.len(), 3);
        let freq = captures[2]["channels"][0]["readings"]["Frequency"].as_f64().unwrap();
        assert!((freq - 1000.0).abs() < 5.0);
        let back = export::from_series(&std::fs::read_to_string(&file).unwrap(), s).unwrap();
        assert_eq!(back.len(), 3);
        // Text, auto set, and one capture.
        (o.json, o.count, o.auto_set) = (false, 1, true);
        let out = run(&o, s, &metrics, DelaySettings::default(), &Default::default()).unwrap();
        assert!(out.starts_with("capture 1 at ") && out.contains("CH1: Frequency 1.000 kHz"), "{out}");
        assert_eq!(export::from_series(&std::fs::read_to_string(&file).unwrap(), s).unwrap().len(), 1);
        let _ = std::fs::remove_file(file);
    }
}

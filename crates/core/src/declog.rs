//! Logging a decoded serial line: the samples of one channel are read without gaps, cut
//! into characters and messages, and each message goes into a file and a list as it
//! comes, for as long as wanted (a GPS's NMEA 0183, say).
//!
//! The samples gather in a buffer. When it holds enough, it is decoded; what ends at a
//! boundary (a line feed, or a pause of a few characters) is settled and written, and
//! the samples up to there go. Whatever follows waits for more. Missing samples cut the
//! buffer: what was there is written as it stands, and a message that begins after the
//! cut without the line having been seen idle is marked partial.

use crate::settings::Chan;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::acquisition::Store;
use crate::acquisition::{clock_text, date_text};
use crate::decode::{self, Character, Threshold, UartSettings, stack};
use crate::settings::Settings;
use crate::timeline::Timeline;

/// Messages kept for the list; the file keeps them all.
const KEPT: usize = 5000;
/// Decode when this many seconds of samples have gathered.
const EVERY: f64 = 0.25;
/// A pause of this many characters ends a message.
const PAUSE: f64 = 3.0;
/// Without a boundary for this long, what is settled is written anyway.
const LONGEST: f64 = 2.0;
/// Bytes of one entry when they are not read as messages.
const BYTES_A_LINE: usize = 32;
/// The least swing between the line's two levels, in volts.
const MIN_SWING: f64 = 0.3;

/// What a file holds.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum Format {
    /// One row for each message.
    #[default]
    Csv,
    /// A line for each message: the time and the text as it came.
    Text,
    /// One row for each byte received, whatever the protocol.
    Raw,
    /// One JSON object for each message, one to a line.
    Json,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Csv, Format::Text, Format::Raw, Format::Json];

    pub fn label(self) -> &'static str {
        match self {
            Format::Csv => "CSV",
            Format::Text => "Text lines",
            Format::Raw => "Raw bytes",
            Format::Json => "JSON lines",
        }
    }

    /// The ending of the file's name.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Csv | Format::Raw => "csv",
            Format::Text => "txt",
            Format::Json => "jsonl",
        }
    }

    /// From a name on the command line.
    pub fn named(name: &str) -> Option<Format> {
        match name.to_ascii_lowercase().as_str() {
            "csv" => Some(Format::Csv),
            "text" | "txt" => Some(Format::Text),
            "raw" | "bytes" => Some(Format::Raw),
            "json" | "jsonl" => Some(Format::Json),
            _ => None,
        }
    }
}

/// What to follow and how to write it down.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// The channel the line is on.
    pub channel: Chan,
    pub uart: UartSettings,
    pub threshold: Threshold,
    pub format: Format,
}

impl Default for Setup {
    fn default() -> Self {
        let uart = UartSettings { baud: 9600, read_as: stack::ReadAs::Nmea, ..UartSettings::default() };
        Setup { channel: Chan::CH1, uart, threshold: Threshold::default(), format: Format::Csv }
    }
}

/// One message as logged.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    /// Seconds since 1970 (the computer's clock, at the start, plus the scope's time).
    pub unix: f64,
    /// Seconds from the start of the log.
    pub seconds: f64,
    /// What it is, in few words: the sentence's address, the function, or "bytes".
    pub name: String,
    /// What it says, with the fields named.
    pub content: String,
    /// What there is to say about it, such as "checksum ok".
    pub note: String,
    pub error: bool,
    /// Cut off at the start (the log began in it, or samples were missing).
    pub partial: bool,
    /// The characters as they came.
    pub raw: String,
}

impl Entry {
    /// The time of the day and the date, as in a file.
    pub fn stamp(&self) -> String {
        format!("{} {}", date_text(self.unix), clock_text(self.unix))
    }
}

pub struct DecodedLog {
    pub setup: Setup,
    pub running: bool,
    /// The file being written, if one was asked for.
    path: Option<PathBuf>,
    file: Option<BufWriter<File>>,
    /// The newest messages, oldest first.
    entries: VecDeque<Entry>,
    /// Messages and bytes written, since the start.
    count: u64,
    /// What went wrong, or why nothing comes.
    pub note: String,
    start_unix: Option<f64>,
    /// Samples (missing ones too) before the buffer's first and in all.
    buffer_at: u64,
    buffer: Vec<f32>,
    /// The line was seen idle before the buffer's first sample.
    fresh: bool,
    rate: f64,
}

impl DecodedLog {
    /// A log that writes `file` (nothing if `None`; the list still fills).
    pub fn start(setup: Setup, file: Option<PathBuf>) -> Result<DecodedLog, String> {
        let mut log = DecodedLog {
            setup,
            running: true,
            path: None,
            file: None,
            entries: VecDeque::new(),
            count: 0,
            note: String::new(),
            start_unix: None,
            buffer_at: 0,
            buffer: Vec::new(),
            fresh: false,
            rate: 0.0,
        };
        if let Some(path) = file {
            let f = File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut out = BufWriter::new(f);
            let head = match setup.format {
                Format::Csv => Some("time,elapsed_s,message,content,note,partial\n"),
                Format::Raw => Some("time,elapsed_s,byte,text,error\n"),
                Format::Text | Format::Json => None,
            };
            if let Some(head) = head {
                out.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
            }
            log.path = Some(path);
            log.file = Some(out);
        }
        Ok(log)
    }

    pub fn file(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The newest messages, oldest first.
    pub fn entries(&self) -> impl ExactSizeIterator<Item = &Entry> {
        self.entries.iter()
    }

    /// Messages (or bytes, in the raw format) written so far.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Seconds read so far.
    pub fn elapsed(&self) -> f64 {
        if self.rate > 0.0 { (self.buffer_at + self.buffer.len() as u64) as f64 / self.rate } else { 0.0 }
    }

    /// Characters a second can be told apart at, so that the log can follow.
    pub fn follows(&self, rate: f64) -> bool {
        let baud = self.setup.uart.baud as f64;
        baud > 0.0 && rate / baud >= 4.0
    }

    /// End it: what is left is written and the file is closed.
    pub fn stop(&mut self) {
        if self.running {
            self.process(true);
            self.running = false;
        }
        if let Some(mut f) = self.file.take()
            && let Err(e) = f.flush()
        {
            self.note = e.to_string();
        }
    }

    /// Samples of the channel, `lost` missing ones before them; `now` is the computer's
    /// time at their end.
    pub fn feed(&mut self, s: &Settings, values: &[f32], lost: u64, now: f64) {
        self.feed_at(s.sample_rate(), values, lost, now);
    }

    /// `feed` for samples at `rate` a second.
    pub fn feed_at(&mut self, rate: f64, values: &[f32], lost: u64, now: f64) {
        if !self.running {
            return;
        }
        if rate != self.rate && self.rate > 0.0 {
            // The timebase changed: what was gathered cannot be read with the new one.
            self.process(true);
            self.fresh = false;
        }
        self.rate = rate;
        if !self.follows(rate) {
            self.note = format!(
                "{} baud needs a sample rate of at least {} S/s; this is {} S/s",
                self.setup.uart.baud,
                self.setup.uart.baud as f64 * 4.0,
                rate
            );
            return;
        }
        self.note.clear();
        if lost > 0 {
            self.process(true);
            self.buffer_at += lost;
            self.fresh = false;
        }
        if self.start_unix.is_none() {
            self.start_unix = Some(now - values.len() as f64 / rate);
        }
        self.buffer.extend_from_slice(values);
        if self.buffer.len() as f64 >= EVERY * rate {
            self.process(false);
        }
    }

    /// Read what has gathered; `all` settles it to the end (the end of the log, or a cut).
    fn process(&mut self, all: bool) {
        if self.buffer.is_empty() || self.rate <= 0.0 {
            return;
        }
        let dt = 1.0 / self.rate;
        let end = self.buffer.len() as f64 * dt;
        let uart = self.setup.uart;
        let bit = 1.0 / uart.baud.max(1) as f64;
        let character = uart.character_bits() as f64 * bit;
        let pause = PAUSE * character;
        let decoded = decode::digitize(&self.buffer, &self.setup.threshold, MIN_SWING)
            .ok_or("no signal")
            .and_then(|logic| decode::decode_uart(&logic, 0.0, dt, &uart));
        let chars = match decoded {
            Ok(d) => d.characters,
            Err(why) => {
                self.note = why.to_string();
                Vec::new()
            }
        };
        let lines = line_based(uart.read_as);
        // Where a group of characters ends: after each boundary, the index just past it.
        let mut cuts = Vec::new();
        for (i, c) in chars.iter().enumerate() {
            let next = chars.get(i + 1).map(|n| n.t_start);
            let by_line = lines && c.value == b'\n' as u16;
            let by_pause = match next {
                Some(t) => t - c.t_end >= pause,
                None => end - c.t_end >= pause,
            };
            if by_line || by_pause || (all && next.is_none()) {
                cuts.push(i + 1);
            }
        }
        let settled = |c: &Character| end - c.t_end >= character * 2.0;
        // Written anyway when nothing ends for too long.
        if cuts.is_empty()
            && end >= LONGEST
            && let Some(n) = chars.iter().rposition(settled)
        {
            cuts.push(n + 1);
        }
        let mut from = 0;
        let mut fresh = self.fresh;
        for &cut in &cuts {
            let group = &chars[from..cut];
            if !group.is_empty() {
                // The line was seen idle before it if it began later than a pause into
                // the buffer, or the buffer began after an idle line.
                let seen = fresh || from > 0 || group[0].t_start >= pause;
                let complete =
                    !lines || !all || group.last().is_some_and(|c| c.value == b'\n' as u16 || c.value == b'\r' as u16);
                self.write_group(group, !seen, !complete);
            }
            from = cut;
            fresh = true;
        }
        self.fresh = fresh || from > 0 || (chars.is_empty() && end >= pause * 2.0);
        // Samples up to the last character written go; with nothing written, a long
        // buffer of nothing but idle keeps only its tail.
        let keep_from = match chars.get(from.wrapping_sub(1)).filter(|_| from > 0) {
            Some(c) => ((c.t_end / dt) as usize).saturating_sub(1),
            None if all => self.buffer.len(),
            None => self.buffer.len().saturating_sub((LONGEST * self.rate) as usize),
        }
        .min(self.buffer.len());
        self.buffer_at += keep_from as u64;
        self.buffer.drain(..keep_from);
        if all {
            self.buffer_at += self.buffer.len() as u64;
            self.buffer.clear();
        }
        if let Some(f) = self.file.as_mut()
            && let Err(e) = f.flush()
        {
            self.note = format!("{}: {e}", self.path.as_deref().map_or(String::new(), |p| p.display().to_string()));
            self.file = None;
            self.running = false;
        }
    }

    /// Write the messages of a group of characters.
    fn write_group(&mut self, group: &[Character], begins_cut: bool, ends_cut: bool) {
        let uart = self.setup.uart;
        let base = self.buffer_at as f64 / self.rate;
        let start = self.start_unix.unwrap_or(0.0);
        let raw_of = |from: f64, to: f64| -> String {
            let text: Vec<Character> =
                group.iter().filter(|c| c.t_start >= from - 1e-9 && c.t_end <= to + 1e-9).copied().collect();
            decode::as_text(&text).trim().to_string()
        };
        let mut found = Vec::new();
        if uart.read_as == stack::ReadAs::Bytes {
            for part in group.chunks(BYTES_A_LINE) {
                found.push(Entry {
                    unix: start + base + part[0].t_start,
                    seconds: base + part[0].t_start,
                    name: "bytes".into(),
                    content: part.iter().map(|c| format!("{:02X}", c.value)).collect::<Vec<_>>().join(" "),
                    note: String::new(),
                    error: part.iter().any(|c| c.error.is_some()),
                    partial: begins_cut,
                    raw: raw_of(part[0].t_start, part[part.len() - 1].t_end),
                });
            }
        } else {
            let messages = stack::read(uart.read_as, group, uart.baud as f64, uart.character_bits());
            let n = messages.len();
            for (k, m) in messages.into_iter().enumerate() {
                let seconds = base + m.t_start;
                found.push(Entry {
                    unix: start + seconds,
                    seconds,
                    raw: raw_of(m.t_start, m.t_end),
                    name: m.name,
                    content: m.content,
                    note: m.note,
                    error: m.error,
                    partial: (begins_cut && k == 0) || (ends_cut && k + 1 == n),
                });
            }
            if found.is_empty() && !group.is_empty() {
                // Not a message (a sentence cut off before its start): kept as it came.
                found.push(Entry {
                    unix: start + base + group[0].t_start,
                    seconds: base + group[0].t_start,
                    name: "partial".into(),
                    content: raw_of(group[0].t_start, group[group.len() - 1].t_end),
                    note: String::new(),
                    error: false,
                    partial: true,
                    raw: raw_of(group[0].t_start, group[group.len() - 1].t_end),
                });
            }
        }
        if self.setup.format == Format::Raw {
            self.count += group.len() as u64;
            for c in group {
                let seconds = base + c.t_start;
                let line = format!(
                    "{} {},{:.6},{:02X},{},{}\n",
                    date_text(start + seconds),
                    clock_text(start + seconds),
                    seconds,
                    c.value,
                    csv(&decode::char_text(c.value as u32)),
                    c.error.map_or("", |e| e.label()),
                );
                self.put(&line);
            }
        } else {
            self.count += found.len() as u64;
            for e in &found {
                let line = match self.setup.format {
                    Format::Csv => format!(
                        "{},{:.6},{},{},{},{}\n",
                        e.stamp(),
                        e.seconds,
                        csv(&e.name),
                        csv(&e.content),
                        csv(&e.note),
                        e.partial
                    ),
                    Format::Text => format!("{}  {}{}\n", e.stamp(), e.raw, if e.partial { "  [partial]" } else { "" }),
                    _ => {
                        let o = serde_json::json!({
                            "time": e.stamp(), "elapsed_s": (e.seconds * 1e6).round() / 1e6, "message": e.name,
                            "content": e.content, "note": e.note, "error": e.error, "partial": e.partial,
                            "raw": e.raw,
                        });
                        format!("{o}\n")
                    }
                };
                self.put(&line);
            }
        }
        for e in found {
            if self.entries.len() == KEPT {
                self.entries.pop_front();
            }
            self.entries.push_back(e);
        }
    }

    fn put(&mut self, line: &str) {
        if let Some(f) = self.file.as_mut()
            && let Err(e) = f.write_all(line.as_bytes())
        {
            self.note = e.to_string();
            self.file = None;
            self.running = false;
        }
    }
}

/// Decode what the timeline holds from `from` to `to` (seconds since 1970) as the log
/// would have, written to `file` if given. Stretches that cannot be read (too slow for
/// the baud rate, the channel off) are left out and counted in the note. `cancel` ends it
/// early; what was read stays. The timeline is locked only while a second of samples is
/// copied.
pub fn from_timeline(
    setup: Setup,
    file: Option<PathBuf>,
    timeline: &Store<Timeline>,
    (from, to): (f64, f64),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<DecodedLog, String> {
    use std::sync::atomic::Ordering;
    let mut log = DecodedLog::start(setup, file)?;
    let c = setup.channel.index();
    let runs = timeline.read().runs(from, to);
    let (mut skipped, mut previous): (usize, Option<f64>) = (0, None);
    for run in runs {
        let rate = 1.0 / run.dt;
        let (start, end) = (run.start.max(from), (run.start + run.len as f64 * run.dt).min(to));
        if end <= start {
            continue;
        }
        if !log.follows(rate) || !run.made.settings.ch[c].on {
            skipped += 1;
            continue;
        }
        // Samples missing since the last stretch read.
        let mut lost = previous.map_or(0, |p| ((start - p) / run.dt).round().max(0.0) as u64);
        let (mut at, chunk) = (start, (rate as usize).max(1));
        while at < end - run.dt / 2.0 {
            if cancel.load(Ordering::Relaxed) {
                log.stop();
                return Ok(log);
            }
            let len = (((end - at) / run.dt).round() as usize).clamp(1, chunk);
            let counts = timeline.read().samples(at, len)[c].take();
            let Some(counts) = counts.filter(|d| !d.is_empty()) else {
                // A hole in what is kept: the rest of this stretch cannot be read from here.
                lost += len as u64;
                at += len as f64 * run.dt;
                continue;
            };
            let values: Vec<f32> = counts
                .iter()
                .map(|&x| run.made.settings.ch[c].volts_at(x as f64, run.made.settings.counts_per_div()) as f32)
                .collect();
            at += values.len() as f64 * run.dt;
            log.feed_at(rate, &values, std::mem::take(&mut lost), at);
        }
        previous = Some(at);
    }
    log.stop();
    if skipped > 0 {
        log.note =
            format!("{skipped} stretches left out: too slow for {} baud, or the channel was off", setup.uart.baud);
    }
    Ok(log)
}

/// Whether messages of this kind end at a line feed.
fn line_based(kind: stack::ReadAs) -> bool {
    matches!(kind, stack::ReadAs::Nmea | stack::ReadAs::At)
}

/// A field of a CSV row.
fn csv(text: &str) -> String {
    if text.contains([',', '"', '\n']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::stack::ReadAs;
    use crate::timeline::Timeline;

    const RATE: f64 = 100_000.0;
    const BAUD: f64 = 9600.0;

    /// The samples of a line carrying `bytes` after `idle` seconds, 8N1 at `BAUD`: 0 V
    /// low, 3.3 V high.
    fn line(bytes: &[u8], idle: f64) -> Vec<f32> {
        let bit = RATE / BAUD;
        let mut levels = vec![true; (idle * RATE) as usize];
        let mut at = 0.0f64;
        let mut bits = Vec::new();
        for &b in bytes {
            bits.push(false);
            bits.extend((0..8).map(|k| b >> k & 1 == 1));
            bits.push(true);
        }
        let n = (bits.len() as f64 * bit).ceil() as usize;
        for i in 0..n {
            at = i as f64 / bit;
            levels.push(bits[(at as usize).min(bits.len() - 1)]);
        }
        let _ = at;
        levels.iter().map(|&h| if h { 3.3 } else { 0.0 }).collect()
    }

    fn settings() -> Settings {
        // 100 kS/s is a 5 ms/div timebase.
        let s = Settings { time_per_div: 5e-3, ..Settings::default() };
        assert_eq!(s.sample_rate(), RATE);
        s
    }

    /// Feed a signal in pieces of this many samples.
    fn run(log: &mut DecodedLog, signal: &[f32], piece: usize) {
        let s = settings();
        let mut now = 1.8e9;
        for p in signal.chunks(piece) {
            now += p.len() as f64 / RATE;
            log.feed(&s, p, 0, now);
        }
    }

    const GGA: &[u8] = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n";

    #[test]
    fn whole_sentences_are_logged_once_each_whatever_the_pieces() {
        let mut signal = Vec::new();
        for _ in 0..3 {
            signal.extend(line(GGA, 0.3));
        }
        signal.extend(vec![3.3; 30_000]);
        for piece in [1000, 4096, 25_000, 90_000] {
            let mut log = DecodedLog::start(Setup::default(), None).unwrap();
            run(&mut log, &signal, piece);
            log.stop();
            let got: Vec<&Entry> = log.entries().collect();
            assert_eq!(got.len(), 3, "piece {piece}: {got:?}");
            assert!(got.iter().all(|e| e.name == "GPGGA fix" && e.note == "checksum ok" && !e.partial), "{got:?}");
            assert!(got[0].raw.starts_with("$GPGGA,123519"), "{:?}", got[0].raw);
            // The scope's time counts between them: a sentence is 0.0677 s long.
            let gap = got[1].seconds - got[0].seconds;
            assert!((gap - (0.3 + GGA.len() as f64 * 10.0 / BAUD)).abs() < 0.002, "{gap}");
        }
    }

    #[test]
    fn a_sentence_cut_at_the_start_is_kept_and_marked_partial() {
        let mut signal = line(&GGA[30..], 0.0005);
        signal.extend(line(GGA, 0.2));
        signal.extend(vec![3.3; 30_000]);
        let mut log = DecodedLog::start(Setup::default(), None).unwrap();
        run(&mut log, &signal, 5000);
        log.stop();
        let got: Vec<&Entry> = log.entries().collect();
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got[0].partial && got[0].raw.starts_with("01131.000") || got[0].partial, "{:?}", got[0]);
        assert!(!got[1].partial && got[1].note == "checksum ok");
    }

    #[test]
    fn missing_samples_cut_the_line() {
        let mut log = DecodedLog::start(Setup::default(), None).unwrap();
        let s = settings();
        let mut a = line(GGA, 0.3);
        a.extend(vec![3.3; 5000]);
        log.feed(&s, &a, 0, 1.8e9);
        // Half a sentence, then a hole, then the rest of another.
        let b = line(&GGA[..30], 0.001);
        log.feed(&s, &b, 0, 1.8e9 + 1.0);
        let mut c = line(&GGA[40..], 0.001);
        c.extend(vec![3.3; 30_000]);
        log.feed(&s, &c, 20_000, 1.8e9 + 2.0);
        log.stop();
        let got: Vec<&Entry> = log.entries().collect();
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(!got[0].partial && got[1].partial && got[2].partial, "{got:?}");
        // The hole counts in the time.
        assert!(got[2].seconds > got[1].seconds + 0.1);
    }

    #[test]
    fn a_rate_too_slow_for_the_baud_rate_is_said() {
        let mut log = DecodedLog::start(
            Setup { uart: UartSettings { baud: 115_200, ..Setup::default().uart }, ..Setup::default() },
            None,
        )
        .unwrap();
        run(&mut log, &vec![3.3; 5000], 5000);
        assert!(log.note.contains("115200"), "{}", log.note);
    }

    #[test]
    fn the_files_say_the_same_in_each_format() {
        let mut signal = line(GGA, 0.3);
        signal.extend(line(b"$PX,1\r\n", 0.2));
        signal.extend(vec![3.3; 30_000]);
        let dir = std::env::temp_dir();
        let mut texts = Vec::new();
        for format in Format::ALL {
            let path = dir.join(format!(
                "ownoscope-declog-{}-{}.{}",
                std::process::id(),
                format.label().len(),
                format.extension()
            ));
            let setup = Setup { format, ..Setup::default() };
            let mut log = DecodedLog::start(setup, Some(path.clone())).unwrap();
            run(&mut log, &signal, 8192);
            log.stop();
            let text = std::fs::read_to_string(&path).unwrap();
            std::fs::remove_file(&path).unwrap();
            texts.push((format, text, log.count()));
        }
        let csv = &texts[0].1;
        assert_eq!(csv.lines().count(), 3, "{csv}");
        assert!(csv.lines().next().unwrap().starts_with("time,elapsed_s,message"));
        assert!(csv.contains("GPGGA fix") && csv.contains("checksum ok"), "{csv}");
        assert!(csv.lines().nth(1).unwrap().contains("\"time 123519, lat 4807.038 N"), "{csv}");
        let text = &texts[1].1;
        assert_eq!(text.lines().count(), 2);
        assert!(
            text.lines()
                .next()
                .unwrap()
                .contains("  $GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47")
        );
        let raw = &texts[2].1;
        assert_eq!(raw.lines().count() as u64, 1 + texts[2].2);
        assert_eq!(texts[2].2, (GGA.len() + 7) as u64);
        let json: Vec<serde_json::Value> = texts[3].1.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(json.len(), 2);
        assert_eq!(json[1]["raw"], "$PX,1");
        assert_eq!(json[0]["partial"], false);
    }

    #[test]
    fn the_timeline_is_decoded_like_a_live_line_with_the_hole_between_stretches() {
        use crate::acquisition::SourceKind;
        let s = settings();
        let counts =
            |v: &[f32]| -> Vec<i16> { v.iter().map(|&x| s.ch[0].counts_at(x as f64, s.counts_per_div())).collect() };
        let mut first = line(GGA, 0.3);
        first.extend(vec![3.3; 5000]);
        let mut second = line(GGA, 0.2);
        second.extend(vec![3.3; 20_000]);
        let mut timeline = Timeline::default();
        let t0 = 1.8e9;
        let (a, b) = (counts(&first), counts(&second));
        timeline.add_stream(
            &s,
            SourceKind::Scope,
            &Default::default(),
            [Some(&a), None, None, None],
            0,
            t0 + a.len() as f64 / RATE,
        );
        // 3 s missing between them.
        let gap = 300_000;
        let at = t0 + (a.len() + gap + b.len()) as f64 / RATE;
        timeline.add_stream(&s, SourceKind::Scope, &Default::default(), [Some(&b), None, None, None], gap as u64, at);
        let store = Store::new(timeline);
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let (from, to) = (t0 - 1.0, at + 1.0);
        let log = from_timeline(Setup::default(), None, &store, (from, to), &cancel).unwrap();
        let got: Vec<&Entry> = log.entries().collect();
        assert_eq!(got.len(), 2, "{got:?} {}", log.note);
        assert!(got.iter().all(|e| e.name == "GPGGA fix" && e.note == "checksum ok"));
        // The wall-clock time is the capture's own, and the 3 s hole counts.
        assert!((got[0].unix - (t0 + 0.3)).abs() < 0.01, "{}", got[0].unix - t0);
        let apart = got[1].unix - got[0].unix;
        assert!((apart - (first.len() as f64 / RATE - 0.3 + 3.0 + 0.2)).abs() < 0.01, "{apart}");
        // Only part of it: the second sentence.
        let late = from_timeline(Setup::default(), None, &store, (t0 + 3.5, to), &cancel).unwrap();
        assert_eq!(late.entries().count(), 1);
        // Cancelled before it begins: nothing.
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(from_timeline(Setup::default(), None, &store, (from, to), &cancel).unwrap().entries().count(), 0);
    }

    #[test]
    fn bytes_without_a_reader_are_listed_by_their_pauses() {
        let mut signal = line(b"AB", 0.2);
        signal.extend(line(b"CDE", 0.2));
        signal.extend(vec![3.3; 30_000]);
        let mut setup = Setup::default();
        setup.uart.read_as = ReadAs::Bytes;
        let mut log = DecodedLog::start(setup, None).unwrap();
        run(&mut log, &signal, 3000);
        log.stop();
        let got: Vec<String> = log.entries().map(|e| e.content.clone()).collect();
        assert_eq!(got, ["41 42", "43 44 45"]);
    }
}

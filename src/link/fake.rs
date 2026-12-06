//! Links for tests: one that answers from a function and keeps what was sent, one that
//! records what a real link carries, and one that plays such a recording back.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::Link;
use crate::clock::{Clock, Stepping};

/// What a write sends back: the answers the next reads get, in order.
pub type Answer = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>> + Send>;

/// What a `Fake` was sent, with the time on its clock.
pub type Sent = Arc<Mutex<Vec<(Duration, Vec<u8>)>>>;

/// A link that answers every write with what `answer` makes of it, and keeps every
/// write with the time on the clock. A read with no answer waiting times out, and
/// takes its timeout's time.
pub struct Fake {
    clock: Arc<Stepping>,
    answer: Answer,
    pending: VecDeque<Vec<u8>>,
    pub wrote: Sent,
    in_packet: usize,
}

impl Fake {
    pub fn new(clock: Arc<Stepping>, in_packet: usize, answer: Answer) -> Fake {
        Fake { clock, answer, pending: VecDeque::new(), wrote: Default::default(), in_packet }
    }
}

impl Link for Fake {
    fn write(&mut self, data: &[u8], _: Duration) -> Result<(), String> {
        self.wrote.lock().unwrap().push((self.clock.passed(), data.to_vec()));
        let answers = (self.answer)(data);
        self.pending.extend(answers);
        Ok(())
    }

    fn read(&mut self, _: usize, timeout: Duration) -> Result<Vec<u8>, String> {
        self.pending.pop_front().ok_or_else(|| {
            self.clock.sleep(timeout);
            "USB read failed: timed out".to_string()
        })
    }

    fn in_packet(&self) -> usize {
        self.in_packet
    }
}

/// One thing that went over a link, and when: for a read, when it returned.
#[derive(Clone, Debug, PartialEq)]
pub enum Exchange {
    Write(Duration, Vec<u8>),
    Read(Duration, Result<Vec<u8>, String>),
}

impl Exchange {
    pub fn at(&self) -> Duration {
        match self {
            Exchange::Write(at, _) | Exchange::Read(at, _) => *at,
        }
    }
}

/// What a `Recorder` has kept, with the moment its times count from.
pub struct Tape {
    pub start: Instant,
    pub exchanges: Vec<Exchange>,
}

impl Tape {
    /// Count from now on, and forget what came before.
    pub fn restart(&mut self, now: Instant) {
        (self.start, self.exchanges) = (now, Vec::new());
    }
}

/// A real link that keeps everything it carries.
pub struct Recorder {
    inner: Box<dyn Link>,
    clock: Arc<dyn Clock>,
    pub tape: Arc<Mutex<Tape>>,
}

impl Recorder {
    pub fn new(inner: Box<dyn Link>, clock: Arc<dyn Clock>) -> Recorder {
        let tape = Arc::new(Mutex::new(Tape { start: clock.now(), exchanges: Vec::new() }));
        Recorder { inner, clock, tape }
    }

    fn keep(&self, make: impl FnOnce(Duration) -> Exchange) {
        let mut tape = self.tape.lock().unwrap();
        let at = self.clock.now().saturating_duration_since(tape.start);
        tape.exchanges.push(make(at));
    }
}

impl Link for Recorder {
    fn write(&mut self, data: &[u8], timeout: Duration) -> Result<(), String> {
        self.keep(|at| Exchange::Write(at, data.to_vec()));
        self.inner.write(data, timeout)
    }

    fn read(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, String> {
        let result = self.inner.read(len, timeout);
        self.keep(|at| Exchange::Read(at, result.clone()));
        result
    }

    fn in_packet(&self) -> usize {
        self.inner.in_packet()
    }

    fn describe(&self) -> String {
        self.inner.describe()
    }
}

/// How a replay went.
#[derive(Default, Debug)]
pub struct Replayed {
    /// Exchanges played back.
    pub used: usize,
    /// All of the recording has been played back.
    pub done: bool,
    /// The program sent something else than was recorded, or read where it wrote.
    pub diverged: Option<String>,
}

/// A link that plays a recording back. Writes must be the recorded ones; the clock is
/// moved on to the time each exchange happened at.
pub struct Replay {
    exchanges: VecDeque<Exchange>,
    clock: Arc<Stepping>,
    in_packet: usize,
    pub state: Arc<Mutex<Replayed>>,
}

impl Replay {
    pub fn new(exchanges: Vec<Exchange>, clock: Arc<Stepping>, in_packet: usize) -> Replay {
        Replay { exchanges: exchanges.into(), clock, in_packet, state: Default::default() }
    }

    fn next(&mut self) -> Result<Exchange, String> {
        let mut state = self.state.lock().unwrap();
        if state.diverged.is_some() {
            return Err("USB write failed: the replay went another way".into());
        }
        let Some(e) = self.exchanges.pop_front() else {
            state.done = true;
            return Err("USB read failed: the end of the recording".into());
        };
        state.used += 1;
        self.clock.reach(e.at());
        Ok(e)
    }

    fn diverge(&mut self, why: String) -> String {
        self.state.lock().unwrap().diverged = Some(why.clone());
        format!("USB write failed: {why}")
    }
}

impl Link for Replay {
    fn write(&mut self, data: &[u8], _: Duration) -> Result<(), String> {
        let n = self.state.lock().unwrap().used;
        match self.next()? {
            Exchange::Write(_, recorded) if recorded == data => Ok(()),
            Exchange::Write(_, recorded) => Err(self.diverge(format!(
                "exchange {n}: wrote {}, the recording has {}",
                short(data),
                short(&recorded)
            ))),
            Exchange::Read(..) => {
                Err(self.diverge(format!("exchange {n}: wrote {}, the recording reads there", short(data))))
            }
        }
    }

    fn read(&mut self, _: usize, _: Duration) -> Result<Vec<u8>, String> {
        let n = self.state.lock().unwrap().used;
        match self.next()? {
            Exchange::Read(_, result) => result,
            Exchange::Write(_, recorded) => {
                Err(self.diverge(format!("exchange {n}: read, the recording writes {}", short(&recorded))))
            }
        }
    }

    fn in_packet(&self) -> usize {
        self.in_packet
    }
}

fn short(b: &[u8]) -> String {
    let mut text = crate::vds1022::hex(&b[..b.len().min(12)]);
    if b.len() > 12 {
        text += &format!(" … ({} bytes)", b.len());
    }
    text
}

const MAGIC: &[u8] = b"OWNOScope link recording 1\n";

/// Write a recording, with a header of the caller's, compressed.
pub fn save(path: &Path, header: &str, exchanges: &[Exchange]) -> Result<(), String> {
    let mut raw = Vec::new();
    raw.extend_from_slice(MAGIC);
    raw.extend_from_slice(&(header.len() as u32).to_le_bytes());
    raw.extend_from_slice(header.as_bytes());
    for e in exchanges {
        let (tag, at, bytes) = match e {
            Exchange::Write(at, d) => (b'W', at, d.as_slice()),
            Exchange::Read(at, Ok(d)) => (b'R', at, d.as_slice()),
            Exchange::Read(at, Err(m)) => (b'E', at, m.as_bytes()),
        };
        raw.push(tag);
        raw.extend_from_slice(&(at.as_micros() as u64).to_le_bytes());
        raw.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        raw.extend_from_slice(bytes);
    }
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&raw).map_err(|e| e.to_string())?;
    let out = z.finish().map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// Read a recording: its header and what went over the link.
pub fn load(path: &Path) -> Result<(String, Vec<Exchange>), String> {
    let file = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(&file[..]).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let rest = raw.strip_prefix(MAGIC).ok_or("not a link recording")?;
    let mut at = 0;
    let mut take = |n: usize| -> Result<&[u8], String> {
        let piece = rest.get(at..at + n).ok_or("the recording is cut short")?;
        at += n;
        Ok(piece)
    };
    let u32le = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()) as usize;
    let n = u32le(take(4)?);
    let header = String::from_utf8_lossy(take(n)?).into_owned();
    let mut exchanges = Vec::new();
    while let Ok(tag) = take(1) {
        let tag = tag[0];
        let micros = u64::from_le_bytes(take(8)?.try_into().unwrap());
        let n = u32le(take(4)?);
        let bytes = take(n)?.to_vec();
        let when = Duration::from_micros(micros);
        exchanges.push(match tag {
            b'W' => Exchange::Write(when, bytes),
            b'R' => Exchange::Read(when, Ok(bytes)),
            b'E' => Exchange::Read(when, Err(String::from_utf8_lossy(&bytes).into_owned())),
            _ => return Err(format!("unknown entry {tag}")),
        });
    }
    Ok((header, exchanges))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo() -> Answer {
        Box::new(|d: &[u8]| vec![d.iter().rev().copied().collect()])
    }

    #[test]
    fn a_fake_answers_and_keeps_what_was_sent() {
        let clock = Stepping::new(0.0);
        let mut link = Fake::new(clock.clone(), 64, echo());
        link.write(&[1, 2], Duration::ZERO).unwrap();
        assert_eq!(link.read(64, Duration::from_millis(5)), Ok(vec![2, 1]));
        assert!(link.read(64, Duration::from_millis(5)).is_err());
        assert_eq!(clock.passed(), Duration::from_millis(5));
        assert_eq!(*link.wrote.lock().unwrap(), [(Duration::ZERO, vec![1, 2])]);
    }

    #[test]
    fn a_recording_plays_back_and_notices_another_way() {
        let clock = Stepping::new(0.0);
        let mut rec = Recorder::new(Box::new(Fake::new(clock.clone(), 64, echo())), clock.clone());
        rec.write(&[1, 2], Duration::ZERO).unwrap();
        clock.sleep(Duration::from_millis(3));
        rec.read(64, Duration::ZERO).unwrap();
        rec.read(64, Duration::from_millis(5)).unwrap_err();
        let exchanges = std::mem::take(&mut rec.tape.lock().unwrap().exchanges);
        assert_eq!(exchanges.len(), 3);
        assert_eq!(exchanges[1], Exchange::Read(Duration::from_millis(3), Ok(vec![2, 1])));

        let file = std::env::temp_dir().join(format!("ownoscope-link-{}.gz", std::process::id()));
        save(&file, "header", &exchanges).unwrap();
        let (header, back) = load(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!((header.as_str(), &back), ("header", &exchanges));

        let clock = Stepping::new(0.0);
        let mut replay = Replay::new(back.clone(), clock.clone(), 64);
        replay.write(&[1, 2], Duration::ZERO).unwrap();
        assert_eq!(replay.read(64, Duration::ZERO), Ok(vec![2, 1]));
        assert_eq!(clock.passed(), Duration::from_millis(3));
        assert!(replay.read(64, Duration::ZERO).is_err());
        assert!(replay.read(64, Duration::ZERO).is_err());
        assert!(replay.state.lock().unwrap().done);
        assert!(replay.state.lock().unwrap().diverged.is_none());

        let mut replay = Replay::new(back, clock, 64);
        assert!(replay.write(&[1, 3], Duration::ZERO).is_err());
        assert!(replay.state.lock().unwrap().diverged.as_ref().unwrap().contains("01 03"));
    }
}

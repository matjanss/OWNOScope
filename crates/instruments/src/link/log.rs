//! A log of what is said to instruments reached by messages, for an owner to send when
//! something fails on a scope we do not have. Every link `Address::open` makes passes
//! through here; nothing is written until a file is named (`start`).
//!
//! A line is the seconds since the log began, the link, and `>` for what was sent, `<`
//! for what came back or `!` for what went wrong. Answers that are not short text (the
//! waveform blocks) are written whole, as hexadecimal, only for the first few after the
//! settings changed (`settings_changed`), else as their length and first bytes. The
//! file stops growing at `MOST`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{Fault, MessageLink};

/// The most a log grows to.
const MOST: usize = 20 << 20;
/// Blocks written whole after each change of the settings: three captures of two
/// channels.
const WHOLE: usize = 6;
/// An answer longer than this is treated as a block.
const TEXT: usize = 600;

static LOG: Mutex<Option<Log>> = Mutex::new(None);

struct Log {
    out: Box<dyn Write + Send>,
    path: PathBuf,
    started: Instant,
    written: usize,
    most: usize,
    whole: usize,
}

impl Log {
    fn new(out: Box<dyn Write + Send>, path: PathBuf, header: &str, most: usize) -> Log {
        let mut log = Log { out, path, started: Instant::now(), written: 0, most, whole: WHOLE };
        log.put(&format!("# {header}\n"));
        log
    }

    fn put(&mut self, text: &str) {
        if self.written >= self.most {
            return;
        }
        self.written += text.len();
        // A log that cannot be written is no reason to stop working.
        let _ = self.out.write_all(text.as_bytes());
        if self.written >= self.most {
            let _ = self.out.write_all(b"# the log is full\n");
        }
        let _ = self.out.flush();
    }

    fn line(&mut self, link: &str, mark: char, bytes: &[u8]) {
        let t = self.started.elapsed().as_secs_f64();
        let plain = bytes.len() <= TEXT && bytes.iter().all(|&b| matches!(b, b' '..=b'~' | b'\t' | b'\r' | b'\n'));
        let said = if plain {
            String::from_utf8_lossy(bytes).replace('\r', "\\r").replace('\n', "\\n")
        } else if self.whole > 0 {
            self.whole -= 1;
            format!("[{} bytes] {}", bytes.len(), hex(bytes))
        } else {
            format!("[{} bytes] {} ...", bytes.len(), hex(&bytes[..bytes.len().min(32)]))
        };
        self.put(&format!("{t:.3} {link} {mark} {said}\n"));
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(2 * bytes.len()), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn with(f: impl FnOnce(&mut Log)) {
    if let Some(log) = LOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        f(log);
    }
}

/// Write a log to `path` from now on, replacing what is there. `header` is its first
/// line.
pub fn start(path: &Path, header: &str) -> Result<(), String> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("could not make {}: {e}", folder.display()))?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    let log = Log::new(Box::new(file), path.to_path_buf(), header, MOST);
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(log);
    Ok(())
}

pub fn stop() {
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The file being written, if any.
pub fn path() -> Option<PathBuf> {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.path.clone())
}

/// A line of the program's own among the messages.
pub fn note(text: &str) {
    with(|l| l.put(&format!("# {text}\n")));
}

/// The scope is being set up anew: the next blocks are written whole again.
pub fn settings_changed() {
    with(|l| l.whole = WHOLE);
}

/// A link whose messages go in the log, while there is one.
pub struct Logged {
    link: Box<dyn MessageLink>,
    name: String,
}

pub fn wrap(link: Box<dyn MessageLink>) -> Box<dyn MessageLink> {
    let name = link.describe().replace(' ', "_");
    Box::new(Logged { link, name })
}

impl Logged {
    fn wrong(&self, what: &str, fault: &Fault) {
        with(|l| l.line(&self.name, '!', format!("{what}: {fault}").as_bytes()));
    }
}

impl MessageLink for Logged {
    fn send(&mut self, message: &[u8], timeout: Duration) -> Result<(), Fault> {
        with(|l| l.line(&self.name, '>', message));
        self.link.send(message, timeout).inspect_err(|f| self.wrong("send", f))
    }
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, Fault> {
        let answer = self.link.receive(timeout);
        match &answer {
            Ok(a) => with(|l| l.line(&self.name, '<', a)),
            Err(f) => self.wrong("receive", f),
        }
        answer
    }
    fn clear(&mut self) -> Result<(), Fault> {
        self.link.clear().inspect_err(|f| self.wrong("clear", f))
    }
    fn recover(&mut self) -> Result<(), Fault> {
        note("an answer did not come: dropping it if it still does");
        self.link.recover().inspect_err(|f| self.wrong("recover", f))
    }
    fn reconnect(&mut self) -> Result<(), Fault> {
        note("opening the connection again");
        self.link.reconnect().inspect_err(|f| self.wrong("reconnect", f))
    }
    fn status_byte(&mut self) -> Result<u8, Fault> {
        self.link.status_byte()
    }
    fn describe(&self) -> String {
        self.link.describe()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[derive(Clone, Default)]
    struct Out(Arc<Mutex<Vec<u8>>>);

    impl Write for Out {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn text_is_written_whole_and_blocks_only_at_first() {
        let out = Out::default();
        let mut log = Log::new(Box::new(out.clone()), PathBuf::new(), "head", MOST);
        log.line("a", '>', b"*IDN?");
        for _ in 0..WHOLE + 1 {
            log.line("a", '<', &[0; 40]);
        }
        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        assert!(text.starts_with("# head\n") && text.contains(" a > *IDN?\n"), "{text}");
        let whole = format!("[40 bytes] {}\n", "00".repeat(40));
        assert_eq!(text.matches(&whole).count(), WHOLE, "{text}");
        assert!(text.ends_with(&format!("[40 bytes] {} ...\n", "00".repeat(32))), "{text}");
    }

    #[test]
    fn a_full_log_stops_growing() {
        let out = Out::default();
        let mut log = Log::new(Box::new(out.clone()), PathBuf::new(), "head", 40);
        for _ in 0..10 {
            log.line("a", '>', b"INR?");
        }
        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        assert!(text.ends_with("# the log is full\n") && text.len() < 100, "{text}");
    }
}

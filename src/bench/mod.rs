//! Bench tests without the window: the signal generator in `tools/siggen` makes known
//! signals, the scope captures them and the program's own readings are compared with
//! what was sent. Wiring: generator CH1 and CH2 to scope CH1 and CH2, probes ×1.

mod cases;
pub mod patterns;
use crate::generator::{self, Generator};

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::acquisition::Frame;
use crate::export;
use crate::headless::Session;
use crate::settings::{Settings, SourcePref};

/// Where the captures of failed tests are put.
const FAILED_DIR: &str = "shots/bench";

/// The generator, the scope and the last capture looked at.
struct Rig {
    generator: Generator,
    scope: Session,
    last: Option<Arc<Frame>>,
}

impl Rig {
    /// Send commands to the generator and return the last answer.
    fn signal(&mut self, commands: &[&str]) -> Result<String, String> {
        let mut answer = String::new();
        for c in commands {
            answer = self.generator.command(c)?;
        }
        Ok(answer)
    }

    /// Let go of the scope, so that something else can open it.
    fn release_scope(&mut self) {
        // Replaced by a session that leaves the USB device alone.
        self.scope = Session::start(Settings { source: SourcePref::Demo, running: false, ..Settings::default() });
    }

    fn take_scope(&mut self) {
        self.scope = Session::start(Settings { source: SourcePref::Scope, ..Settings::default() });
    }

    /// `count` captures with these settings, begun after the signal had time to settle.
    fn capture(&mut self, s: Settings, count: usize) -> Result<Vec<Arc<Frame>>, String> {
        self.scope.push(s);
        std::thread::sleep(Duration::from_secs_f64(0.3 + 20.0 * s.tdiv()));
        let mut seen = self.scope.seq();
        let mut frames = Vec::new();
        while frames.len() < count {
            let timeout = Duration::from_secs_f64(5.0 + 20.0 * s.tdiv());
            let Some(f) = self.scope.next(&s, seen, timeout)? else {
                return Err(if frames.is_empty() {
                    "no capture arrived: does the signal reach the trigger level?".into()
                } else {
                    format!("only {} of {count} captures arrived", frames.len())
                });
            };
            seen = f.seq;
            self.last = Some(f.clone());
            frames.push(f);
        }
        Ok(frames)
    }
}

/// Send commands, separated by semicolons, to the generator and print the answers.
pub fn send(port: Option<&str>, commands: &str) -> Result<(), String> {
    let port = port.map_or_else(generator::find_port, |p| Ok(p.to_string()))?;
    let mut generator = Generator::open(&port)?;
    for c in commands.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        println!("{c}: {}", generator.command(c)?);
    }
    Ok(())
}

/// Run the tests whose names contain `only` (all without it).
pub fn run(port: Option<&str>, only: Option<&str>) -> Result<(), String> {
    let cases: Vec<_> = cases::all().into_iter().filter(|c| only.is_none_or(|o| c.name.contains(o))).collect();
    if cases.is_empty() {
        let names: Vec<String> = cases::all().into_iter().map(|c| c.name).collect();
        return Err(format!("no test of that name; there are: {}", names.join(", ")));
    }
    let port = port.map_or_else(generator::find_port, |p| Ok(p.to_string()))?;
    let generator = Generator::open(&port)?;
    let start = Settings { source: SourcePref::Scope, ..Settings::default() };
    let mut rig = Rig { generator, scope: Session::start(start), last: None };
    // Fail at once, not in every test, when the scope is missing.
    rig.capture(cases::base(1e-3), 1).map_err(|e| format!("scope: {e}"))?;

    let began = Instant::now();
    let mut failed = Vec::new();
    for case in &cases {
        rig.last = None;
        let result = rig.signal(&["off", "clear"]).and_then(|_| (case.run)(&mut rig));
        match result {
            Ok(detail) => println!("PASS  {:<22} {detail}", case.name),
            Err(why) => {
                println!("FAIL  {:<22} {why}", case.name);
                if let Some(f) = &rig.last {
                    // A name of its own each time, so that the next run keeps it.
                    let when =
                        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    let path = format!("{FAILED_DIR}/{}-{when}.csv", case.name.replace([' ', '/'], "_"));
                    let saved = std::fs::create_dir_all(FAILED_DIR)
                        .and_then(|_| std::fs::write(&path, export::to_csv(f, &f.settings)));
                    if saved.is_ok() {
                        println!("      capture saved: {path}");
                    }
                }
                failed.push(case.name.clone());
            }
        }
    }
    rig.signal(&["off"])?;
    println!("{} of {} passed in {:.0} s", cases.len() - failed.len(), cases.len(), began.elapsed().as_secs_f64());
    if failed.is_empty() { Ok(()) } else { Err(format!("failed: {}", failed.join(", "))) }
}

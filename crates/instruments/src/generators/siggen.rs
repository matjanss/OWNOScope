//! The test signal generator (`tools/siggen`) on its serial port: one command per
//! line, one answer line starting with OK or ERR.

use std::sync::Arc;
use std::time::Duration;

use super::Source;
use crate::clock::{self, Clock};
use crate::link::{Fault, MessageLink};
use crate::transport;

const NAME: &str = "owonscope-siggen";
const BAUD: u32 = 115_200;
/// Stopping a long pattern is the slowest command.
const ANSWER: Duration = Duration::from_secs(6);

pub struct Generator<L = Box<dyn MessageLink>> {
    link: L,
    clock: Arc<dyn Clock>,
}

/// The only USB-serial adapter of the kind the generator board has, on Linux.
pub fn find_port() -> Result<String, String> {
    let ports: Vec<String> = std::fs::read_dir("/dev/serial/by-id")
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path().to_string_lossy().into_owned()))
        .filter(|p| p.contains("CP210"))
        .collect();
    match ports.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err("no signal generator found: give its serial port with --port".into()),
        _ => Err(format!("several serial adapters, choose one with --port: {}", ports.join(", "))),
    }
}

impl Generator {
    /// Open the generator on its serial port, found if `path` is empty.
    pub fn open(path: &str) -> Result<Self, String> {
        let path = if path.is_empty() { find_port()? } else { path.to_string() };
        // RTS and DTR reset ESP32 boards; the link releases them at once.
        let link = transport::open_serial(&path, BAUD, true, clock::system())?;
        let mut generator = Generator::new(Box::new(link) as Box<dyn MessageLink>, clock::system());
        generator.greet(Duration::from_secs(5))?;
        Ok(generator)
    }
}

impl<L: MessageLink> Generator<L> {
    pub fn new(link: L, clock: Arc<dyn Clock>) -> Self {
        Generator { link, clock }
    }

    /// Wait until the generator says who it is; it may still be starting.
    pub fn greet(&mut self, patience: Duration) -> Result<(), String> {
        let start = self.clock.now();
        let mut last = String::new();
        while self.clock.since(start) < patience {
            match self.exchange("id", Duration::from_millis(500)) {
                Ok(answer) if answer.starts_with(NAME) => return Ok(()),
                Ok(answer) => last = answer,
                Err(e) => last = e,
            }
        }
        Err(format!("this is not the signal generator ({last}): upload tools/siggen to the board"))
    }

    /// Send a command; the answer without its OK.
    pub fn command(&mut self, line: &str) -> Result<String, String> {
        self.exchange(line, ANSWER).map_err(|e| format!("generator, \"{line}\": {e}"))
    }

    fn exchange(&mut self, line: &str, patience: Duration) -> Result<String, String> {
        // Whatever is left over answers an earlier command.
        self.link.clear()?;
        self.link.send(line.as_bytes(), patience)?;
        let start = self.clock.now();
        loop {
            let left = patience.saturating_sub(self.clock.since(start));
            let message = match self.link.receive(left) {
                Ok(m) => m,
                Err(Fault::Timeout) => return Err("no answer".into()),
                Err(e) => return Err(e.to_string()),
            };
            let text = String::from_utf8_lossy(&message);
            let text = text.trim();
            if let Some(rest) = text.strip_prefix("OK") {
                return Ok(rest.trim().to_string());
            }
            if let Some(why) = text.strip_prefix("ERR") {
                return Err(why.trim().to_string());
            }
            // Anything else is chatter from starting up.
        }
    }
}

/// The number after `key=` in an answer (or `key~`, where the generator only knows it
/// roughly), ignoring a unit.
pub fn field(answer: &str, key: &str) -> Result<f64, String> {
    answer
        .split_whitespace()
        .find_map(|word| word.strip_prefix(key)?.strip_prefix(['=', '~']))
        .and_then(|v| v.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().ok())
        .ok_or_else(|| format!("no {key} in the generator's answer \"{answer}\""))
}

/// The test generator as a sweep's source: a sine (its level the DAC's 3.3 V
/// attenuated to the nearest step) or a square on output 1. With `both` it puts the
/// same on output 2, to try the sweep without anything to test.
pub struct Swept<L = Box<dyn MessageLink>> {
    pub generator: Generator<L>,
    pub both: bool,
}

/// The attenuation of the DAC's sine nearest a level: it halves in four steps.
pub fn attenuation(level: f64) -> u32 {
    let down = 20.0 * (3.3 / level.max(0.01)).log10();
    ((down / 6.0).round().clamp(0.0, 3.0) as u32) * 6
}

/// The lines that put out a sine or square on output 1, and on output 2 with `both`.
/// The answer to the last says the frequency.
pub fn lines(hz: f64, sine: bool, level: f64, both: bool) -> Vec<String> {
    // A square wave has one level only.
    if sine {
        let atten = attenuation(level);
        let one = format!("sine 1 {hz:.0} atten={atten}");
        if both { vec![format!("sine 2 {hz:.0} atten={atten}"), one] } else { vec![one] }
    } else if both {
        // `pair` starts both together; two squares would sit anyhow.
        vec![format!("pair {hz:.0}")]
    } else {
        vec![format!("square 1 {hz:.0}")]
    }
}

impl<L: MessageLink> Source for Swept<L> {
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String> {
        let mut answer = String::new();
        for line in lines(hz, sine, level, self.both) {
            answer = self.generator.command(&line)?;
        }
        field(&answer, "hz")
    }

    fn off(&mut self) -> Result<(), String> {
        self.generator.command("off").map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake;
    use super::*;
    use crate::clock::Stepping;
    use crate::lock::Locked;

    fn fake(replies: &[&'static str]) -> (Generator<impl MessageLink>, fake::Sent) {
        // The generator and its link go by the same clock.
        let clock = Stepping::new(0.0);
        let (link, sent) = fake::link(replies, false, clock.clone());
        (Generator::new(link, clock), sent)
    }

    #[test]
    fn answers_are_found_among_start_up_chatter() {
        let (mut g, sent) = fake(&["rst:0x1 (POWERON)\r\nREADY owonscope-siggen 1\r\nOK owonscope-siggen 1\r\n"]);
        g.greet(Duration::from_secs(1)).unwrap();
        assert_eq!(*sent.locked(), ["id\n"]);
        let (mut g, _) = fake(&["OK CH1 square hz=1000.0000 duty=50.0000\r\n", "ERR 0 to 3.3 V\r\n"]);
        assert_eq!(g.command("square 1 1000").unwrap(), "CH1 square hz=1000.0000 duty=50.0000");
        assert!(g.command("dc 1 9").unwrap_err().ends_with("0 to 3.3 V"));
    }

    #[test]
    fn another_program_on_the_board_is_noticed() {
        let (mut g, _) = fake(&["{\"error\":\"unknown\"}\r\n"]);
        let e = g.greet(Duration::from_millis(600)).unwrap_err();
        assert!(e.contains("upload tools/siggen"), "{e}");
    }

    #[test]
    fn numbers_are_read_from_answers() {
        let a = "pair hz=1000.0000 duty=50.0000 delay=100006.1ns";
        assert_eq!(field(a, "hz").unwrap(), 1000.0);
        assert_eq!(field(a, "delay").unwrap(), 100006.1);
        assert_eq!(field("length=5833333ns changes=30", "length").unwrap(), 5833333.0);
        assert!(field(a, "period").is_err());
        assert_eq!(field("CH1 sine hz~200 atten=0", "hz").unwrap(), 200.0);
    }

    #[test]
    fn the_test_generator_takes_the_nearest_attenuation() {
        assert_eq!([3.3, 2.0, 1.6, 0.9, 0.4, 0.01].map(attenuation), [0, 6, 6, 12, 18, 18]);
    }

    #[test]
    fn a_sweep_sets_one_output_or_both() {
        let (generator, sent) = fake(&["OK CH1 sine hz~200 atten=6\r\n", "OK CH2 sine\r\n", "OK CH1 sine hz~500\r\n"]);
        let mut s = Swept { generator, both: false };
        assert_eq!(s.set(200.0, true, 1.6).unwrap(), 200.0);
        s.both = true;
        assert_eq!(s.set(500.0, true, 3.3).unwrap(), 500.0);
        assert_eq!(*sent.locked(), ["sine 1 200 atten=6\n", "sine 2 500 atten=0\n", "sine 1 500 atten=0\n"]);
    }
}

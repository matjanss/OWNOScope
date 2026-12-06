//! The test signal generator (`tools/siggen`) on its serial port: one command per
//! line, one answer line starting with OK or ERR.

use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant};

const NAME: &str = "owonscope-siggen";
const BAUD: u32 = 115_200;
/// Stopping a long pattern is the slowest command.
const ANSWER: Duration = Duration::from_secs(6);

pub struct Generator<P> {
    port: P,
    received: Vec<u8>,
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

impl Generator<Box<dyn serialport::SerialPort>> {
    pub fn open(path: &str) -> Result<Self, String> {
        let mut port = serialport::new(path, BAUD)
            .timeout(Duration::from_millis(50))
            .open()
            .map_err(|e| format!("could not open {path}: {e}"))?;
        // These lines reset ESP32 boards. Releasing RTS first avoids that.
        let _ = port.write_request_to_send(false);
        let _ = port.write_data_terminal_ready(false);
        let mut generator = Generator::new(port);
        generator.greet(Duration::from_secs(5))?;
        Ok(generator)
    }
}

impl<P: Read + Write> Generator<P> {
    pub fn new(port: P) -> Self {
        Generator { port, received: Vec::new() }
    }

    /// Wait until the generator says who it is; it may still be starting.
    pub fn greet(&mut self, patience: Duration) -> Result<(), String> {
        let start = Instant::now();
        let mut last = String::new();
        while start.elapsed() < patience {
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
        let mut chunk = [0u8; 256];
        self.received.clear();
        self.port.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
        let start = Instant::now();
        loop {
            while let Some(end) = self.received.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.received.drain(..=end).collect();
                let text = String::from_utf8_lossy(&line);
                let text = text.trim();
                if let Some(rest) = text.strip_prefix("OK") {
                    return Ok(rest.trim().to_string());
                }
                if let Some(why) = text.strip_prefix("ERR") {
                    return Err(why.trim().to_string());
                }
                // Anything else is chatter from starting up.
            }
            if start.elapsed() > patience {
                return Err("no answer".into());
            }
            match self.port.read(&mut chunk) {
                Ok(n) => self.received.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(e) => return Err(e.to_string()),
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Answers each command line with the next prepared reply.
    struct Fake {
        replies: VecDeque<&'static str>,
        pending: Vec<u8>,
        sent: Vec<String>,
    }

    impl Read for Fake {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.pending.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            // In small pieces, as a serial port delivers them.
            let n = self.pending.len().min(3).min(buffer.len());
            buffer[..n].copy_from_slice(&self.pending[..n]);
            self.pending.drain(..n);
            Ok(n)
        }
    }

    impl Write for Fake {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.sent.push(String::from_utf8_lossy(data).into_owned());
            self.pending.extend(self.replies.pop_front().unwrap_or_default().bytes());
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn fake(replies: &[&'static str]) -> Generator<Fake> {
        Generator::new(Fake { replies: replies.iter().copied().collect(), pending: Vec::new(), sent: Vec::new() })
    }

    #[test]
    fn answers_are_found_among_start_up_chatter() {
        let mut g = fake(&["rst:0x1 (POWERON)\r\nREADY owonscope-siggen 1\r\nOK owonscope-siggen 1\r\n"]);
        g.greet(Duration::from_secs(1)).unwrap();
        assert_eq!(g.port.sent, ["id\n"]);
        let mut g = fake(&["OK CH1 square hz=1000.0000 duty=50.0000\r\n", "ERR 0 to 3.3 V\r\n"]);
        assert_eq!(g.command("square 1 1000").unwrap(), "CH1 square hz=1000.0000 duty=50.0000");
        assert!(g.command("dc 1 9").unwrap_err().ends_with("0 to 3.3 V"));
    }

    #[test]
    fn another_program_on_the_board_is_noticed() {
        let mut g = fake(&["{\"error\":\"unknown\"}\r\n"]);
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
}

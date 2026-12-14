//! The JDS6600 (and its relatives) on its serial line: lines such as
//! `:w23=100000,0.`, ended by CR LF and answered by `:ok`.

use std::time::Duration;

use super::Source;
use crate::clock;
use crate::link::MessageLink;
use crate::transport;

const BAUD: u32 = 115_200;
/// How long the generator may take to answer.
const ANSWER: Duration = Duration::from_secs(3);

pub struct Jds6600<L = Box<dyn MessageLink>>(L);

impl Jds6600 {
    pub fn open(port: &str) -> Result<Self, String> {
        if port.trim().is_empty() {
            return Err("give the generator's serial port".into());
        }
        let link = transport::open_serial(port.trim(), BAUD, false, clock::system())?.with_end(b"\r\n");
        Jds6600::new(Box::new(link) as Box<dyn MessageLink>)
    }
}

impl<L: MessageLink> Jds6600<L> {
    /// `link` must end its messages with CR LF.
    pub fn new(link: L) -> Result<Self, String> {
        let mut me = Jds6600(link);
        // Register 0 holds the model.
        let answer = me.exchange(":r00=0.")?;
        if !answer.starts_with(":r00=") {
            return Err(format!("this does not answer like a JDS6600: \"{answer}\""));
        }
        Ok(me)
    }

    fn exchange(&mut self, command: &str) -> Result<String, String> {
        self.0.send(command.as_bytes(), ANSWER)?;
        let answer = self.0.receive(ANSWER).map_err(|e| format!("generator: {e}"))?;
        Ok(String::from_utf8_lossy(&answer).trim().to_string())
    }

    fn write(&mut self, command: &str) -> Result<(), String> {
        match self.exchange(command)? {
            answer if answer == ":ok" => Ok(()),
            answer => Err(format!("the generator answered \"{answer}\" to \"{command}\"")),
        }
    }
}

impl<L: MessageLink> Source for Jds6600<L> {
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String> {
        // Channel 1: waveform (0 sine, 1 square), amplitude in millivolts, offset
        // (1000 is none), frequency in hundredths of a hertz.
        self.write(&format!(":w21={}.", if sine { 0 } else { 1 }))?;
        self.write(&format!(":w25={:.0}.", level * 1000.0))?;
        self.write(":w27=1000.")?;
        let hundredths = (hz * 100.0).round();
        self.write(&format!(":w23={hundredths:.0},0."))?;
        // Which outputs are on: CH1, and not CH2.
        self.write(":w20=1,0.")?;
        Ok(hundredths / 100.0)
    }

    fn off(&mut self) -> Result<(), String> {
        self.write(":w20=0,0.")
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake;
    use super::*;
    use crate::clock::Stepping;
    use crate::lock::Locked;

    #[test]
    fn a_jds6600_gets_its_registers() {
        let (link, sent) = fake::link(
            &[":r00=60.\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n", ":ok\r\n"],
            false,
            Stepping::new(0.0),
        );
        let mut g = Jds6600::new(link.with_end(b"\r\n")).unwrap();
        assert_eq!(g.set(257.864, false, 1.5).unwrap(), 257.86);
        g.off().unwrap();
        let sent = sent.locked().clone();
        assert_eq!(
            sent,
            [":r00=0.", ":w21=1.", ":w25=1500.", ":w27=1000.", ":w23=25786,0.", ":w20=1,0.", ":w20=0,0."]
                .map(|c| format!("{c}\r\n"))
        );
        let (silent, _) = fake::link(&["hello\r\n"], false, Stepping::new(0.0));
        assert!(Jds6600::new(silent).is_err());
    }
}

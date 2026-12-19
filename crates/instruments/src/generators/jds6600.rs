//! The JDS6600 (and its relatives) on its serial line: lines such as
//! `:w23=100000,0.`, ended by CR LF and answered by `:ok`.

use std::time::Duration;

use super::{Shape, Signal, Source, Wave};
use crate::clock;
use crate::link::MessageLink;
use crate::transport;

const BAUD: u32 = 115_200;
/// How long the generator may take to answer.
const ANSWER: Duration = Duration::from_secs(3);

pub struct Jds6600<L = Box<dyn MessageLink>> {
    link: L,
    /// The same goes to the second output.
    both: bool,
}

impl Jds6600 {
    pub fn open(port: &str, both: bool) -> Result<Self, String> {
        if port.trim().is_empty() {
            return Err("give the generator's serial port".into());
        }
        let link = transport::open_serial(port.trim(), BAUD, false, clock::system())?.with_end(b"\r\n");
        Jds6600::new(Box::new(link) as Box<dyn MessageLink>, both)
    }
}

impl<L: MessageLink> Jds6600<L> {
    /// `link` must end its messages with CR LF.
    pub fn new(link: L, both: bool) -> Result<Self, String> {
        let mut me = Jds6600 { link, both };
        // Register 0 holds the model.
        let answer = me.exchange(":r00=0.")?;
        if !answer.starts_with(":r00=") {
            return Err(format!("this does not answer like a JDS6600: \"{answer}\""));
        }
        Ok(me)
    }

    fn exchange(&mut self, command: &str) -> Result<String, String> {
        self.link.send(command.as_bytes(), ANSWER)?;
        let answer = self.link.receive(ANSWER).map_err(|e| format!("generator: {e}"))?;
        Ok(String::from_utf8_lossy(&answer).trim().to_string())
    }

    fn write(&mut self, command: &str) -> Result<(), String> {
        match self.exchange(command)? {
            answer if answer == ":ok" => Ok(()),
            answer => Err(format!("the generator answered \"{answer}\" to \"{command}\"")),
        }
    }
}

/// Its number for a shape. It has no ramps and one noise.
fn waveform(shape: Shape) -> u32 {
    match shape {
        Shape::Square => 1,
        Shape::Pulse => 2,
        Shape::Triangle => 3,
        Shape::Dc => 6,
        Shape::Noise | Shape::PinkNoise => 11,
        _ => 0,
    }
}

/// Points in a wave of its own, each from 0 to 16383.
pub const WAVE_POINTS: usize = 2048;
/// The number of the first wave of its own.
const FIRST_OWN: u32 = 36;

/// The line that stores a wave in the first place of its own. From users' descriptions
/// of the protocol; not tried on one.
fn wave_line(wave: &Wave) -> String {
    let points: Vec<String> =
        wave.points(WAVE_POINTS).iter().map(|v| format!("{:.0}", (v.clamp(-1.0, 1.0) + 1.0) * 8191.5)).collect();
    format!(":a01={}.", points.join(","))
}

impl<L: MessageLink> Source for Jds6600<L> {
    fn arbitrary(&mut self, s: &Signal, wave: &Wave) -> Result<f64, String> {
        self.write(&wave_line(wave))?;
        let hundredths = (s.hz * 100.0).round();
        let channels: &[u32] = if self.both { &[0, 1] } else { &[0] };
        for &c in channels {
            self.write(&format!(":w{}={FIRST_OWN}.", 21 + c))?;
            self.write(&format!(":w{}={:.0}.", 25 + c, s.level * 1000.0))?;
            self.write(&format!(":w{}={:.0}.", 27 + c, 1000.0 + s.offset * 100.0))?;
            self.write(&format!(":w{}={hundredths:.0},0.", 23 + c))?;
        }
        self.write(&format!(":w20=1,{}.", u8::from(self.both)))?;
        Ok(hundredths / 100.0)
    }

    fn set(&mut self, s: &Signal) -> Result<f64, String> {
        // Registers in pairs, the first for channel 1: waveform, frequency in hundredths
        // of a hertz, amplitude in millivolts, offset (1000 is none, a volt is 100),
        // duty in thousandths; 31 is the second channel's phase in tenths of a degree.
        // From makers' and users' descriptions; not tried on one.
        let hundredths = (s.hz * 100.0).round();
        let duty = s.high_percent();
        let shaped = matches!(s.shape, Shape::Square | Shape::Pulse) && (duty - 50.0).abs() > 1e-9;
        let channels: &[u32] = if self.both { &[0, 1] } else { &[0] };
        for &c in channels {
            self.write(&format!(":w{}={}.", 21 + c, waveform(s.shape)))?;
            self.write(&format!(":w{}={:.0}.", 25 + c, s.level * 1000.0))?;
            self.write(&format!(":w{}={:.0}.", 27 + c, 1000.0 + s.offset * 100.0))?;
            if shaped {
                self.write(&format!(":w{}={:.0}.", 29 + c, duty * 10.0))?;
            }
            self.write(&format!(":w{}={hundredths:.0},0.", 23 + c))?;
        }
        if self.both {
            self.write(&format!(":w31={:.0}.", s.phase.rem_euclid(360.0) * 10.0))?;
        }
        // Which outputs are on.
        self.write(&format!(":w20=1,{}.", u8::from(self.both)))?;
        Ok(if s.shape.periodic() { hundredths / 100.0 } else { s.hz })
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
        let mut g = Jds6600::new(link.with_end(b"\r\n"), false).unwrap();
        let square = Signal { hz: 257.864, level: 1.5, ..Signal::default() };
        assert_eq!(g.set(&square).unwrap(), 257.86);
        g.off().unwrap();
        let sent = sent.locked().clone();
        assert_eq!(
            sent,
            [":r00=0.", ":w21=1.", ":w25=1500.", ":w27=1000.", ":w23=25786,0.", ":w20=1,0.", ":w20=0,0."]
                .map(|c| format!("{c}\r\n"))
        );
        let (silent, _) = fake::link(&["hello\r\n"], false, Stepping::new(0.0));
        assert!(Jds6600::new(silent, false).is_err());
    }

    #[test]
    fn a_wave_of_its_own_is_stored_and_chosen() {
        let wave = Wave::new(&[0.0, 1.0], 1.0).unwrap();
        let line = wave_line(&wave);
        assert!(line.starts_with(":a01=0,"));
        // Down from the top by one step of the 2048, at the end of the period.
        assert!(line.ends_with(",16."), "{line}");
        assert_eq!(line.matches(',').count(), WAVE_POINTS - 1);
    }
}

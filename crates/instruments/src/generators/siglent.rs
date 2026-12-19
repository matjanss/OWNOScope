//! A Siglent SDG over SCPI: a raw socket on the LAN (port 5025) or, on Linux, its
//! USBTMC device file.

use std::time::Duration;

use super::{Shape, Signal, Source, Wave};
use crate::client::{self, Client};
use crate::clock;
use crate::transport::{Address, SCPI_PORT};

/// How long the generator may take to answer.
const ANSWER: Duration = Duration::from_secs(3);

pub struct Siglent {
    client: Client,
    /// The same goes to the second output.
    both: bool,
    /// It was switched on.
    second: bool,
}

impl Siglent {
    /// Open the generator at `address` (a host, `host:port`, or a device file; on Linux
    /// `/dev/usbtmc0` when it is empty).
    pub fn open(address: &str, both: bool) -> Result<Self, String> {
        let address = match address.trim() {
            "" if cfg!(target_os = "linux") => "/dev/usbtmc0",
            "" => return Err("give the generator's network address".into()),
            a => a,
        };
        let open = client::to(Address::parse(address, SCPI_PORT)?, clock::system());
        Siglent::new(Client::new(open, clock::system(), ANSWER)?, both)
    }

    pub fn new(mut client: Client, both: bool) -> Result<Self, String> {
        let id = client.again_if_lost(Client::identify)?;
        if !id.model.to_uppercase().contains("SDG") {
            return Err(format!("this is not a Siglent SDG: it says \"{},{}\"", id.maker, id.model));
        }
        Ok(Siglent { client, both, second: false })
    }

    /// A command that is not answered, on a new connection if the old one was lost.
    fn send(&mut self, command: &str) -> Result<(), String> {
        Ok(self.client.again_if_lost(|c| c.send(command))?)
    }
}

/// The frequency in an answer to `C1:BSWV?`, such as `...,FRQ,1000HZ,...`.
fn frequency(answer: &str) -> Result<f64, String> {
    let mut words = answer.split([',', ' ']);
    words
        .find(|w| *w == "FRQ")
        .and_then(|_| words.next())
        .and_then(|v| v.trim_end_matches(['H', 'Z', 'h', 'z']).parse().ok())
        .ok_or_else(|| format!("no frequency in the generator's answer \"{answer}\""))
}

/// What one channel is told. From the maker's programming guide; not tried on one.
fn basic_wave(channel: u32, s: &Signal) -> String {
    let (hz, level, offset) = (s.hz, s.level, s.offset);
    let head = format!("C{channel}:BSWV WVTP");
    let phase = if channel == 2 && s.shape.periodic() && s.phase != 0.0 {
        format!(",PHSE,{}", s.phase.rem_euclid(360.0))
    } else {
        String::new()
    };
    let shaped = |name: &str, more: String| format!("{head},{name},FRQ,{hz},AMP,{level},OFST,{offset}{more}{phase}");
    let ramp = |symmetry: u32| shaped("RAMP", format!(",SYM,{symmetry}"));
    match s.shape {
        Shape::Square if (s.duty - 50.0).abs() > 1e-9 => shaped("SQUARE", format!(",DUTY,{}", s.high_percent())),
        Shape::Square => shaped("SQUARE", String::new()),
        Shape::Pulse => shaped("PULSE", format!(",WIDTH,{},RISE,{},FALL,{}", s.width, s.rise, s.fall)),
        Shape::Triangle => ramp(50),
        Shape::RampUp => ramp(100),
        Shape::RampDown => ramp(0),
        Shape::Dc => format!("{head},DC,OFST,{offset}"),
        // Its noise is given by its spread; six of them are about peak to peak.
        Shape::Noise | Shape::PinkNoise => format!("{head},NOISE,STDEV,{},MEAN,{offset}", level / 6.0),
        // A wave goes through `arbitrary`, never through here.
        Shape::Sine | Shape::Floating | Shape::Arbitrary => shaped("SINE", String::new()),
    }
}

/// How many points of a wave it takes (the X-E series: 16 k; fewer is quicker to send).
pub const WAVE_POINTS: usize = 8192;
/// The name the wave is stored under.
const WAVE_NAME: &str = "OWNO";

/// The command that stores a wave on channel `channel`: 16-bit signed samples, least
/// significant byte first, after the words. From the maker's programming guide; not
/// tried on one.
fn wave_data(channel: u32, s: &Signal, wave: &Wave) -> Vec<u8> {
    let head = format!(
        "C{channel}:WVDT WVNM,{WAVE_NAME},TYPE,8,FREQ,{},AMPL,{},OFST,{},PHASE,0,WAVEDATA,",
        s.hz, s.level, s.offset
    );
    let mut bytes = head.into_bytes();
    for v in wave.points(WAVE_POINTS) {
        bytes.extend(((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    bytes.push(b'\n');
    bytes
}

impl Source for Siglent {
    fn arbitrary(&mut self, s: &Signal, wave: &Wave) -> Result<f64, String> {
        let channels: &[u32] = if self.both { &[1, 2] } else { &[1] };
        for &c in channels {
            let data = wave_data(c, s, wave);
            Ok::<_, String>(self.client.again_if_lost(|cl| cl.send_bytes(&data))?)?;
            self.send(&format!("C{c}:ARWV NAME,{WAVE_NAME}"))?;
            self.send(&format!("C{c}:OUTP ON"))?;
        }
        if !self.both && self.second {
            self.send("C2:OUTP OFF")?;
        }
        self.second = self.both;
        // The answer also says that the commands before it have been taken.
        self.client.again_if_lost(|c| c.ask("C1:BSWV?"))?;
        Ok(s.hz)
    }

    fn set(&mut self, s: &Signal) -> Result<f64, String> {
        if self.both {
            self.send(&basic_wave(2, s))?;
            self.send("C2:OUTP ON")?;
        } else if self.second {
            self.send("C2:OUTP OFF")?;
        }
        self.second = self.both;
        self.send(&basic_wave(1, s))?;
        self.send("C1:OUTP ON")?;
        // The answer also says that the commands before it have been taken.
        let answer = self.client.again_if_lost(|c| c.ask("C1:BSWV?"))?;
        if s.shape.periodic() { frequency(&answer) } else { Ok(s.hz) }
    }

    fn off(&mut self) -> Result<(), String> {
        if std::mem::take(&mut self.second) {
            self.send("C2:OUTP OFF")?;
        }
        self.send("C1:OUTP OFF")
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake;
    use super::*;
    use crate::clock::Stepping;
    use crate::lock::Locked;

    fn client(link: impl crate::link::MessageLink + 'static, clock: &std::sync::Arc<Stepping>) -> Client {
        Client::new(client::once(Box::new(link)), clock.clone(), ANSWER).unwrap()
    }

    #[test]
    fn a_siglent_is_set_and_asked_what_it_does() {
        let clock = Stepping::new(0.0);
        let (link, sent) = fake::link(
            &[
                "Siglent Technologies,SDG1032X,SDG1XXXX,1.01\n",
                "C1:BSWV WVTP,SINE,FRQ,1000.5HZ,PERI,0.000999S,AMP,2V,OFST,0V\n",
            ],
            true,
            clock.clone(),
        );
        let mut g = Siglent::new(client(link, &clock), false).unwrap();
        let sine = Signal { shape: Shape::Sine, hz: 1000.5, level: 2.0, ..Signal::default() };
        assert_eq!(g.set(&sine).unwrap(), 1000.5);
        g.off().unwrap();
        assert_eq!(
            *sent.locked(),
            ["*IDN?\n", "C1:BSWV WVTP,SINE,FRQ,1000.5,AMP,2,OFST,0\n", "C1:OUTP ON\n", "C1:BSWV?\n", "C1:OUTP OFF\n"]
        );
        let (other, _) = fake::link(&["ACME,Multimeter,1\n"], true, clock.clone());
        assert!(Siglent::new(client(other, &clock), false).err().unwrap().contains("not a Siglent"));
        assert!(frequency("C1:BSWV WVTP,DC,OFST,0V").is_err());
    }

    #[test]
    fn each_shape_has_its_words() {
        let s = |shape| Signal { shape, level: 3.0, offset: 1.0, phase: 90.0, ..Signal::default() };
        assert_eq!(basic_wave(1, &s(Shape::RampUp)), "C1:BSWV WVTP,RAMP,FRQ,1000,AMP,3,OFST,1,SYM,100");
        assert_eq!(basic_wave(2, &s(Shape::Sine)), "C2:BSWV WVTP,SINE,FRQ,1000,AMP,3,OFST,1,PHSE,90");
        assert_eq!(basic_wave(1, &s(Shape::Dc)), "C1:BSWV WVTP,DC,OFST,1");
        assert_eq!(basic_wave(1, &s(Shape::Noise)), "C1:BSWV WVTP,NOISE,STDEV,0.5,MEAN,1");
        assert!(basic_wave(1, &s(Shape::Pulse)).contains(",WIDTH,0.0001,RISE,"));
    }

    #[test]
    fn a_wave_is_sent_as_16_bit_samples() {
        let wave = Wave::new(&[-1.0, 1.0], 1.0).unwrap();
        let s = Signal { shape: Shape::Arbitrary, hz: 50.0, level: 2.0, ..Signal::default() };
        let data = wave_data(1, &s, &wave);
        let head = b"C1:WVDT WVNM,OWNO,TYPE,8,FREQ,50,AMPL,2,OFST,0,PHASE,0,WAVEDATA,";
        assert!(data.starts_with(head));
        assert_eq!(data.len(), head.len() + 2 * WAVE_POINTS + 1);
        assert_eq!(data[head.len()..head.len() + 2], (-32767i16).to_le_bytes());
        assert_eq!(*data.last().unwrap(), b'\n');
    }
}

//! A Siglent SDG over SCPI: a raw socket on the LAN (port 5025) or, on Linux, its
//! USBTMC device file.

use std::time::Duration;

use super::Source;
use crate::client::{self, Client};
use crate::clock;
use crate::transport::{Address, SCPI_PORT};

/// How long the generator may take to answer.
const ANSWER: Duration = Duration::from_secs(3);

pub struct Siglent(Client);

impl Siglent {
    /// Open the generator at `address` (a host, `host:port`, or a device file; on Linux
    /// `/dev/usbtmc0` when it is empty).
    pub fn open(address: &str) -> Result<Self, String> {
        let address = match address.trim() {
            "" if cfg!(target_os = "linux") => "/dev/usbtmc0",
            "" => return Err("give the generator's network address".into()),
            a => a,
        };
        let open = client::to(Address::parse(address, SCPI_PORT)?, clock::system());
        Siglent::new(Client::new(open, clock::system(), ANSWER)?)
    }

    pub fn new(mut client: Client) -> Result<Self, String> {
        let id = client.again_if_lost(Client::identify)?;
        if !id.model.to_uppercase().contains("SDG") {
            return Err(format!("this is not a Siglent SDG: it says \"{},{}\"", id.maker, id.model));
        }
        Ok(Siglent(client))
    }

    /// A command that is not answered, on a new connection if the old one was lost.
    fn send(&mut self, command: &str) -> Result<(), String> {
        Ok(self.0.again_if_lost(|c| c.send(command))?)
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

impl Source for Siglent {
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String> {
        let wave = if sine { "SINE" } else { "SQUARE" };
        self.send(&format!("C1:BSWV WVTP,{wave},FRQ,{hz},AMP,{level},OFST,0"))?;
        self.send("C1:OUTP ON")?;
        // The answer also says that the commands before it have been taken.
        frequency(&self.0.again_if_lost(|c| c.ask("C1:BSWV?"))?)
    }

    fn off(&mut self) -> Result<(), String> {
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
        let mut g = Siglent::new(client(link, &clock)).unwrap();
        assert_eq!(g.set(1000.5, true, 2.0).unwrap(), 1000.5);
        g.off().unwrap();
        assert_eq!(
            *sent.locked(),
            ["*IDN?\n", "C1:BSWV WVTP,SINE,FRQ,1000.5,AMP,2,OFST,0\n", "C1:OUTP ON\n", "C1:BSWV?\n", "C1:OUTP OFF\n"]
        );
        let (other, _) = fake::link(&["ACME,Multimeter,1\n"], true, clock.clone());
        assert!(Siglent::new(client(other, &clock)).err().unwrap().contains("not a Siglent"));
        assert!(frequency("C1:BSWV WVTP,DC,OFST,0V").is_err());
    }
}

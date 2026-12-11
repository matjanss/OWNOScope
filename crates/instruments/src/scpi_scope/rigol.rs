//! Rigol's DS1000Z and MSO1000Z. Written from the programming guide (MSO1000Z/DS1000Z,
//! Dec. 2015) and the answers an owner's DS1104Z gave.
//!
//! - Volts include the scope's probe factor (`:CHANnel1:PROBe?`), which is taken out.
//! - The offset is the voltage added to the signal: the centre line shows minus it.
//! - The timebase offset is the time of the screen's centre after the trigger.
//! - The samples are the screen's, 1,200 bytes over its 12 divisions (`:WAVeform:MODE
//!   NORMal`), scaled by the preamble: `volts = (byte - yorigin - yreference) ×
//!   yincrement`, the first at `xorigin` seconds from the trigger.
//! - Just after `:SINGle` the trigger's state may still say `STOP` from before: that is
//!   believed once it has said something else, or a screen's time has passed.

use super::*;
use crate::scope::Samples;

/// Time after arming past which `STOP` is believed, besides the screen's 12 divisions.
const SETTLE: f64 = 0.3;

pub(super) struct Rigol {
    attn: [f64; 2],
    /// The state has been other than `STOP` since arming.
    busy: bool,
}

impl Default for Rigol {
    fn default() -> Self {
        Rigol { attn: [1.0; 2], busy: false }
    }
}

impl CommandSet for Rigol {
    fn capabilities(&self) -> Capabilities {
        base_capabilities(0.5, [2.0, 100.0], 5.0, 1200)
    }

    fn greet(&mut self, io: &mut Io) -> Result<()> {
        // Errors left from before are not this program's.
        io.write("*CLS")?;
        io.write(":TIMebase:MODE MAIN")?;
        io.write(":ACQuire:TYPE NORMal")?;
        io.write(":CHANnel1:INVert OFF")?;
        io.write(":CHANnel2:INVert OFF")
    }

    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            self.attn[c] = io.number(&format!(":CHANnel{n}:PROBe?"))?;
            let attn = self.attn[c];
            io.write(&format!(":CHANnel{n}:DISPlay {}", u8::from(ch.on)))?;
            let coupling = match ch.coupling {
                Coupling::DC => "DC",
                Coupling::AC => "AC",
                Coupling::Ground => "GND",
            };
            io.write(&format!(":CHANnel{n}:COUPling {coupling}"))?;
            io.write(&format!(":CHANnel{n}:SCALe {:E}", ch.volts_per_div * attn))?;
            io.write(&format!(":CHANnel{n}:OFFSet {:E}", -ch.offset * attn))?;
        }
        let tdiv = tdiv_of(want.sample_rate);
        io.write(&format!(":TIMebase:MAIN:SCALe {tdiv:E}"))?;
        io.write(&format!(":TIMebase:MAIN:OFFSet {:E}", (0.5 - want.trigger_at) * DIVS * tdiv))?;
        if let TriggerOn::Channel { channel, condition } = want.trigger.on {
            io.write(":TRIGger:MODE EDGE")?;
            io.write(&format!(":TRIGger:EDGe:SOURce CHANnel{}", channel + 1))?;
            let slope = if condition.slope == Slope::Rising { "POSitive" } else { "NEGative" };
            io.write(&format!(":TRIGger:EDGe:SLOPe {slope}"))?;
            io.write(&format!(":TRIGger:EDGe:LEVel {:E}", condition.level * self.attn[channel]))?;
        }
        io.settle()
    }

    fn read(&mut self, io: &mut Io, trigger: usize) -> Result<Read> {
        let mut channels = Vec::new();
        for (c, &attn) in self.attn.iter().enumerate() {
            let n = c + 1;
            let on = matches!(io.ask(&format!(":CHANnel{n}:DISPlay?"))?.as_str(), "1" | "ON");
            let coupling = match io.ask(&format!(":CHANnel{n}:COUPling?"))?.as_str() {
                "GND" => Coupling::Ground,
                "AC" => Coupling::AC,
                _ => Coupling::DC,
            };
            let volts_per_div = io.number(&format!(":CHANnel{n}:SCALe?"))? / attn;
            let offset = -io.number(&format!(":CHANnel{n}:OFFSet?"))? / attn;
            channels.push(Channel { on, coupling, volts_per_div, offset });
        }
        let tdiv = io.number(":TIMebase:MAIN:SCALe?")?;
        let delay = io.number(":TIMebase:MAIN:OFFSet?")?;
        let level = io.number(":TRIGger:EDGe:LEVel?")? / self.attn[trigger];
        let slope = match io.ask(":TRIGger:EDGe:SLOPe?")?.starts_with("NEG") {
            true => Slope::Falling,
            false => Slope::Rising,
        };
        Ok(Read { channels, tdiv, delay, level, slope })
    }

    fn arm(&mut self, io: &mut Io) -> Result<()> {
        self.busy = false;
        io.write(":SINGle")
    }

    fn done(&mut self, io: &mut Io, since: f64, tdiv: f64) -> Result<bool> {
        let stopped = io.ask(":TRIGger:STATus?")? == "STOP";
        self.busy |= !stopped;
        Ok(stopped && (self.busy || since > SETTLE + 12.0 * tdiv))
    }

    fn force(&mut self, io: &mut Io) -> Result<()> {
        io.write(":TFORce")
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        io.write(":STOP")
    }

    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture> {
        let mut channels = Vec::new();
        let (mut rate, mut trigger_at) = (0.0, 0.0);
        for (c, ch) in setup.channels.iter().enumerate() {
            if !ch.on {
                channels.push(None);
                continue;
            }
            io.write(&format!(":WAVeform:SOURce CHANnel{}", c + 1))?;
            io.write(":WAVeform:MODE NORMal")?;
            io.write(":WAVeform:FORMat BYTE")?;
            let text = io.ask(":WAVeform:PREamble?")?;
            let p: Vec<f64> = text.split(',').filter_map(|w| w.trim().parse().ok()).collect();
            let &[_, _, _, _, x_inc, x_origin, x_reference, y_inc, y_origin, y_reference] = &p[..] else {
                return Err(Error::Failed(format!("Rigol: CH{}'s preamble reads \"{text}\"", c + 1)));
            };
            if !(x_inc > 0.0 && y_inc > 0.0) {
                return Err(Error::Failed(format!("Rigol: CH{}'s preamble reads \"{text}\"", c + 1)));
            }
            rate = 1.0 / x_inc;
            trigger_at = x_reference - x_origin / x_inc;
            let data = io.block(":WAVeform:DATA?")?;
            channels.push(Some(Samples {
                raw: data.iter().map(|&b| b as i16).collect(),
                volts_per_step: y_inc / self.attn[c],
                volts_at_zero: -(y_origin + y_reference) * y_inc / self.attn[c],
            }));
        }
        // With both channels off there is no preamble: say what was set.
        if rate == 0.0 {
            rate = setup.sample_rate;
        }
        Ok(Capture { frequency: vec![None; channels.len()], channels, sample_rate: rate, trigger_at, triggered: None })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::{self, Fake};
    use super::*;

    /// 1,200 points over 12 divisions of the 1 V square of 1 kHz, as the guide
    /// describes them.
    fn scope_says(fake: &mut Fake, text: &str) -> bool {
        let channel = || fake.values[":WAVeform:SOURce"].replace("CHANnel", ":CHANnel");
        let scaling = |channel: &str| {
            let scale = fake.value(&format!("{channel}:SCALe"));
            let offset = fake.value(&format!("{channel}:OFFSet"));
            (scale / 25.0, (offset / (scale / 25.0)).round())
        };
        let tdiv = || fake.value(":TIMebase:MAIN:SCALe");
        let x_origin = || fake.value(":TIMebase:MAIN:OFFSet") - 6.0 * tdiv();
        match text {
            ":TRIGger:STATus?" => fake.say("STOP"),
            ":WAVeform:PREamble?" => {
                let (y_inc, y_origin) = scaling(&channel());
                let answer = format!("0,0,1200,1,{:E},{:E},0,{y_inc:E},{y_origin},127", tdiv() / 100.0, x_origin());
                fake.say(&answer);
            }
            ":WAVeform:DATA?" => {
                let channel = channel();
                let (y_inc, y_origin) = scaling(&channel);
                let attn = fake.value(&format!("{channel}:PROBe"));
                let data: Vec<u8> = (0..1200)
                    .map(|i| {
                        let t = x_origin() + i as f64 * tdiv() / 100.0;
                        (fake::square(t) * attn / y_inc + y_origin + 127.0).round() as u8
                    })
                    .collect();
                let block = scpi::make_block(&data);
                fake.answers.push_back(block);
            }
            "*OPC?" => fake.say("1"),
            "SYST:ERR?" => fake.say("0,\"No error\""),
            _ => return false,
        }
        true
    }

    #[test]
    fn sets_and_captures_the_screen() {
        let report = include_str!("../../../../tests/data/scopes/rigol-ds1104z.txt");
        let mut fake = Fake::new(report, |a| a, scope_says);
        fake.values.insert(":CHANnel2:PROBe".into(), "1.000000e+00".into());
        fake.values.insert(":CHANnel1:PROBe".into(), "1.000000e+01".into());
        let said = fake::sets_and_captures(fake);
        assert!(said.contains(&":CHANnel1:SCALe 5E0".to_string()), "{said:?}");
        assert!(said.contains(&":CHANnel1:OFFSet -2.5E0".to_string()), "{said:?}");
        assert!(said.contains(&":TIMebase:MAIN:SCALe 5E-4".to_string()), "{said:?}");
        assert!(said.contains(&":SINGle".to_string()), "{said:?}");
    }
}

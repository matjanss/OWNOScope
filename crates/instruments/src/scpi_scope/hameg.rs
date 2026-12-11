//! Hameg's (and Rohde & Schwarz's) HMO. Written from the HMO3000 SCPI programmers
//! manual and the answers an owner's HMO3054 gave.
//!
//! - The offset is "subtracted" from the signal: the centre line shows it, with the
//!   trace's position left in the middle.
//! - `TIMebase:POSition` is taken to be the time of the screen's centre after the
//!   trigger (the reference point at 50 %). The manual does not say which way it
//!   counts: not tried.
//! - The samples are the screen's (`DATA:POINts DEFault`), unsigned bytes, scaled by
//!   `volts = byte × YINCrement + YORigin`; the header gives the first and last
//!   sample's time from the trigger and their number.
//! - Volts are taken to be at the probe's tip: the manual probe factor is set to 1,
//!   and the factor of a probe the scope recognises itself is taken out.

use super::*;
use crate::scope::Samples;

/// Time after arming past which a stopped state is believed, besides the screen.
const SETTLE: f64 = 0.3;

pub(super) struct Hameg {
    attn: [f64; 2],
    /// The state has been running since arming.
    busy: bool,
}

impl Default for Hameg {
    fn default() -> Self {
        Hameg { attn: [1.0; 2], busy: false }
    }
}

impl CommandSet for Hameg {
    fn capabilities(&self) -> Capabilities {
        base_capabilities(0.2, [2.0, 20.0], 5.0, 4800)
    }

    fn greet(&mut self, io: &mut Io) -> Result<()> {
        io.write("*CLS")?;
        for n in 1..=2 {
            io.write(&format!("PROBe{n}:SETup:ATTenuation:MANual 1"))?;
            let kind = io.try_ask(&format!("PROBe{n}:SETup:TYPE?"));
            if kind.is_some_and(|k| k != "NONE") {
                let attn = io.try_ask(&format!("PROBe{n}:SETup:ATTenuation?"));
                self.attn[n - 1] = attn.and_then(|a| scpi::number(&a)).filter(|&a| a > 0.0).unwrap_or(1.0);
            }
        }
        io.write("FORMat:DATA UINT,8")?;
        io.write("TIMebase:REFerence 50")
    }

    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            let attn = self.attn[c];
            io.write(&format!("CHANnel{n}:STATe {}", if ch.on { "ON" } else { "OFF" }))?;
            let coupling = match ch.coupling {
                Coupling::DC => "DCLimit",
                Coupling::AC => "ACLimit",
                Coupling::Ground => "GND",
            };
            io.write(&format!("CHANnel{n}:COUPling {coupling}"))?;
            io.write(&format!("CHANnel{n}:SCALe {:E}", ch.volts_per_div * attn))?;
            io.write(&format!("CHANnel{n}:POSition 0"))?;
            io.write(&format!("CHANnel{n}:OFFSet {:E}", ch.offset * attn))?;
            io.write(&format!("CHANnel{n}:DATA:POINts DEFault"))?;
        }
        let tdiv = tdiv_of(want.sample_rate);
        io.write(&format!("TIMebase:SCALe {tdiv:E}"))?;
        io.write(&format!("TIMebase:POSition {:E}", (0.5 - want.trigger_at) * DIVS * tdiv))?;
        if let TriggerOn::Channel { channel, condition } = want.trigger.on {
            let n = channel + 1;
            // The program forces a capture itself in its Auto sweep.
            io.write("TRIGger:A:MODE NORMal")?;
            io.write("TRIGger:A:TYPE EDGE")?;
            io.write(&format!("TRIGger:A:SOURce CH{n}"))?;
            let slope = if condition.slope == Slope::Rising { "POSitive" } else { "NEGative" };
            io.write(&format!("TRIGger:A:EDGE:SLOPe {slope}"))?;
            io.write(&format!("TRIGger:A:LEVel{n} {:E}", condition.level * self.attn[channel]))?;
        }
        io.settle()
    }

    fn read(&mut self, io: &mut Io, trigger: usize) -> Result<Read> {
        let mut channels = Vec::new();
        for (c, &attn) in self.attn.iter().enumerate() {
            let n = c + 1;
            let on = matches!(io.ask(&format!("CHANnel{n}:STATe?"))?.as_str(), "1" | "ON");
            let coupling = match io.ask(&format!("CHANnel{n}:COUPling?"))?.as_str() {
                "GND" => Coupling::Ground,
                a if a.starts_with("AC") => Coupling::AC,
                _ => Coupling::DC,
            };
            let volts_per_div = io.number(&format!("CHANnel{n}:SCALe?"))? / attn;
            let offset = io.number(&format!("CHANnel{n}:OFFSet?"))? / attn;
            channels.push(Channel { on, coupling, volts_per_div, offset });
        }
        let tdiv = io.number("TIMebase:SCALe?")?;
        let delay = io.number("TIMebase:POSition?")?;
        let level = io.number(&format!("TRIGger:A:LEVel{}?", trigger + 1))? / self.attn[trigger];
        let slope = match io.ask("TRIGger:A:EDGE:SLOPe?")?.starts_with("NEG") {
            true => Slope::Falling,
            false => Slope::Rising,
        };
        Ok(Read { channels, tdiv, delay, level, slope })
    }

    fn arm(&mut self, io: &mut Io) -> Result<()> {
        self.busy = false;
        io.write("SINGle")
    }

    fn done(&mut self, io: &mut Io, since: f64, tdiv: f64) -> Result<bool> {
        let state = io.ask("ACQuire:STATe?")?;
        let stopped = state.starts_with("STOP") || state.starts_with("COMP");
        self.busy |= !stopped;
        Ok(stopped && (self.busy || since > SETTLE + 12.0 * tdiv))
    }

    fn force(&mut self, io: &mut Io) -> Result<()> {
        io.write("*TRG")
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        io.write("STOP")
    }

    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture> {
        let mut channels = Vec::new();
        let (mut rate, mut trigger_at) = (0.0, 0.0);
        for (c, ch) in setup.channels.iter().enumerate() {
            if !ch.on {
                channels.push(None);
                continue;
            }
            let n = c + 1;
            let text = io.ask(&format!("CHANnel{n}:DATA:HEADer?"))?;
            let h: Vec<f64> = text.split(',').filter_map(|w| w.trim().parse().ok()).collect();
            let bad = || Error::Failed(format!("Hameg: CH{n}'s header reads \"{text}\""));
            // One value to a sample: two would be the lows and highs of peak detect.
            let &[first, last, count, 1.0] = &h[..] else { return Err(bad()) };
            if !(last > first && count > 1.0) {
                return Err(bad());
            }
            rate = (count - 1.0) / (last - first);
            trigger_at = -first * rate;
            let step = io.number(&format!("CHANnel{n}:DATA:YINCrement?"))?;
            let zero = io.number(&format!("CHANnel{n}:DATA:YORigin?"))?;
            let data = io.block(&format!("CHANnel{n}:DATA?"))?;
            channels.push(Some(Samples {
                raw: data.iter().map(|&b| b as i16).collect(),
                volts_per_step: step / self.attn[c],
                volts_at_zero: zero / self.attn[c],
            }));
        }
        // With both channels off there is no header: say what was set.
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

    /// 4,800 points over 12 divisions of the 1 V square of 1 kHz, as the manual
    /// describes them; the probe is one the scope does not recognise.
    fn scope_says(fake: &mut Fake, text: &str) -> bool {
        let times = |f: &Fake| {
            let (tdiv, centre) = (f.value("TIMebase:SCALe"), f.value("TIMebase:POSition"));
            let step = 12.0 * tdiv / 4800.0;
            (centre - 6.0 * tdiv, step)
        };
        // The screen's 8 divisions over the byte's range, from the lowest.
        let scaling = |f: &Fake, channel: &str| {
            let scale = f.value(&format!("{channel}:SCALe"));
            let offset = f.value(&format!("{channel}:OFFSet"));
            (scale / 25.0, offset - 128.0 * scale / 25.0)
        };
        let Some((channel, what)) = text.split_once(":DATA") else {
            match text {
                "ACQuire:STATe?" => fake.say("STOP"),
                "*OPC?" => fake.say("1"),
                "SYST:ERR?" => fake.say("0,\"No error\""),
                _ if text.ends_with(":SETup:TYPE?") => fake.say("NONE"),
                _ => return false,
            }
            return true;
        };
        if what.contains(' ') {
            return false;
        }
        let (first, step) = times(fake);
        match what {
            ":HEADer?" => {
                let answer = format!("{first:E},{:E},4800,1", first + 4799.0 * step);
                fake.say(&answer);
            }
            ":YINCrement?" => fake.say(&format!("{:E}", scaling(fake, channel).0)),
            ":YORigin?" => fake.say(&format!("{:E}", scaling(fake, channel).1)),
            "?" => {
                let (inc, origin) = scaling(fake, channel);
                let data: Vec<u8> =
                    (0..4800).map(|i| ((fake::square(first + i as f64 * step) - origin) / inc).round() as u8).collect();
                let block = scpi::make_block(&data);
                fake.answers.push_back(block);
            }
            _ => return false,
        }
        true
    }

    #[test]
    fn sets_and_captures_the_screen() {
        let report = include_str!("../../../../tests/data/scopes/hameg-hmo3054.txt");
        let fake = Fake::new(report, |a| a, scope_says);
        let said = fake::sets_and_captures(fake);
        assert!(said.contains(&"CHANnel1:SCALe 5E-1".to_string()), "{said:?}");
        assert!(said.contains(&"CHANnel1:OFFSet 2.5E-1".to_string()), "{said:?}");
        assert!(said.contains(&"TIMebase:SCALe 5E-4".to_string()), "{said:?}");
        assert!(said.contains(&"SINGle".to_string()), "{said:?}");
    }
}

//! Siglent's SDS1000X-E by their old commands (`TDIV`, `C1:VDIV`, `C1:WF?`). Written
//! from the answers two owners' SDS1104X-E gave and facts read in libsigrok and
//! scopehal (no code taken).
//!
//! - The scope's values include its own probe factor (`C1:ATTN?`), which is taken out,
//!   so that a `Setup` is in volts at the BNC as everywhere.
//! - A sample is a signed byte, 25 to a division: `volts = code / 25 × VDIV - OFST`.
//! - The screen is 14 divisions wide, the program's 10: the middle 10 are fetched,
//!   thinned to about 5,000 points. `TRDL` is the time of the screen's centre after
//!   the trigger.
//! - `INR?` says a capture was taken; reading it clears it.

use super::*;
use crate::scope::Samples;

/// Converter codes to a division.
const CODES_PER_DIV: f64 = 25.0;

pub(super) struct SiglentOld {
    /// Each channel's probe factor as set on the scope.
    attn: [f64; 2],
}

impl Default for SiglentOld {
    fn default() -> Self {
        SiglentOld { attn: [1.0; 2] }
    }
}

impl CommandSet for SiglentOld {
    fn capabilities(&self) -> Capabilities {
        base_capabilities(0.2, [2.0, 20.0], 4.0, RECORD)
    }

    fn greet(&mut self, io: &mut Io) -> Result<()> {
        io.write("CHDR OFF")?;
        io.write("ACQW SAMPLING")
    }

    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            self.attn[c] = io.number(&format!("C{n}:ATTN?"))?;
            let attn = self.attn[c];
            io.write(&format!("C{n}:TRA {}", if ch.on { "ON" } else { "OFF" }))?;
            let coupling = match ch.coupling {
                Coupling::DC => "D1M",
                Coupling::AC => "A1M",
                Coupling::Ground => "GND",
            };
            io.write(&format!("C{n}:CPL {coupling}"))?;
            io.write(&format!("C{n}:VDIV {:E}V", ch.volts_per_div * attn))?;
            io.write(&format!("C{n}:OFST {:E}V", -ch.offset * attn))?;
        }
        let tdiv = tdiv_of(want.sample_rate);
        io.write(&format!("TDIV {tdiv:E}S"))?;
        io.write(&format!("TRDL {:E}S", (0.5 - want.trigger_at) * DIVS * tdiv))?;
        if let TriggerOn::Channel { channel, condition } = want.trigger.on {
            let n = channel + 1;
            io.write(&format!("TRSE EDGE,SR,C{n},HT,OFF"))?;
            io.write(&format!("C{n}:TRLV {:E}V", condition.level * self.attn[channel]))?;
            let slope = if condition.slope == Slope::Rising { "POS" } else { "NEG" };
            io.write(&format!("C{n}:TRSL {slope}"))?;
        }
        Ok(())
    }

    fn read(&mut self, io: &mut Io, trigger: usize) -> Result<Read> {
        let mut channels = Vec::new();
        for (c, &attn) in self.attn.iter().enumerate() {
            let n = c + 1;
            let on = io.ask(&format!("C{n}:TRA?"))?.ends_with("ON");
            let coupling = match io.ask(&format!("C{n}:CPL?"))? {
                a if a.ends_with("GND") => Coupling::Ground,
                a if a.contains("A1M") || a.contains("A50") => Coupling::AC,
                _ => Coupling::DC,
            };
            let volts_per_div = io.number(&format!("C{n}:VDIV?"))? / attn;
            let offset = -io.number(&format!("C{n}:OFST?"))? / attn;
            channels.push(Channel { on, coupling, volts_per_div, offset });
        }
        let tdiv = io.number("TDIV?")?;
        let delay = io.number("TRDL?")?;
        let n = trigger + 1;
        let level = io.number(&format!("C{n}:TRLV?"))? / self.attn[trigger];
        let slope = match io.ask(&format!("C{n}:TRSL?"))? {
            a if a.ends_with("NEG") => Slope::Falling,
            _ => Slope::Rising,
        };
        Ok(Read { channels, tdiv, delay, level, slope })
    }

    fn arm(&mut self, io: &mut Io) -> Result<()> {
        // Reading clears the register, so that its next 1 is this capture's.
        io.ask("INR?")?;
        io.write("ARM")
    }

    fn done(&mut self, io: &mut Io, _since: f64, _tdiv: f64) -> Result<bool> {
        Ok(io.number("INR?")? as u32 & 1 != 0)
    }

    fn force(&mut self, io: &mut Io) -> Result<()> {
        io.write("FRTR")
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        io.write("STOP")
    }

    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture> {
        let rate = io.number("SARA?")?;
        let tdiv = io.number("TDIV?")?;
        let delay = io.number("TRDL?")?;
        let on = setup.channels.iter().position(|c| c.on);
        let (mut total, mut sparse, mut first, mut points) = (0.0, 1, 0, 0);
        if let Some(c) = on {
            total = io.number(&format!("SANU? C{}", c + 1))?;
            // The middle ten divisions.
            let window = (DIVS * tdiv * rate).min(total).round();
            first = ((total - window) / 2.0).round() as usize;
            sparse = ((window / RECORD as f64).round() as usize).max(1);
            points = (window as usize) / sparse;
            io.write(&format!("WFSU SP,{sparse},NP,{points},FP,{first}"))?;
        }
        let mut channels = Vec::new();
        for (c, ch) in setup.channels.iter().enumerate() {
            if !ch.on {
                channels.push(None);
                continue;
            }
            let data = io.block(&format!("C{}:WF? DAT2", c + 1))?;
            // The offset as the scope has it, not the one it was close to.
            let ofst = io.number(&format!("C{}:OFST?", c + 1))?;
            let vdiv = io.number(&format!("C{}:VDIV?", c + 1))?;
            channels.push(Some(Samples {
                raw: data.iter().take(points).map(|&b| b as i8 as i16).collect(),
                volts_per_step: vdiv / CODES_PER_DIV / self.attn[c],
                volts_at_zero: -ofst / self.attn[c],
            }));
        }
        // Seconds from the trigger to the first sample fetched.
        let start = delay - total / rate / 2.0 + first as f64 / rate;
        let sample_rate = rate / sparse as f64;
        Ok(Capture {
            frequency: vec![None; channels.len()],
            channels,
            sample_rate,
            trigger_at: -start * sample_rate,
            triggered: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::{self, Fake};
    use super::*;

    /// A scope made from what the real one answered, with a 1 V square of 1 kHz at
    /// CH1's BNC, rising at the trigger.
    fn scope_says(fake: &mut Fake, text: &str) -> bool {
        let rate = |f: &Fake| (14e6 / (14.0 * f.value("TDIV"))).min(1e9);
        if let Some(channel) = text.strip_suffix(":WF? DAT2") {
            let f: Vec<f64> = fake.values["WFSU"].split(',').filter_map(|w| w.parse().ok()).collect();
            let (sparse, points, first) = (f[0] as usize, f[1] as usize, f[2] as usize);
            let (rate, tdiv, delay) = (rate(fake), fake.value("TDIV"), fake.value("TRDL"));
            let attn = fake.value(&format!("{channel}:ATTN"));
            let (vdiv, ofst) = (fake.value(&format!("{channel}:VDIV")), fake.value(&format!("{channel}:OFST")));
            let total = (14.0 * tdiv * rate).round();
            let data: Vec<u8> = (0..points)
                .map(|i| {
                    let t = delay - total / rate / 2.0 + (first + i * sparse) as f64 / rate;
                    (((fake::square(t) * attn + ofst) / vdiv * 25.0).round() as i8) as u8
                })
                .collect();
            let mut out = b"DAT2,".to_vec();
            out.extend(scpi::make_block(&data));
            fake.answers.push_back(out);
            // The second line feed.
            fake.answers.push_back(vec![]);
        } else if text == "INR?" {
            fake.say("1");
        } else if text == "SARA?" {
            fake.say(&format!("{:E}", rate(fake)));
        } else if text.starts_with("SANU? ") {
            let n = (14.0 * fake.value("TDIV") * rate(fake)).round();
            fake.say(&format!("{n:E}pts"));
        } else {
            return false;
        }
        true
    }

    fn fake() -> Fake {
        let report = include_str!("../../../../tests/data/scopes/siglent-sds1104x-e.txt");
        // With CHDR OFF the header is gone.
        let mut fake = Fake::new(report, |a| a.split_once(' ').map_or(a, |(_, v)| v), scope_says);
        // Not asked in the report.
        fake.values.insert("C2:ATTN".into(), "10".into());
        fake
    }

    #[test]
    fn sets_and_captures_with_the_probe_factor_taken_out() {
        let said = fake::sets_and_captures(fake());
        assert!(said.contains(&"C1:VDIV 5E0V".to_string()), "{said:?}");
        assert!(said.contains(&"C1:OFST -2.5E0V".to_string()), "{said:?}");
        assert!(said.contains(&"TDIV 5E-4S".to_string()), "{said:?}");
    }
}

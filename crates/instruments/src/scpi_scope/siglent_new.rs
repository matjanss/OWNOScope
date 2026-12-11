//! Siglent's newer scopes by their `:CHANnel`/`:WAVeform` commands: SDS2000X Plus,
//! SDS800X HD and the other HD and larger models. Written from the programming guide
//! (SDS series, EN11D), the answers an owner's SDS2504X Plus and SDS814X HD gave, and
//! facts read in scopehal (no code taken). Only those two have been heard from.
//!
//! - Settings include the scope's own probe factor (`:CHANnel1:PROBe?`), which is taken
//!   out. The waveform's description (`:WAVeform:PREamble?`, a binary block) gives the
//!   scale and offset without it.
//! - `volts = code × vdiv / codes per division - offset`, the code a signed byte. The
//!   HD models give their codes per division for 12 or 16 bits: scaled to a byte.
//! - The memory depth is set small, so that a screen is quickly fetched; where a model
//!   has not got that depth, points are skipped.
//! - `:TIMebase:DELay` is taken as the time of the screen's centre after the trigger,
//!   as in the old commands. The guide contradicts itself on the sign: **a guess**.
//! - As on the Rigol, `Stop` just after arming may be the old one.

use super::*;
use crate::scope::Samples;

/// Time after arming past which `Stop` is believed, besides the screen's divisions.
const SETTLE: f64 = 0.3;
/// The smallest depth most of these have that holds a screen as the program wants it.
const DEPTH: &str = "10k";
/// The length of the waveform's description.
const PREAMBLE: usize = 346;

pub(super) struct SiglentNew {
    attn: [f64; 2],
    /// The state has been other than `Stop` since arming.
    busy: bool,
    /// A trigger has been forced since arming, and when `done` first saw that.
    forced: bool,
    forced_at: Option<f64>,
}

impl Default for SiglentNew {
    fn default() -> Self {
        SiglentNew { attn: [1.0; 2], busy: false, forced: false, forced_at: None }
    }
}

/// What the description of a waveform says of its bytes.
#[derive(Debug, PartialEq)]
struct Scale {
    volts_per_code: f64,
    /// Volts at code 0.
    volts_at_zero: f64,
}

/// Read the description; `None` for one that cannot be right, or of two-byte samples.
fn scale(d: &[u8]) -> Option<Scale> {
    if d.len() < PREAMBLE || !d.starts_with(b"WAVEDESC") || d[32..36] != [0; 4] {
        return None;
    }
    let float = |at: usize| f64::from(f32::from_le_bytes(d[at..at + 4].try_into().expect("four bytes")));
    let (vdiv, offset, mut codes) = (float(156), float(160), float(164));
    let bits = i16::from_le_bytes([d[172], d[173]]);
    // Given for more bits than a byte has: 7680 at 16 bits and 480 at 12 are 30.
    let for_a_byte = codes / f64::from(1u32 << (bits.clamp(8, 16) - 8));
    if for_a_byte >= 20.0 {
        codes = for_a_byte;
    }
    let right = vdiv > 0.0 && offset.is_finite() && (20.0..=500.0).contains(&codes);
    right.then(|| Scale { volts_per_code: vdiv / codes, volts_at_zero: -offset })
}

impl CommandSet for SiglentNew {
    fn capabilities(&self) -> Capabilities {
        base_capabilities(0.2, [2.0, 20.0], 4.0, RECORD)
    }

    fn greet(&mut self, io: &mut Io) -> Result<()> {
        // Errors left from before are not this program's.
        io.write("*CLS")?;
        io.write(":ACQuire:SEQuence OFF")?;
        io.write(":ACQuire:TYPE NORMal")?;
        io.write(&format!(":ACQuire:MDEPth {DEPTH}"))?;
        io.write(":WAVeform:WIDTh BYTE")?;
        for n in 1..=2 {
            io.write(&format!(":CHANnel{n}:INVert OFF"))?;
            io.write(&format!(":CHANnel{n}:UNIT V"))?;
        }
        io.settle()
    }

    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            self.attn[c] = io.number(&format!(":CHANnel{n}:PROBe?"))?;
            let attn = self.attn[c];
            io.write(&format!(":CHANnel{n}:SWITch {}", if ch.on { "ON" } else { "OFF" }))?;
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
        io.write(&format!(":TIMebase:SCALe {tdiv:E}"))?;
        io.write(&format!(":TIMebase:DELay {:E}", (0.5 - want.trigger_at) * DIVS * tdiv))?;
        if let TriggerOn::Channel { channel, condition } = want.trigger.on {
            io.write(":TRIGger:TYPE EDGE")?;
            io.write(&format!(":TRIGger:EDGE:SOURce C{}", channel + 1))?;
            let slope = if condition.slope == Slope::Rising { "RISing" } else { "FALLing" };
            io.write(&format!(":TRIGger:EDGE:SLOPe {slope}"))?;
            io.write(&format!(":TRIGger:EDGE:LEVel {:E}", condition.level * self.attn[channel]))?;
        }
        io.settle()
    }

    fn read(&mut self, io: &mut Io, trigger: usize) -> Result<Read> {
        let mut channels = Vec::new();
        for (c, &attn) in self.attn.iter().enumerate() {
            let n = c + 1;
            let on = matches!(io.ask(&format!(":CHANnel{n}:SWITch?"))?.as_str(), "ON" | "1");
            let coupling = match io.ask(&format!(":CHANnel{n}:COUPling?"))?.as_str() {
                "GND" => Coupling::Ground,
                "AC" => Coupling::AC,
                _ => Coupling::DC,
            };
            let volts_per_div = io.number(&format!(":CHANnel{n}:SCALe?"))? / attn;
            let offset = -io.number(&format!(":CHANnel{n}:OFFSet?"))? / attn;
            channels.push(Channel { on, coupling, volts_per_div, offset });
        }
        let tdiv = io.number(":TIMebase:SCALe?")?;
        let delay = io.number(":TIMebase:DELay?")?;
        let level = io.number(":TRIGger:EDGE:LEVel?")? / self.attn[trigger];
        let slope = match io.ask(":TRIGger:EDGE:SLOPe?")?.starts_with("FALL") {
            true => Slope::Falling,
            false => Slope::Rising,
        };
        Ok(Read { channels, tdiv, delay, level, slope })
    }

    fn arm(&mut self, io: &mut Io) -> Result<()> {
        (self.busy, self.forced, self.forced_at) = (false, false, None);
        io.write(":TRIGger:MODE SINGle")
    }

    fn done(&mut self, io: &mut Io, since: f64, tdiv: f64) -> Result<bool> {
        let stopped = io.ask(":TRIGger:STATus?")? == "Stop";
        self.busy |= !stopped;
        if self.forced && !stopped {
            // Should the forced capture not stop the scope by itself.
            let at = *self.forced_at.get_or_insert(since);
            if since - at > SETTLE + DIVS * tdiv {
                io.write(":TRIGger:STOP")?;
                self.forced_at = Some(since);
            }
        }
        Ok(stopped && (self.busy || since > SETTLE + DIVS * tdiv))
    }

    fn force(&mut self, io: &mut Io) -> Result<()> {
        // Once: asked again and again, it might never get its capture done.
        if std::mem::replace(&mut self.forced, true) {
            return Ok(());
        }
        io.write(":TRIGger:MODE FTRIG")
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        io.write(":TRIGger:STOP")
    }

    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture> {
        let rate = io.number(":ACQuire:SRATe?")?;
        let total = io.number(":ACQuire:POINts?")?.round();
        let delay = io.number(":TIMebase:DELay?")?;
        if !(rate > 0.0 && total >= 1.0) {
            return Err(Error::Failed(format!("Siglent: {total} points at {rate} samples a second")));
        }
        let sparse = ((total / RECORD as f64).round() as usize).max(1);
        let points = total as usize / sparse;
        io.write(":WAVeform:STARt 0")?;
        io.write(&format!(":WAVeform:INTerval {sparse}"))?;
        io.write(&format!(":WAVeform:POINt {points}"))?;
        let mut channels = Vec::new();
        for (c, ch) in setup.channels.iter().enumerate() {
            if !ch.on {
                channels.push(None);
                continue;
            }
            io.write(&format!(":WAVeform:SOURce C{}", c + 1))?;
            let description = io.block(":WAVeform:PREamble?")?;
            let Some(scale) = scale(&description) else {
                return Err(Error::Failed(format!(
                    "Siglent: CH{}'s waveform description is not understood (the log has it)",
                    c + 1
                )));
            };
            let data = io.block(":WAVeform:DATA?")?;
            channels.push(Some(Samples {
                raw: data.iter().take(points).map(|&b| b as i8 as i16).collect(),
                volts_per_step: scale.volts_per_code,
                volts_at_zero: scale.volts_at_zero,
            }));
        }
        // Seconds from the trigger to the first sample.
        let start = delay - total / rate / 2.0;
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

    const PLUS: &str = include_str!("../../../../tests/data/scopes/siglent-sds2504x-plus.txt");
    const HD: &str = include_str!("../../../../tests/data/scopes/siglent-sds814x-hd.txt");

    /// The block a question of the report was answered with.
    fn reported_block(question: &str) -> Vec<u8> {
        let rest = PLUS.split(&format!("{question} -> ")).nth(1).unwrap();
        let hex = rest.lines().skip(2).map_while(|line| {
            line.split_whitespace().map(|b| u8::from_str_radix(b, 16).ok()).collect::<Option<Vec<u8>>>()
        });
        let bytes: Vec<u8> = hex.flatten().collect();
        let start = bytes.windows(8).position(|w| w == b"WAVEDESC").unwrap();
        bytes[start..start + PREAMBLE].to_vec()
    }

    #[test]
    fn reads_the_real_description() {
        // 1 V/div, no offset, 30 codes a division, given as 7680 for 16 bits.
        let want = Some(Scale { volts_per_code: 1.0 / 30.0, volts_at_zero: -0.0 });
        assert_eq!(scale(&reported_block(":WAVeform:PREamble?")), want);
        assert_eq!(scale(&reported_block("C1:WF? DESC")), want);
        assert_eq!(scale(b"WAVEDESC"), None);
    }

    /// A description as the guide has it.
    fn description(vdiv: f64, offset: f64, codes: f64, bits: i16) -> Vec<u8> {
        let mut d = vec![0; PREAMBLE];
        d[..8].copy_from_slice(b"WAVEDESC");
        for (at, v) in [(156, vdiv), (160, offset), (164, codes)] {
            d[at..at + 4].copy_from_slice(&(v as f32).to_le_bytes());
        }
        d[172..174].copy_from_slice(&bits.to_le_bytes());
        d
    }

    #[test]
    fn codes_for_any_number_of_bits_come_to_a_byte() {
        for (codes, bits) in [(30.0, 8), (480.0, 12), (7680.0, 16), (30.0, 12)] {
            let s = scale(&description(2.0, 1.0, codes, bits)).unwrap();
            assert_eq!(s, Scale { volts_per_code: 2.0 / 30.0, volts_at_zero: -1.0 }, "{codes} {bits}");
        }
    }

    /// A scope made from what a real one answered, with the 1 V square of 1 kHz.
    fn scope_says(fake: &mut Fake, text: &str) -> bool {
        // The smallest depth, and no more than 1 GS/s.
        let rate = |f: &Fake| (10e3 / (10.0 * f.value(":TIMebase:SCALe"))).min(1e9);
        let points = |f: &Fake| (10.0 * f.value(":TIMebase:SCALe") * rate(f)).round();
        let channel = |f: &Fake| f.values[":WAVeform:SOURce"].replace('C', ":CHANnel");
        match text {
            ":TRIGger:STATus?" => fake.say("Stop"),
            ":ACQuire:SRATe?" => fake.say(&format!("{:E}", rate(fake))),
            ":ACQuire:POINts?" => fake.say(&format!("{:E}", points(fake))),
            ":WAVeform:PREamble?" => {
                let c = channel(fake);
                let attn = fake.value(&format!("{c}:PROBe"));
                let vdiv = fake.value(&format!("{c}:SCALe")) / attn;
                let offset = fake.value(&format!("{c}:OFFSet")) / attn;
                let block = scpi::make_block(&description(vdiv, offset, 7680.0, 16));
                fake.answers.push_back(block);
            }
            ":WAVeform:DATA?" => {
                let c = channel(fake);
                let attn = fake.value(&format!("{c}:PROBe"));
                let vdiv = fake.value(&format!("{c}:SCALe")) / attn;
                let offset = fake.value(&format!("{c}:OFFSet")) / attn;
                let (sparse, n) = (fake.value(":WAVeform:INTerval"), fake.value(":WAVeform:POINt") as usize);
                let first = fake.value(":TIMebase:DELay") - points(fake) / rate(fake) / 2.0;
                let data: Vec<u8> = (0..n)
                    .map(|i| {
                        let t = first + i as f64 * sparse / rate(fake);
                        (((fake::square(t) + offset) / vdiv * 30.0).round() as i8) as u8
                    })
                    .collect();
                let block = scpi::make_block(&data);
                fake.answers.push_back(block);
                // The second line feed.
                fake.answers.push_back(vec![]);
            }
            "*OPC?" => fake.say("1"),
            "SYST:ERR?" => fake.say("0,\"No error\""),
            _ => return false,
        }
        true
    }

    fn fake(report: &str) -> Fake {
        let mut fake = Fake::new(report, |a| a, scope_says);
        // Not asked in the reports.
        fake.values.insert(":CHANnel2:PROBe".into(), "1.00E+00".into());
        fake.values.insert(":CHANnel2:COUPling".into(), "DC".into());
        fake.values.insert(":CHANnel2:OFFSet".into(), "0".into());
        fake.values.insert(":CHANnel1:PROBe".into(), "1.00E+01".into());
        fake
    }

    #[test]
    fn sets_and_captures_with_the_probe_factor_taken_out() {
        for report in [PLUS, HD] {
            let said = fake::sets_and_captures(fake(report));
            assert!(said.contains(&":ACQuire:MDEPth 10k".to_string()), "{said:?}");
            assert!(said.contains(&":CHANnel1:SCALe 5E0".to_string()), "{said:?}");
            assert!(said.contains(&":CHANnel1:OFFSet -2.5E0".to_string()), "{said:?}");
            assert!(said.contains(&":TIMebase:SCALe 5E-4".to_string()), "{said:?}");
            assert!(said.contains(&":TRIGger:MODE SINGle".to_string()), "{said:?}");
        }
    }
}

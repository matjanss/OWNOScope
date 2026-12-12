//! Siglent's newer scopes by their `:CHANnel`/`:WAVeform` commands: SDS2000X Plus,
//! SDS800X HD and the other HD and larger models. Written from the programming guide
//! (SDS series, EN11G), the answers an owner's SDS2504X Plus and SDS814X HD gave, and
//! facts read in scopehal (no code taken). Only those two have been heard from, and
//! neither has sent a log.
//!
//! - Settings include the scope's own probe factor (`:CHANnel1:PROBe?`), which is taken
//!   out. The waveform's description (`:WAVeform:PREamble?`, a binary block) gives the
//!   scale and offset without it.
//! - `volts = code × vdiv / codes per division - offset`, the code a signed byte. The
//!   HD models give their codes per division for 12 or 16 bits: scaled to a byte.
//! - The HD models are read two bytes a sample, as the guide says they must be; a
//!   sample's code is then left-aligned in 16 bits.
//! - The memory depth is set small, so that a screen is quickly fetched; where a model
//!   has not got that depth, points are skipped.
//! - `:TIMebase:DELay` is taken as the time of the screen's centre after the trigger, as
//!   scopehal has it. The guide's versions contradict each other: the captures check it
//!   (`ScpiScope::see_delay`). It is counted from a reference point on the screen,
//!   which is set to the middle.
//! - `SINGle` stops a scope that is waiting already (scopehal), so it is stopped first.
//! - As on the Rigol, `Stop` just after arming may be the old one.
//! - Forcing is `:TRIGger:MODE FTRIG`, which older firmware has not got (it came with
//!   version E11D of the guide): the second time it is `AUTO`, then a stop.
//! - scopehal knows SDS2000X Plus firmware up to 1.3.9R6 to count a block's length in
//!   samples instead of bytes; with the one-byte samples asked for there it is the same.

use super::siglent_old::OFFSET;
use super::*;
use crate::scope::Samples;

/// Time after arming past which `Stop` is believed, besides the screen's divisions.
const SETTLE: f64 = 0.3;
/// The smallest depths that hold a screen as the program wants it. Which of them a
/// model has depends on how many channels are on.
const DEPTHS: [&str; 2] = ["10k", "20k"];
/// How far the trigger level reaches from the centre, in divisions.
const LEVEL_REACH: f64 = 4.1;
/// The length of the waveform's description.
const PREAMBLE: usize = 346;

pub(super) struct SiglentNew {
    /// A converter of more than 8 bits: two bytes a sample.
    words: bool,
    attn: [f64; 2],
    /// Whether the trigger level is sent with the probe factor.
    level_scaled: bool,
    /// The screen's centre, in seconds after the trigger, is the delay times this.
    sign: f64,
    /// The state has been other than `Stop` since arming.
    busy: bool,
    /// How often a trigger has been forced since arming, and when `done` first saw that.
    forces: u32,
    forced_at: Option<f64>,
}

impl SiglentNew {
    pub fn new(words: bool) -> SiglentNew {
        SiglentNew { words, attn: [1.0; 2], level_scaled: true, sign: 1.0, busy: false, forces: 0, forced_at: None }
    }

    /// Set the memory depth small, unless it is.
    fn set_depth(io: &mut Io) -> Result<()> {
        for depth in DEPTHS {
            let now = io.ask(":ACQuire:MDEPth?")?;
            if scpi::quantity(&now).is_some_and(|n| n <= 25e3 && n >= RECORD as f64) {
                break;
            }
            io.write(&format!(":ACQuire:MDEPth {depth}"))?;
        }
        // A model without one of them says so; that is no news.
        io.scpi.errors().map_err(fault)?;
        Ok(())
    }
}

/// What the description of a waveform says of its bytes.
#[derive(Debug, PartialEq)]
struct Scale {
    volts_per_code: f64,
    /// Volts at code 0.
    volts_at_zero: f64,
    /// Two bytes a sample.
    words: bool,
}

/// Read the description; `None` for one that cannot be right.
fn scale(d: &[u8]) -> Option<Scale> {
    if d.len() < PREAMBLE || !d.starts_with(b"WAVEDESC") {
        return None;
    }
    let words = match d[32..36] {
        [0, 0, 0, 0] => false,
        [1, 0, 0, 0] => true,
        // High byte first, which the program does not ask for.
        _ => return None,
    };
    let float = |at: usize| f64::from(f32::from_le_bytes(d[at..at + 4].try_into().expect("four bytes")));
    let (vdiv, offset, mut codes) = (float(156), float(160), float(164));
    let bits = i16::from_le_bytes([d[172], d[173]]);
    // Given for more bits than a byte has: 7680 at 16 bits and 480 at 12 are 30.
    let for_a_byte = codes / f64::from(1u32 << (bits.clamp(8, 16) - 8));
    if for_a_byte >= 20.0 {
        codes = for_a_byte;
    }
    let right = vdiv > 0.0 && offset.is_finite() && (20.0..=500.0).contains(&codes);
    if words {
        codes *= 256.0;
    }
    right.then(|| Scale { volts_per_code: vdiv / codes, volts_at_zero: -offset, words })
}

impl CommandSet for SiglentNew {
    fn capabilities(&self) -> Capabilities {
        // The guide leaves the limits to the data sheets: the old commands' ones, with
        // the fastest converter of the family. A model takes the nearest it has.
        base_capabilities(Lists {
            volts: (500e-6, 10.0),
            offset: &OFFSET,
            times: (1e-9, 100.0),
            rate: 5e9,
            record: RECORD,
            on_screen: RECORD,
            level: 4.0,
        })
    }

    fn greet(&mut self, io: &mut Io) -> Result<()> {
        // Errors left from before are not this program's.
        io.write("*CLS")?;
        io.write(":ACQuire:SEQuence OFF")?;
        io.write(":ACQuire:TYPE NORMal")?;
        io.write(&format!(":WAVeform:WIDTh {}", if self.words { "WORD" } else { "BYTE" }))?;
        io.write(":TIMebase:REFerence DELay")?;
        io.write(":TIMebase:REFerence:POSition 50")?;
        for n in 1..=2 {
            io.write(&format!(":CHANnel{n}:INVert OFF"))?;
            io.write(&format!(":CHANnel{n}:UNIT V"))?;
        }
        io.settle()
    }

    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        let TriggerOn::Channel { channel: source, condition } = want.trigger.on else { unreachable!("checked") };
        // Stopped, the timebase only zooms.
        io.write(":TRIGger:MODE AUTO")?;
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            let attn = io.probe_factor(n, &format!(":CHANnel{n}:PROBe?"), self.attn[c])?;
            self.attn[c] = attn;
            let coupling = match ch.coupling {
                Coupling::DC => "DC",
                Coupling::AC => "AC",
                Coupling::Ground => "GND",
            };
            io.write(&format!(":CHANnel{n}:COUPling {coupling}"))?;
            io.write(&format!(":CHANnel{n}:SCALe {}", text(ch.volts_per_div * attn)))?;
            io.write(&format!(":CHANnel{n}:OFFSet {}", text(-ch.offset * attn)))?;
        }
        // Those to be on first, in case the scope keeps one on.
        for which in [true, false] {
            for (c, _) in want.channels.iter().enumerate().filter(|(_, ch)| ch.on == which) {
                io.write(&format!(":CHANnel{}:SWITch {}", c + 1, if which { "ON" } else { "OFF" }))?;
            }
        }
        let tdiv = want.time_per_div;
        io.write(&format!(":TIMebase:SCALe {}", text(tdiv)))?;
        io.write(&format!(":TIMebase:DELay {}", text(self.sign * (0.5 - want.trigger_at) * DIVS * tdiv)))?;
        io.write(":TRIGger:TYPE EDGE")?;
        io.write(&format!(":TRIGger:EDGE:SOURce C{}", source + 1))?;
        io.write(":TRIGger:EDGE:COUPling DC")?;
        let slope = if condition.slope == Slope::Rising { "RISing" } else { "FALLing" };
        io.write(&format!(":TRIGger:EDGE:SLOPe {slope}"))?;
        // Kept within reach, so that the answer tells whether it was taken.
        let ch = &want.channels[source];
        let reach = (LEVEL_REACH - 0.1) * ch.volts_per_div;
        let level = condition.level.clamp(ch.offset - reach, ch.offset + reach);
        io.set_level(
            (":TRIGger:EDGE:LEVel", "", ":TRIGger:EDGE:LEVel?"),
            (level, self.attn[source], ch.volts_per_div / 10.0),
            &mut self.level_scaled,
        )?;
        io.settle()?;
        Self::set_depth(io)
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
        let delay = self.sign * io.number(":TIMebase:DELay?")?;
        let level = io.number(":TRIGger:EDGE:LEVel?")? / self.attn[trigger];
        let slope = match io.ask(":TRIGger:EDGE:SLOPe?")?.starts_with("FALL") {
            true => Slope::Falling,
            false => Slope::Rising,
        };
        Ok(Read { channels, tdiv, delay, level, slope })
    }

    fn arm(&mut self, io: &mut Io) -> Result<()> {
        (self.busy, self.forces, self.forced_at) = (false, 0, None);
        if io.ask(":TRIGger:STATus?")? != "Stop" {
            io.write(":TRIGger:STOP")?;
        }
        io.write(":TRIGger:MODE SINGle")
    }

    fn done(&mut self, io: &mut Io, since: f64, tdiv: f64) -> Result<bool> {
        let stopped = io.ask(":TRIGger:STATus?")? == "Stop";
        self.busy |= !stopped;
        if self.forces > 0 && !stopped {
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
        self.forces += 1;
        self.forced_at = None;
        io.write(if self.forces == 1 { ":TRIGger:MODE FTRIG" } else { ":TRIGger:MODE AUTO" })
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        io.write(":TRIGger:STOP")
    }

    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture> {
        let rate = io.number(":ACQuire:SRATe?")?;
        let total = io.number(":ACQuire:POINts?")?.round();
        let delay = self.sign * io.number(":TIMebase:DELay?")?;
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
            let raw = match scale.words {
                true => data.as_chunks().0.iter().take(points).map(|w| i16::from_le_bytes(*w)).collect(),
                false => data.iter().take(points).map(|&b| b as i8 as i16).collect(),
            };
            channels.push(Some(Samples {
                raw,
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

    fn turn_delay(&mut self) -> bool {
        self.sign = -self.sign;
        true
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
        let want = Some(Scale { volts_per_code: 1.0 / 30.0, volts_at_zero: -0.0, words: false });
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
            let mut two_bytes = description(2.0, 1.0, codes, bits);
            two_bytes[32] = 1;
            assert_eq!(scale(&two_bytes).unwrap().volts_per_code, 2.0 / 30.0 / 256.0);
            assert_eq!(s, Scale { volts_per_code: 2.0 / 30.0, volts_at_zero: -1.0, words: false }, "{codes} {bits}");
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
            ":ACQuire:MDEPth 10k" if fake.values.contains_key("no 10k") => {}

            ":ACQuire:SRATe?" => fake.say(&format!("{:E}", rate(fake))),
            ":ACQuire:POINts?" => fake.say(&format!("{:E}", points(fake))),
            ":WAVeform:PREamble?" => {
                let c = channel(fake);
                let attn = fake.value(&format!("{c}:PROBe"));
                let vdiv = fake.value(&format!("{c}:SCALe")) / attn;
                let offset = fake.value(&format!("{c}:OFFSet")) / attn;
                let mut d = description(vdiv, offset, 7680.0, 16);
                d[32] = u8::from(fake.values[":WAVeform:WIDTh"] == "WORD");
                let block = scpi::make_block(&d);
                fake.answers.push_back(block);
            }
            ":WAVeform:DATA?" => {
                let c = channel(fake);
                let attn = fake.value(&format!("{c}:PROBe"));
                let vdiv = fake.value(&format!("{c}:SCALe")) / attn;
                let offset = fake.value(&format!("{c}:OFFSet")) / attn;
                let (sparse, n) = (fake.value(":WAVeform:INTerval"), fake.value(":WAVeform:POINt") as usize);
                let first = fake.value(":TIMebase:DELay") - points(fake) / rate(fake) / 2.0;
                let words = fake.values[":WAVeform:WIDTh"] == "WORD";
                let data: Vec<u8> = (0..n)
                    .flat_map(|i| {
                        let t = first + i as f64 * sparse / rate(fake);
                        let code = (fake::square(t) + offset) / vdiv * 30.0;
                        match words {
                            true => ((code * 256.0).round() as i16).to_le_bytes().to_vec(),
                            false => vec![(code.round() as i8) as u8],
                        }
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
        for (report, width) in [(PLUS, "BYTE"), (HD, "WORD")] {
            let said = fake::sets_and_captures(fake(report));
            assert!(said.contains(&format!(":WAVeform:WIDTh {width}")), "{said:?}");
            assert!(said.contains(&":ACQuire:MDEPth 10k".to_string()), "{said:?}");
            assert!(said.contains(&":CHANnel1:SCALe 5E0".to_string()), "{said:?}");
            assert!(said.contains(&":CHANnel1:OFFSet -2.5E0".to_string()), "{said:?}");
            assert!(said.contains(&":TIMebase:SCALe 5E-4".to_string()), "{said:?}");
            assert!(said.contains(&":TRIGger:MODE SINGle".to_string()), "{said:?}");
        }
    }

    #[test]
    fn the_smallest_depth_the_scope_has_is_set() {
        let mut fake = fake(PLUS);
        fake.values.insert("no 10k".into(), String::new());
        let said = fake::sets_and_captures(fake);
        let depths: Vec<_> = said.iter().filter(|s| s.starts_with(":ACQuire:MDEPth ")).collect();
        assert_eq!(depths, [":ACQuire:MDEPth 10k", ":ACQuire:MDEPth 20k"]);
    }
}

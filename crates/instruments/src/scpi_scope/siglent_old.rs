//! Siglent's SDS1000X, X+, X-E, X-C, X-U and SDS2000X, X-E by their old commands
//! (`TDIV`, `C1:VDIV`, `C1:WF?`). Written from the programming guide (EN02E), the answers
//! and logs of owners' SDS1104X-E and SDS1204X-E (`tests/data/scopes/`), and facts read in
//! libsigrok, scopehal and lab-mcp, whose author tried an SDS1104X-E (no code taken).
//!
//! - The scope's values include its own probe factor (`C1:ATTN?`), which is taken out,
//!   so that a `Setup` is in volts at the BNC as everywhere. The trigger level is the
//!   exception: both logged scopes multiplied what `TRLV` sent by the factor (10 V sent
//!   read 80 V, the most at 10 V/div), so it goes without it. It is checked, since
//!   other firmware may do otherwise (`Io::set_level`).
//! - A sample is a signed byte, 25 to a division: `volts = code / 25 × VDIV - OFST`
//!   (right in the logs).
//! - The screen is 14 divisions wide, the program's 10: the middle 10 are fetched,
//!   thinned to about 5,000 points.
//! - `TRDL` is taken to be minus the time of the screen's centre after the trigger. The
//!   guide says the opposite in words, but lab-mcp's measurements, and the waveforms'
//!   descriptions in two reports, have it so. The captures check it
//!   (`ScpiScope::see_delay`).
//! - `ARM`, or a second `TRMD SINGLE`, stops a scope that waits for its trigger
//!   (lab-mcp). So the scope is stopped, seen to be, and then told `TRMD SINGLE` once.
//! - `FRTR` did nothing in either log, sent before every poll. Forcing is going over to
//!   `TRMD AUTO`, which captures without a trigger, and stopping.
//! - `INR?` says a capture was taken (bit 0); reading it clears it. It may say so at the
//!   trigger, before the rest of the screen is in (libsigrok waits then), so the scope's
//!   own stop (`TRMD?`) or a screen's time is waited for. `TRMD?` alone is believed too,
//!   should the bit be missed. `SAST?` is not used: it can stay unanswered (lab-mcp).
//! - A scope still capturing answers `C1:WF? DAT2` with an empty block.
//! - Settings are changed while it runs: stopped, the timebase only zooms.

use super::*;
use crate::scope::Samples;

/// Converter codes to a division.
const CODES_PER_DIV: f64 = 25.0;
/// Divisions across the screen.
const ACROSS: f64 = 14.0;
/// How far the trigger level reaches from the centre, in divisions.
const LEVEL_REACH: f64 = 4.5;
/// How far the offset goes, in volts at the input, below 0.2 V/div and from it up. A
/// value out of range is brought to the nearest legal one (the guide).
pub(super) const OFFSET: [(f64, f64); 2] = [(0.2, 2.0), (f64::INFINITY, 20.0)];
/// How long past a screen a capture is given to be complete once it is said to be there.
const SETTLE: f64 = 0.2;
/// How often the trigger mode is asked while a capture is awaited, in seconds.
const ASK_MODE: f64 = 0.5;

pub(super) struct SiglentOld {
    /// Each channel's probe factor as set on the scope.
    attn: [f64; 2],
    /// Whether the trigger level is sent with that factor.
    level_scaled: bool,
    /// The screen's centre, in seconds after the trigger, is `TRDL` times this.
    sign: f64,
    /// The waveform part asked for last.
    part: String,
    wait: Wait,
}

/// What was seen since arming; times as `done` is given them.
#[derive(Default)]
struct Wait {
    /// When a capture was first said to be there.
    taken: Option<f64>,
    /// The trigger mode was last asked.
    asked: f64,
    /// How often it was forced, and when `done` first saw the last of them.
    forces: u32,
    forced_at: Option<f64>,
}

impl Default for SiglentOld {
    fn default() -> Self {
        SiglentOld { attn: [1.0; 2], level_scaled: false, sign: -1.0, part: String::new(), wait: Wait::default() }
    }
}

impl SiglentOld {
    fn stopped(io: &mut Io) -> Result<bool> {
        Ok(io.ask("TRMD?")?.ends_with("STOP"))
    }

    /// Stop the scope unless it is. Where `STOP` is like the key on the scope it could
    /// start a stopped one.
    fn halt(io: &mut Io) -> Result<()> {
        if !Self::stopped(io)? {
            io.write("STOP")?;
        }
        Ok(())
    }

    /// A channel's samples. They can take a moment to be there: an empty block is asked
    /// for again.
    fn samples(io: &mut Io, question: &str) -> Result<Vec<u8>> {
        let mut tries = 0;
        loop {
            match io.block(question) {
                Err(Error::Failed(_)) if tries < 3 => {
                    tries += 1;
                    io.clock.sleep(Duration::from_millis(100));
                }
                other => return other,
            }
        }
    }
}

impl CommandSet for SiglentOld {
    fn capabilities(&self) -> Capabilities {
        // Ranges and timebases by the guide; models differ, and take the nearest they have.
        base_capabilities(Lists {
            volts: (500e-6, 10.0),
            offset: &OFFSET,
            times: (1e-9, 100.0),
            rate: 1e9,
            record: RECORD,
            on_screen: RECORD,
            level: 4.0,
        })
    }

    fn greet(&mut self, io: &mut Io) -> Result<()> {
        io.write("CHDR OFF")?;
        io.write("ACQW SAMPLING")?;
        for n in 1..=2 {
            io.write(&format!("C{n}:INVS OFF"))?;
        }
        Ok(())
    }

    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        let TriggerOn::Channel { channel: source, condition } = want.trigger.on else { unreachable!("checked") };
        io.write("TRMD AUTO")?;
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            let attn = io.probe_factor(n, &format!("C{n}:ATTN?"), self.attn[c])?;
            self.attn[c] = attn;
            let coupling = match ch.coupling {
                Coupling::DC => "D1M",
                Coupling::AC => "A1M",
                Coupling::Ground => "GND",
            };
            io.write(&format!("C{n}:CPL {coupling}"))?;
            io.write(&format!("C{n}:VDIV {}V", text(ch.volts_per_div * attn)))?;
            io.write(&format!("C{n}:OFST {}V", text(-ch.offset * attn)))?;
        }
        let tdiv = want.time_per_div;
        io.write(&format!("TDIV {}S", text(tdiv)))?;
        io.write(&format!("TRDL {}S", text(self.sign * (0.5 - want.trigger_at) * DIVS * tdiv)))?;
        let n = source + 1;
        io.write(&format!("TRSE EDGE,SR,C{n},HT,OFF"))?;
        io.write(&format!("C{n}:TRCP DC"))?;
        let slope = if condition.slope == Slope::Rising { "POS" } else { "NEG" };
        io.write(&format!("C{n}:TRSL {slope}"))?;
        // Kept within reach, so that the answer tells whether it was taken.
        let ch = &want.channels[source];
        let reach = (LEVEL_REACH - 0.1) * ch.volts_per_div;
        let level = condition.level.clamp(ch.offset - reach, ch.offset + reach);
        io.set_level(
            (&format!("C{n}:TRLV"), "V", &format!("C{n}:TRLV?")),
            (level, self.attn[source], ch.volts_per_div / 10.0),
            &mut self.level_scaled,
        )?;
        // The channels last, those to be on first: settings made for a channel that is off
        // seem to switch it on, and the scope keeps one on. It was sent both off, and
        // both stayed on.
        let mut on: Vec<bool> = want.channels.iter().map(|c| c.on).collect();
        if !on.contains(&true) {
            on[source] = true;
            (io.say)(format!("Siglent: one channel stays on; CH{n} is left on"));
        }
        for which in [true, false] {
            for c in (0..on.len()).filter(|&c| on[c] == which) {
                io.write(&format!("C{}:TRA {}", c + 1, if which { "ON" } else { "OFF" }))?;
            }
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
        let delay = self.sign * io.number("TRDL?")?;
        let n = trigger + 1;
        let level = io.number(&format!("C{n}:TRLV?"))? / self.attn[trigger];
        let slope = match io.ask(&format!("C{n}:TRSL?"))? {
            a if a.ends_with("NEG") => Slope::Falling,
            _ => Slope::Rising,
        };
        Ok(Read { channels, tdiv, delay, level, slope })
    }

    fn arm(&mut self, io: &mut Io) -> Result<()> {
        self.wait = Wait::default();
        Self::halt(io)?;
        // Reading clears the register, so that its next 1 is this capture's.
        io.ask("INR?")?;
        io.write("TRMD SINGLE")
    }

    fn done(&mut self, io: &mut Io, since: f64, tdiv: f64) -> Result<bool> {
        let screen = ACROSS * tdiv + SETTLE;
        if io.number("INR?")? as u32 & 1 != 0 {
            self.wait.taken.get_or_insert(since);
        }
        if self.wait.forces > 0 {
            // It runs on in `AUTO`, and does not stop by itself.
            let forced_at = *self.wait.forced_at.get_or_insert(since);
            let there = match self.wait.taken {
                Some(at) => since > at.max(forced_at) + screen,
                // Never told of one: after the second force take what it has.
                None => self.wait.forces > 1 && since > forced_at + screen,
            };
            if there {
                Self::halt(io)?;
            }
            return Ok(there);
        }
        if self.wait.taken.is_none() && since - self.wait.asked < ASK_MODE {
            return Ok(false);
        }
        self.wait.asked = since;
        if Self::stopped(io)? {
            return Ok(true);
        }
        let there = self.wait.taken.is_some_and(|at| since > at + screen);
        if there {
            Self::halt(io)?;
        }
        Ok(there)
    }

    fn force(&mut self, io: &mut Io) -> Result<()> {
        self.wait.forces += 1;
        (self.wait.taken, self.wait.forced_at) = (None, None);
        io.write("TRMD AUTO")
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        Self::halt(io)
    }

    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture> {
        let rate = io.number("SARA?")?;
        let tdiv = io.number("TDIV?")?;
        let delay = self.sign * io.number("TRDL?")?;
        let on = setup.channels.iter().position(|c| c.on);
        let (mut total, mut sparse, mut first, mut points) = (0.0, 1, 0, 0);
        if let Some(c) = on {
            total = io.number(&format!("SANU? C{}", c + 1))?;
            if !(rate > 0.0 && total >= 1.0) {
                return Err(Error::Failed(format!("Siglent: {total} points at {rate} samples a second")));
            }
            // The middle ten divisions.
            let window = (DIVS * tdiv * rate).min(total).round();
            first = ((total - window) / 2.0).round() as usize;
            sparse = ((window / RECORD as f64).round() as usize).max(1);
            points = (window as usize) / sparse;
            let part = format!("WFSU SP,{sparse},NP,{points},FP,{first}");
            if part != self.part {
                io.write(&part)?;
                self.part = part;
            }
        }
        let mut channels = Vec::new();
        for (c, ch) in setup.channels.iter().enumerate() {
            if !ch.on {
                channels.push(None);
                continue;
            }
            let data = Self::samples(io, &format!("C{}:WF? DAT2", c + 1))?;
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

    fn turn_delay(&mut self) -> bool {
        self.sign = -self.sign;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::{self, Fake, next, opened, want};
    use super::*;
    use crate::lock::Locked;

    const REPORT: &str = include_str!("../../../../tests/data/scopes/siglent-sds1104x-e.txt");
    const LOGS: [&str; 2] = [
        include_str!("../../../../tests/data/scopes/siglent-sds1104x-e.log"),
        include_str!("../../../../tests/data/scopes/siglent-sds1204x-e.log"),
    ];

    /// The scope captures: the state goes to stopped or stays, and the register says so.
    fn captures(fake: &mut Fake) {
        let level = fake.value("C1:TRLV") / fake.value("C1:ATTN");
        let mode = fake.values["TRMD"].clone();
        // The square goes from -0.5 to 0.5 V.
        if mode == "AUTO" || (mode == "SINGLE" && level.abs() < 0.5) {
            fake.values.insert("INR".into(), "8193".into());
            if mode == "SINGLE" {
                fake.values.insert("TRMD".into(), "STOP".into());
            }
        }
    }

    /// A scope made from what the real ones answered, with a 1 V square of 1 kHz at
    /// CH1's BNC, rising at the trigger. It can differ from the ones heard from:
    /// "level as sent" does not multiply the level by the probe factor, "delay turned"
    /// counts the trigger delay the other way, "empty" is how many blocks come empty.
    fn scope_says(fake: &mut Fake, text: &str) -> bool {
        let rate = |f: &Fake| (14e6 / (14.0 * f.value("TDIV"))).min(1e9);
        let command = text.split_once(' ');
        if let Some((key, value)) = command.filter(|(key, _)| key.ends_with(":TRLV")) {
            let channel = key.strip_suffix(":TRLV").unwrap();
            let factor =
                if fake.values.contains_key("level as sent") { 1.0 } else { fake.value(&format!("{channel}:ATTN")) };
            let (vdiv, ofst) = (fake.value(&format!("{channel}:VDIV")), fake.value(&format!("{channel}:OFST")));
            let level = scpi::number(value).unwrap() * factor;
            let level = level.clamp(-4.5 * vdiv - ofst, 4.5 * vdiv - ofst);
            fake.values.insert(key.into(), format!("{level:.2E}"));
        } else if let Some((key, _)) =
            command.filter(|(key, _)| [":CPL", ":VDIV", ":OFST"].iter().any(|k| key.ends_with(k)))
        {
            // As one explanation of both channels staying on has it.
            fake.values.insert(format!("{}:TRA", &key[..2]), "ON".into());
            return false;
        } else if let Some(channel) = text.strip_suffix(":TRA OFF") {
            let other = if channel == "C1" { "C2" } else { "C1" };
            if fake.values[&format!("{other}:TRA")] == "ON" {
                fake.values.insert(format!("{channel}:TRA"), "OFF".into());
            }
        } else if text == "ARM" || text == "TRMD SINGLE" {
            // Told again while it waits, it stops.
            let mode = if fake.values["TRMD"] == "SINGLE" { "STOP" } else { "SINGLE" };
            fake.values.insert("TRMD".into(), mode.into());
            fake.values.insert("INR".into(), "8192".into());
        } else if text == "STOP" {
            fake.values.insert("TRMD".into(), "STOP".into());
        } else if text == "FRTR" {
        } else if text == "INR?" {
            captures(fake);
            let inr = fake.values.insert("INR".into(), "0".into()).unwrap();
            fake.say(&inr);
        } else if let Some(channel) = text.strip_suffix(":WF? DAT2") {
            let empty = fake.values.get("empty").map_or(0, |n| n.parse::<u32>().unwrap());
            if empty > 0 || fake.values["TRMD"] != "STOP" {
                fake.values.insert("empty".into(), empty.saturating_sub(1).to_string());
                fake.say("DAT2,#9000000000");
                return true;
            }
            let f: Vec<f64> = fake.values["WFSU"].split(',').filter_map(|w| w.parse().ok()).collect();
            let (sparse, points, first) = (f[0] as usize, f[1] as usize, f[2] as usize);
            let sign = if fake.values.contains_key("delay turned") { 1.0 } else { -1.0 };
            let (rate, tdiv, centre) = (rate(fake), fake.value("TDIV"), sign * fake.value("TRDL"));
            let attn = fake.value(&format!("{channel}:ATTN"));
            let (vdiv, ofst) = (fake.value(&format!("{channel}:VDIV")), fake.value(&format!("{channel}:OFST")));
            let total = (14.0 * tdiv * rate).round();
            let data: Vec<u8> = (0..points)
                .map(|i| {
                    let t = centre - total / rate / 2.0 + (first + i * sparse) as f64 / rate;
                    (((fake::square(t) * attn + ofst) / vdiv * 25.0).round() as i8) as u8
                })
                .collect();
            let mut out = b"DAT2,".to_vec();
            out.extend(scpi::make_block(&data));
            fake.answers.push_back(out);
            // The second line feed.
            fake.answers.push_back(vec![]);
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
        // With CHDR OFF the header is gone.
        let mut fake = Fake::new(REPORT, |a| a.split_once(' ').map_or(a, |(_, v)| v), scope_says);
        // Not asked in the report.
        for (key, value) in [("C2:ATTN", "10"), ("C2:TRLV", "0"), ("C2:TRSL", "POS"), ("INR", "8193")] {
            fake.values.insert(key.into(), value.into());
        }
        fake
    }

    fn count(said: &[String], what: &str) -> usize {
        said.iter().filter(|s| *s == what).count()
    }

    #[test]
    fn sets_and_captures_with_the_probe_factor_taken_out() {
        let said = fake::sets_and_captures(fake());
        for what in ["C1:VDIV 5E0V", "C1:OFST -2.5E0V", "TDIV 5E-4S", "TRDL -1.5E-3S", "C1:TRLV 1E-1V"] {
            assert!(said.contains(&what.to_string()), "{what} in {said:?}");
        }
        // Sent without the factor, which the scope puts in: taken at once.
        assert!(!said.contains(&"C1:TRLV 1E0V".to_string()), "{said:?}");
        // Triggered, so neither armed twice nor forced.
        assert_eq!((count(&said, "TRMD SINGLE"), count(&said, "FRTR"), count(&said, "ARM")), (1, 0, 0));
    }

    #[test]
    fn a_scope_that_takes_the_level_as_sent_gets_it_with_the_factor() {
        let mut fake = fake();
        fake.values.insert("level as sent".into(), String::new());
        let said = fake::sets_and_captures(fake);
        let levels: Vec<_> = said.iter().filter(|s| s.starts_with("C1:TRLV ")).collect();
        assert_eq!(levels, ["C1:TRLV 1E-1V", "C1:TRLV 1E0V"]);
    }

    /// The fake takes the owners' settings as their scopes did: the trigger level ends at
    /// the top of its range, multiplied by the probe factor, and no channel goes off.
    #[test]
    fn the_fake_answers_as_the_logged_scopes() {
        for log in LOGS {
            let mut fake = fake();
            let mut asked = 0;
            let lines: Vec<&str> = log.lines().map(|l| l.split_once("inst0 ").map_or("", |(_, m)| m)).collect();
            let from = lines.iter().position(|l| *l == "> C1:ATTN?").unwrap();
            for pair in lines[from..].windows(2) {
                let Some(message) = pair[0].strip_prefix("> ") else { continue };
                if message == "INR?" {
                    break;
                }
                // Coarser than what was sent.
                if message.ends_with(":OFST?") {
                    continue;
                }
                fake.send(message.as_bytes(), TIMEOUT).unwrap();
                if let Some(answer) = pair[1].strip_prefix("< ") {
                    let ours = fake.receive(TIMEOUT).unwrap();
                    let ours = String::from_utf8(ours).unwrap();
                    match (scpi::quantity(&ours), scpi::quantity(answer)) {
                        // The offset's coarse steps move the end of the range.
                        (Some(a), Some(b)) => assert!((a / b - 1.0).abs() < 0.01, "{message} {ours} {answer}"),
                        _ => assert_eq!(ours, answer, "{message}"),
                    }
                    asked += 1;
                }
            }
            assert_eq!(asked, 12);
        }
    }

    /// The waveforms in the first log: the 1 kHz probe signal, 0 to 3.3 V at the probe's
    /// tip, on CH1 and nothing on CH2.
    #[test]
    fn the_logged_samples_are_the_probe_signal() {
        let lines: Vec<&str> = LOGS[0].lines().collect();
        let mut seen = 0;
        for (i, line) in lines.iter().enumerate() {
            let Some(hex) = line.split_once("[5017 bytes] ").map(|(_, h)| h) else { continue };
            let bytes: Vec<u8> =
                (0..hex.len() / 2).map(|k| u8::from_str_radix(&hex[2 * k..2 * k + 2], 16).unwrap()).collect();
            let data = scpi::block(&bytes).unwrap();
            assert_eq!(data.len(), 5000);
            let number = |at: usize| scpi::quantity(lines[at].split_once("< ").unwrap().1).unwrap();
            let (ofst, vdiv) = (number(i + 2), number(i + 4));
            let volts: Vec<f64> = data.iter().map(|&b| f64::from(b as i8) / CODES_PER_DIV * vdiv - ofst).collect();
            let mean_of = |high: bool| {
                let v: Vec<f64> = volts.iter().copied().filter(|v| (*v > 1.6) == high).collect();
                v.iter().sum::<f64>() / v.len().max(1) as f64
            };
            if lines[i - 1].ends_with("C1:WF? DAT2") {
                assert!((mean_of(true) - 3.3).abs() < 0.4 && mean_of(false).abs() < 0.4, "{}", mean_of(true));
                // 1 kHz at 1 MS/s.
                let rises: Vec<usize> = (1..5000).filter(|&k| volts[k - 1] < 2.0 && volts[k] >= 2.0).collect();
                assert!(rises.windows(2).all(|r| r[1].abs_diff(r[0] + 1000) <= 2), "{rises:?}");
            } else {
                assert!(mean_of(false).abs() < 0.5, "{}", mean_of(false));
            }
            seen += 1;
        }
        assert_eq!(seen, 6);
    }

    #[test]
    fn without_a_trigger_it_is_forced_once_not_at_every_poll() {
        let fake = fake();
        let sent = fake.sent.clone();
        let mut want = want();
        if let TriggerOn::Channel { condition, .. } = &mut want.trigger.on {
            condition.level = 1.2; // above the signal
        }
        let (mut scope, _) = opened(fake, &want);
        let before = sent.locked().len();
        for _ in 0..3 {
            next(&mut scope).unwrap();
        }
        let said = sent.locked()[before..].to_vec();
        assert_eq!((count(&said, "TRMD SINGLE"), count(&said, "TRMD AUTO"), count(&said, "FRTR")), (3, 3, 0));
        // In the Normal sweep nothing comes until the user asks for it.
        want.trigger.sweep = Sweep::Normal;
        scope.apply(&want).unwrap();
        for _ in 0..20 {
            assert_eq!(scope.poll(Duration::from_secs(1)).unwrap(), Event::Idle);
        }
        scope.force_trigger().unwrap();
        next(&mut scope).unwrap();
    }

    #[test]
    fn an_empty_waveform_is_asked_for_again_and_not_for_ever() {
        let mut few = fake();
        few.values.insert("empty".into(), "6".into());
        let (mut scope, _) = opened(few, &want());
        fake::check_square(&next(&mut scope).unwrap());
        let mut always = fake();
        always.values.insert("empty".into(), "1000".into());
        let (mut scope, _) = opened(always, &want());
        assert!(matches!(next(&mut scope), Err(Error::Failed(_))));
    }

    #[test]
    fn one_channel_stays_on() {
        let mut want = want();
        want.channels[0].on = false;
        let (mut scope, took) = opened(fake(), &want);
        assert_eq!([took.channels[0].on, took.channels[1].on], [true, false]);
        next(&mut scope).unwrap();
        // And the other alone, although the first is the trigger's.
        want.channels[1].on = true;
        let took = scope.apply(&want).unwrap();
        assert_eq!([took.channels[0].on, took.channels[1].on], [false, true]);
    }

    #[test]
    fn captures_show_which_way_the_delay_counts() {
        let mut turned = fake();
        turned.values.insert("delay turned".into(), String::new());
        let sent = turned.sent.clone();
        let mut want = want();
        // Half a period would look the same on both sides.
        want.trigger_at = 0.22;
        let (mut scope, _) = opened(turned, &want);
        for _ in 0..AGREE {
            next(&mut scope).unwrap();
        }
        fake::check_square(&next(&mut scope).unwrap());
        let delays: Vec<String> = sent.locked().iter().filter(|s| s.starts_with("TRDL ")).cloned().collect();
        assert_eq!(delays, ["TRDL -1.4E-3S", "TRDL 1.4E-3S"]);
    }
}

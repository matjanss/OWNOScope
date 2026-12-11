//! Rigol's DS1000Z and MSO1000Z. Written from the programming guide (MSO1000Z/DS1000Z,
//! Dec. 2015), the answers an owner's DS1104Z gave and that owner's log of version 0.6.4
//! (firmware 00.04.04.SP3), with what other projects report of these scopes.
//!
//! - Volts include the scope's probe factor (`:CHANnel1:PROBe?`), the trigger level's
//!   too; it is taken out. The log shows the level right, and the edge of a triggered
//!   capture on the very sample the preamble gives.
//! - The offset is the voltage added to the signal: the centre line shows minus it.
//! - The timebase offset is the time of the screen's centre after the trigger (logged).
//! - The samples are the screen's, 1,200 bytes over its 12 divisions (`:WAVeform:MODE
//!   NORMal`), scaled by the preamble: `volts = (byte - yorigin - yreference) ×
//!   yincrement`, the first at `xorigin` seconds from the trigger.
//! - Just after `:SINGle` the trigger's state may still say `STOP` from before: that is
//!   believed once it has said something else, or a screen's time has passed. The state
//!   in between can be too short to be seen. If it never was, and the samples are those
//!   of the capture before, the scope did not take the `:SINGle`.
//! - The scope takes about 50 ms over each setting, and its LAN port can hang when many
//!   come at once, or after a question it does not answer. So nothing is asked that its
//!   firmware may not know, no value is sent that is out of range, and a short rest is
//!   kept between settings.
//! - A trigger source whose channel is hidden is not taken, without a word; one hidden
//!   afterwards stays.
//! - A first sample out of range (`:WAVeform:STARt`) hangs this firmware until it is
//!   switched off (necobit's notes): only 1 is ever sent.

use super::*;
use crate::scope::Samples;

/// Time after arming past which `STOP` is believed, besides the screen's 12 divisions.
const SETTLE: f64 = 0.3;
/// A forced capture came within 0.34 s.
const FORCE_WAIT: f64 = 0.5;
/// After each setting, and after `*OPC?` and `:TFORce`.
const BETWEEN: Duration = Duration::from_millis(20);
const REST: Duration = Duration::from_millis(50);
/// How far the trigger level goes from the screen's centre, in divisions.
const LEVEL: f64 = 5.0;
/// The offset's limits, in volts at the input, below `SPLIT` volts per division and from
/// it up.
const OFFSET: [f64; 2] = [2.0, 100.0];
const SPLIT: f64 = 0.5;
/// Samples of a whole screen.
const SCREEN: usize = 1200;

pub(super) struct Rigol {
    attn: [f64; 2],
    /// The state has been other than `STOP` since arming.
    busy: bool,
    /// It has been told which samples to give.
    reading: bool,
    /// The codes fetched last, and that they were refused once for coming again.
    last: Vec<Vec<i16>>,
    doubted: bool,
}

impl Default for Rigol {
    fn default() -> Self {
        Rigol { attn: [1.0; 2], busy: false, reading: false, last: Vec::new(), doubted: false }
    }
}

/// What `:WAVeform:PREamble?` says of the samples.
struct Preamble {
    /// Bytes of the screen, as asked for; another program may have changed that.
    screen: bool,
    rate: f64,
    /// The sample the trigger is at.
    trigger_at: f64,
    /// Volts to a code, and at code 0.
    step: f64,
    zero: f64,
}

impl Preamble {
    fn read(text: &str) -> Option<Preamble> {
        let p: Vec<f64> = text.split(',').filter_map(|w| w.trim().parse().ok()).collect();
        let &[format, mode, _, _, x_inc, x_origin, x_reference, y_inc, y_origin, y_reference] = &p[..] else {
            return None;
        };
        (x_inc > 0.0 && y_inc > 0.0).then(|| Preamble {
            screen: format == 0.0 && mode == 0.0,
            rate: 1.0 / x_inc,
            trigger_at: x_reference - x_origin / x_inc,
            step: y_inc,
            zero: -(y_origin + y_reference) * y_inc,
        })
    }
}

impl Rigol {
    /// Have the whole screen given, as bytes. The order keeps the first sample within
    /// range whatever another program left.
    fn read_the_screen(&mut self, io: &mut Io) -> Result<()> {
        io.write(":WAVeform:STARt 1")?;
        io.write(":WAVeform:MODE NORMal")?;
        io.write(&format!(":WAVeform:STOP {SCREEN}"))?;
        io.write(":WAVeform:FORMat BYTE")?;
        self.reading = true;
        Ok(())
    }

    /// Fewer samples came than a screen has: how many are missing at its left. The scope
    /// does not take a start where there are none (the `ds1054z` package finds it so).
    fn missing_left(&mut self, io: &mut Io, came: usize) -> Result<usize> {
        io.write(":WAVeform:STARt 1")?;
        let first = io.number(":WAVeform:STARt?")?.round() as usize;
        self.reading = false;
        log::note(&format!("{came} samples of {SCREEN}, the first is number {first}"));
        Ok(first.saturating_sub(1).min(SCREEN - came))
    }

    fn settings(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        let source = match want.trigger.on {
            TriggerOn::Channel { channel, .. } => Some(channel),
            _ => None,
        };
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            self.attn[c] = io.number(&format!(":CHANnel{n}:PROBe?"))?;
            let attn = self.attn[c];
            io.write(&format!(":CHANnel{n}:DISPlay {}", u8::from(ch.on || source == Some(c))))?;
            let coupling = match ch.coupling {
                Coupling::DC => "DC",
                Coupling::AC => "AC",
                Coupling::Ground => "GND",
            };
            io.write(&format!(":CHANnel{n}:COUPling {coupling}"))?;
            io.write(&format!(":CHANnel{n}:SCALe {}", text(ch.volts_per_div * attn)))?;
            io.write(&format!(":CHANnel{n}:OFFSet {}", text(-ch.offset * attn)))?;
        }
        let tdiv = tdiv_of(want.sample_rate);
        io.write(&format!(":TIMebase:MAIN:SCALe {}", text(tdiv)))?;
        io.write(&format!(":TIMebase:MAIN:OFFSet {}", text((0.5 - want.trigger_at) * DIVS * tdiv)))?;
        if let TriggerOn::Channel { channel, condition } = want.trigger.on {
            let ch = &want.channels[channel];
            io.write(":TRIGger:MODE EDGE")?;
            io.write(&format!(":TRIGger:EDGe:SOURce CHANnel{}", channel + 1))?;
            let slope = if condition.slope == Slope::Rising { "POSitive" } else { "NEGative" };
            io.write(&format!(":TRIGger:EDGe:SLOPe {slope}"))?;
            let level = condition.level * self.attn[channel];
            io.write(&format!(":TRIGger:EDGe:LEVel {}", text(level)))?;
            if !ch.on {
                io.write(&format!(":CHANnel{}:DISPlay 0", channel + 1))?;
            }
        }
        io.settle()?;
        io.clock.sleep(REST);
        Ok(())
    }
}

impl CommandSet for Rigol {
    fn capabilities(&self) -> Capabilities {
        base_capabilities(SPLIT, OFFSET, LEVEL, SCREEN)
    }

    fn greet(&mut self, io: &mut Io) -> Result<()> {
        // Two timebases, or a recording of the waveform, under which `:SINGle` is not
        // taken (the guide).
        io.write(":TIMebase:DELay:ENABle OFF")?;
        io.write(":TIMebase:MODE MAIN")?;
        io.write(":FUNCtion:WRECord:ENABle OFF")?;
        io.write(":ACQuire:TYPE NORMal")?;
        for n in 1..=2 {
            io.write(&format!(":CHANnel{n}:INVert OFF"))?;
            io.write(&format!(":CHANnel{n}:UNITs VOLTage"))?;
        }
        self.read_the_screen(io)
    }

    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()> {
        let usual = std::mem::replace(&mut io.scpi.quirks.pause, BETWEEN);
        let done = self.settings(io, want);
        io.scpi.quirks.pause = usual;
        done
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
        let source = io.ask(":TRIGger:EDGe:SOURce?")?;
        if source != format!("CHAN{}", trigger + 1) {
            (io.say)(format!("Rigol: the trigger stays on {source}; CH{} was asked for", trigger + 1));
        }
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
        let state = io.ask(":TRIGger:STATus?")?;
        match state.as_str() {
            "STOP" => Ok(self.busy || since > SETTLE + 12.0 * tdiv),
            "RUN" | "WAIT" | "TD" | "AUTO" => {
                self.busy = true;
                Ok(false)
            }
            _ => Err(Error::Failed(format!("Rigol: \":TRIGger:STATus?\" answered \"{state}\""))),
        }
    }

    fn force(&mut self, io: &mut Io) -> Result<()> {
        io.write(":TFORce")?;
        io.clock.sleep(REST);
        Ok(())
    }

    fn force_wait(&self) -> f64 {
        FORCE_WAIT
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        io.write(":STOP")
    }

    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture> {
        if !self.reading {
            self.read_the_screen(io)?;
        }
        let mut channels = Vec::new();
        // The rate, the trigger's sample and the number of samples: the same for all.
        let mut times: Option<(f64, f64, usize)> = None;
        for (c, ch) in setup.channels.iter().enumerate() {
            if !ch.on {
                channels.push(None);
                continue;
            }
            io.write(&format!(":WAVeform:SOURce CHANnel{}", c + 1))?;
            let text = io.ask(":WAVeform:PREamble?")?;
            let p = Preamble::read(&text)
                .ok_or_else(|| Error::Failed(format!("Rigol: CH{}'s preamble reads \"{text}\"", c + 1)))?;
            if !p.screen {
                self.reading = false;
                return Err(Error::Failed(format!("Rigol: CH{} gives other samples than the screen's", c + 1)));
            }
            let data = io.block(":WAVeform:DATA?")?;
            let missing = if data.len() < SCREEN { self.missing_left(io, data.len())? } else { 0 };
            let these = (p.rate, p.trigger_at - missing as f64, data.len());
            if *times.get_or_insert(these) != these {
                return Err(Error::Failed("Rigol: the channels' samples are not of the same times".into()));
            }
            channels.push(Some(Samples {
                raw: data.iter().map(|&b| b as i16).collect(),
                volts_per_step: p.step / self.attn[c],
                volts_at_zero: p.zero / self.attn[c],
            }));
        }
        let codes: Vec<Vec<i16>> = channels.iter().flatten().map(|s| s.raw.clone()).collect();
        // A flat line can well come twice: it is refused once only.
        if !self.busy && !self.doubted && !codes.is_empty() && codes == self.last {
            self.doubted = true;
            return Err(Error::Failed("Rigol: the samples are the capture's before: it was not armed".into()));
        }
        (self.doubted, self.last) = (false, codes);
        // With both channels off there is no preamble: say what was set.
        let (sample_rate, trigger_at, _) = times.unwrap_or((setup.sample_rate, 0.0, 0));
        Ok(Capture { frequency: vec![None; channels.len()], channels, sample_rate, trigger_at, triggered: None })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::{self, Fake, next, opened, want};
    use super::*;

    const REPORT: &str = include_str!("../../../../tests/data/scopes/rigol-ds1104z.txt");
    const LOG: &str = include_str!("../../../../tests/data/scopes/rigol-ds1104z.log");

    fn number(fake: &Fake, key: &str) -> f64 {
        fake.values.get(key).map_or(0.0, |v| v.parse().unwrap())
    }

    fn put(fake: &mut Fake, key: &str, value: f64) {
        fake.values.insert(key.into(), value.to_string());
    }

    /// 1,200 points over 12 divisions of the 1 V square of 1 kHz, as the guide
    /// describes them and the log has them. What it does besides: "lost" is how many
    /// `:SINGle` it does not take, "short" how many samples are missing, at the left
    /// unless "at the right" is there.
    fn scope_says(fake: &mut Fake, said: &str) -> bool {
        let scaling = |fake: &Fake, channel: &str| {
            let scale = fake.value(&format!("{channel}:SCALe"));
            let offset = fake.value(&format!("{channel}:OFFSet"));
            (scale / 25.0, (offset / (scale / 25.0)).round())
        };
        let read = fake.values[":WAVeform:SOURce"].replace("CHANnel", ":CHANnel");
        let x_inc = fake.value(":TIMebase:MAIN:SCALe") / 100.0;
        let x_origin = fake.value(":TIMebase:MAIN:OFFSet") - 600.0 * x_inc;
        let source = fake.values[":TRIGger:EDGe:SOURce"].replace("CHAN", ":CHANnel").replace("nelnel", "nel");
        let short = number(fake, "short") as usize;
        let at_right = fake.values.contains_key("at the right");
        match said {
            ":SINGle" if number(fake, "lost") > 0.0 => {
                let left = number(fake, "lost") - 1.0;
                put(fake, "lost", left);
            }
            ":SINGle" => {
                fake.values.remove("forced");
                put(fake, "asked", 0.0);
            }
            // Only where it waits: before that it is not heard (the log).
            ":TFORce" if number(fake, "asked") >= 3.0 => {
                fake.values.insert("forced".into(), "1".into()).map_or((), drop)
            }
            ":TFORce" => {}
            ":STOP" => put(fake, "asked", 100.0),
            ":TRIGger:STATus?" => {
                let asked = number(fake, "asked") + 1.0;
                let level = fake.value(":TRIGger:EDGe:LEVel") / fake.value(&format!("{source}:PROBe"));
                let triggered = level.abs() < 0.5 || fake.values.contains_key("forced");
                let state = match asked {
                    1.0 => "STOP",
                    2.0 | 3.0 => "RUN",
                    4.0 if triggered => {
                        let n = number(fake, "captures") + 1.0;
                        put(fake, "captures", n);
                        "STOP"
                    }
                    4.0 => {
                        fake.say("WAIT");
                        return true;
                    }
                    _ => "STOP",
                };
                put(fake, "asked", asked);
                fake.say(state);
            }
            ":TRIGger:EDGe:SOURce?" => {
                let short = source.trim_start_matches(':').replace("CHANnel", "CHAN");
                fake.say(&short);
            }
            ":WAVeform:STARt 1" if short > 0 && !at_right => put(fake, ":WAVeform:STARt", short as f64 + 1.0),
            ":WAVeform:PREamble?" => {
                let (y_inc, y_origin) = scaling(fake, &read);
                let mode = if fake.values[":WAVeform:MODE"] == "NORMal" { 0 } else { 2 };
                let n = SCREEN - short;
                fake.say(&format!("0,{mode},{n},1,{x_inc:.6e},{x_origin:.6e},0,{y_inc:.6e},{y_origin},127"));
            }
            ":WAVeform:DATA?" => {
                let (y_inc, y_origin) = scaling(fake, &read);
                let attn = fake.value(&format!("{read}:PROBe"));
                let from = if at_right { 0 } else { short };
                let mut data: Vec<u8> = (from..from + SCREEN - short)
                    .map(|i| {
                        let t = x_origin + i as f64 * x_inc;
                        (fake::square(t) * attn / y_inc + y_origin + 127.0).round() as u8
                    })
                    .collect();
                // Noise, so that no capture is like the one before.
                data[1] ^= number(fake, "captures") as u8 & 1;
                let block = scpi::make_block(&data);
                fake.answers.push_back(block);
            }
            "*OPC?" => fake.say("1"),
            _ if said.starts_with(":TRIGger:EDGe:SOURce ") => {
                let channel = said.split_once(' ').unwrap().1;
                // Not shown, not taken.
                if fake.values[&format!(":{channel}:DISPlay")] == "1" {
                    fake.values.insert(":TRIGger:EDGe:SOURce".into(), channel.into());
                }
            }
            _ if said.starts_with(":TRIGger:EDGe:LEVel ") => {
                let (scale, offset) = (fake.value(&format!("{source}:SCALe")), fake.value(&format!("{source}:OFFSet")));
                let level = scpi::number(said).unwrap();
                assert!(((level + offset) / scale).abs() <= 5.0, "the scope would hang: {said}");
                return false;
            }
            "SYST:ERR?" => panic!("the scope may never answer"),
            _ => return false,
        }
        true
    }

    fn fake() -> Fake {
        let mut fake = Fake::new(REPORT, |a| a, scope_says);
        for (key, value) in [(":CHANnel2:PROBe", "1.0e+00"), (":CHANnel1:PROBe", "1.0e+01"), ("asked", "100")] {
            fake.values.insert(key.into(), value.into());
        }
        fake
    }

    fn count(said: &[String], what: &str) -> usize {
        said.iter().filter(|s| *s == what).count()
    }

    #[test]
    fn sets_and_captures_the_screen() {
        let said = fake::sets_and_captures(fake());
        for what in [
            ":CHANnel1:SCALe 5E0",
            ":CHANnel1:OFFSet -2.5E0",
            ":TIMebase:MAIN:SCALe 5E-4",
            ":TRIGger:EDGe:LEVel 1E0",
            ":WAVeform:STARt 1",
        ] {
            assert!(said.contains(&what.to_string()), "{what} in {said:?}");
        }
        // Triggered, so neither armed twice nor forced.
        assert_eq!((count(&said, ":SINGle"), count(&said, ":TFORce")), (1, 0));
        // The way of reading is told once.
        assert_eq!(count(&said, ":WAVeform:MODE NORMal"), 1);
    }

    #[test]
    fn a_level_off_the_screen_is_brought_back_to_its_edge() {
        let mut want = want();
        let TriggerOn::Channel { condition, .. } = &mut want.trigger.on else { unreachable!() };
        condition.level = 9.0;
        // 5 divisions of 0.5 V above the centre at 0.25 V, to within a step.
        let (mut scope, took) = opened(fake(), &want);
        let TriggerOn::Channel { condition, .. } = took.trigger.on else { unreachable!() };
        assert!((condition.level - 2.735).abs() < 1e-3, "{}", condition.level);
        // Nothing triggers there: it is forced, in the Auto sweep.
        next(&mut scope).unwrap();
        // An offset the range does not have is brought back too.
        want.channels[0] = Channel { volts_per_div: 0.1, offset: 5.0, ..want.channels[0] };
        assert_eq!(scope.apply(&want).unwrap().channels[0].offset, 2.0);
    }

    #[test]
    fn a_hidden_channel_can_be_the_triggers() {
        let mut fake = fake();
        fake.values.insert(":CHANnel2:DISPlay".into(), "0".into());
        let mut want = want();
        let TriggerOn::Channel { channel, .. } = &mut want.trigger.on else { unreachable!() };
        *channel = 1;
        let (mut scope, took) = opened(fake, &want);
        assert_eq!(took, want);
        assert_eq!(scope.io.ask(":TRIGger:EDGe:SOURce?").unwrap(), "CHAN2");
        let c = next(&mut scope).unwrap();
        assert!(c.channels[0].is_some() && c.channels[1].is_none());
    }

    #[test]
    fn samples_of_the_capture_before_are_not_given_again() {
        let mut fake = fake();
        let sent = fake.sent.clone();
        fake.values.insert("asked".into(), "100".into());
        let (mut scope, _) = opened(fake, &want());
        let first = next(&mut scope).unwrap();
        // The next `:SINGle` gets lost: the state stays `STOP`.
        scope.io.write("lost 1").unwrap();
        let second = next(&mut scope).unwrap();
        assert_ne!(first.channels[0].as_ref().unwrap().raw, second.channels[0].as_ref().unwrap().raw);
        assert_eq!(count(&sent.lock().unwrap(), ":SINGle"), 3);
        // When they all are, a line that stays the same is believed the second time.
        scope.io.write("lost 2").unwrap();
        next(&mut scope).unwrap();
    }

    #[test]
    fn a_partly_filled_screen_keeps_its_time() {
        for right in [false, true] {
            let mut fake = fake();
            fake.values.insert("short".into(), "200".into());
            if right {
                fake.values.insert("at the right".into(), String::new());
            }
            let (mut scope, _) = opened(fake, &want());
            // The delay is 3 of 12 divisions: the trigger is at 300 of 1,200.
            for _ in 0..2 {
                let c = next(&mut scope).unwrap();
                assert_eq!(c.channels[0].as_ref().unwrap().len(), 1000);
                assert_eq!(c.trigger_at.round(), if right { 300.0 } else { 100.0 });
                fake::check_square(&c);
            }
        }
    }

    #[test]
    fn samples_another_program_asked_for_differently_are_not_taken() {
        let (mut scope, _) = opened(fake(), &want());
        scope.io.write(":WAVeform:MODE RAW").unwrap();
        fake::check_square(&next(&mut scope).unwrap());
    }

    /// A question answered in the log, with what was sent before it.
    fn logged() -> impl Iterator<Item = (Vec<&'static str>, &'static str, &'static str)> {
        let lines: Vec<&str> =
            LOG.lines().map(|l| l.split_once(":5555 ").or(l.split_once("inst0 ")).map_or("", |(_, m)| m)).collect();
        let mut sent = Vec::new();
        let mut all = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let Some(message) = line.strip_prefix("> ") else { continue };
            match lines.get(i + 1).and_then(|l| l.strip_prefix("< ")) {
                Some(answer) => all.push((std::mem::take(&mut sent), message, answer)),
                None => sent.push(message),
            }
        }
        all.into_iter()
    }

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    /// CH1 was on the scope's own 3 V square of 1 kHz through a probe of 10. Where it
    /// triggered, at 1 V, the edge is on the sample the preamble gives.
    #[test]
    fn the_logged_samples_are_the_probe_signal_with_its_edge_at_the_trigger() {
        let (mut level, mut source, mut preamble, mut forced) = (0.0, "", None, false);
        let (mut blocks, mut triggered) = (0, 0);
        for (sent, question, answer) in logged() {
            for s in sent {
                match s.split_once(' ') {
                    Some((":TRIGger:EDGe:LEVel", v)) => level = scpi::number(v).unwrap(),
                    Some((":WAVeform:SOURce", c)) => source = c,
                    None if s == ":SINGle" => forced = false,
                    None if s == ":TFORce" => forced = true,
                    _ => {}
                }
            }
            if question == ":WAVeform:PREamble?" {
                preamble = Preamble::read(answer);
            }
            let whole = answer.strip_prefix("[1211 bytes] ").filter(|a| !a.ends_with("..."));
            let Some(whole) = whole.filter(|_| question == ":WAVeform:DATA?") else { continue };
            let answer = bytes(whole);
            let data = scpi::block(&answer).unwrap();
            assert_eq!((data.len(), answer.len()), (SCREEN, 11 + SCREEN));
            let p = preamble.as_ref().unwrap();
            assert!(p.screen);
            blocks += 1;
            if source != "CHANnel1" {
                continue;
            }
            // At the probe's tip, as the scope gives them.
            let volts: Vec<f64> = data.iter().map(|&b| b as f64 * p.step + p.zero).collect();
            let (low, high) = volts.iter().fold((9.0f64, -9.0f64), |(l, h), &v| (l.min(v), h.max(v)));
            assert!(low.abs() <= 2.0 * p.step + 1e-9 && (high - 3.0).abs() <= 2.0 * p.step, "{low} {high}");
            if !forced {
                triggered += 1;
                let at = p.trigger_at.round() as usize;
                assert_eq!(at, 640);
                assert!(volts[at - 1] < level && volts[at] >= level, "{:?}", &volts[at - 3..at + 3]);
            }
        }
        assert!(blocks >= 10 && triggered >= 2, "{blocks} {triggered}");
    }

    /// The fake scales its samples as the logged scope did.
    #[test]
    fn the_fake_answers_as_the_logged_scope() {
        let mut fake = fake();
        fake.values.insert(":CHANnel2:PROBe".into(), "10".into());
        let mut compared = 0;
        for (sent, question, answer) in logged() {
            for s in sent {
                // Off the screen at two of them: what made the scope stop answering.
                if !s.starts_with(":TRIGger:EDGe:LEVel ") && !s.ends_with('?') {
                    fake.send(s.as_bytes(), TIMEOUT).unwrap();
                }
            }
            if question != ":WAVeform:PREamble?" {
                continue;
            }
            fake.send(question.as_bytes(), TIMEOUT).unwrap();
            let ours = String::from_utf8(fake.receive(TIMEOUT).unwrap()).unwrap();
            let numbers = |t: &str| t.split(',').map(|w| w.parse::<f64>().unwrap()).collect::<Vec<_>>();
            assert_eq!(numbers(&ours), numbers(answer));
            compared += 1;
        }
        assert!(compared >= 10, "{compared}");
    }

    /// The questions that stalled the scope in the log: `SYST:ERR?` with the level more
    /// than 5 divisions from the centre, which is not asked any more.
    #[test]
    fn the_logged_stalls_had_the_level_off_the_screen() {
        let mut now = std::collections::HashMap::new();
        let mut stalls = 0;
        let lines: Vec<&str> =
            LOG.lines().map(|l| l.split_once(":5555 ").or(l.split_once("inst0 ")).map_or("", |(_, m)| m)).collect();
        for pair in lines.windows(2) {
            if let Some((key, value)) = pair[0].strip_prefix("> ").and_then(|m| m.split_once(' ')) {
                now.insert(key, value);
            }
            if pair[0] == "> SYST:ERR?" {
                let v = |key: &str| scpi::number(now[key]).unwrap();
                let off = (v(":TRIGger:EDGe:LEVel") + v(":CHANnel1:OFFSet")) / v(":CHANnel1:SCALe");
                let silent = pair[1].starts_with('!');
                assert_eq!(silent, off.abs() > 5.0, "{off}");
                stalls += usize::from(silent);
            }
        }
        assert_eq!(stalls, 2);
    }
}

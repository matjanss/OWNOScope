//! Hameg's (and Rohde & Schwarz's) HMO. Written from the HMO3000 SCPI programmers
//! manual (and the one of the compact series, which agrees in all that is used here),
//! the answers an owner's HMO3054 gave, and what other projects do with these scopes and
//! their successors. No HMO has been seen working with it.
//!
//! - The offset is "subtracted" from the signal: the centre line shows it, with the
//!   trace's position left in the middle. The user manual has it added: the scaling
//!   that comes with the samples tells which (`see_offset`).
//! - `TIMebase:POSition` is the time of the screen's centre after the trigger (the
//!   reference point at 50 %). The manual does not say which way it counts; two other
//!   programs take it so, and the times that come with the samples show it.
//! - The samples are the screen's (`DATA:POINts DEFault`), unsigned bytes, scaled by
//!   `volts = byte × YINCrement + YORigin`; the header gives the first and last
//!   sample's time from the trigger and their number.
//! - Volts are taken to be at the probe's tip: the manual probe factor is set to 1,
//!   and the factor of a probe the scope recognises itself is taken out. Whether the
//!   trigger level has it is found out by reading the level back.
//! - `ACQuire:STATe?` is `RUN`, then `COMPlete` once all of a capture is there, or
//!   `BREak` if it was interrupted. `STOP` means that it stops when the capture is
//!   finished, so nothing is fetched then, unless it stays at that. A capture still
//!   waited for is ended with `BREak` before the next, as the manual warns of samples
//!   left incomplete by `STOP`.
//! - `SINGle` can be told to take several captures (segmented memory): that is
//!   switched off, and so is all that gives other samples than the converter's
//!   (average, envelope, peak detect, high resolution, inversion, zoom, roll).

use super::*;
use crate::scope::Samples;

/// Time after arming past which a finished state is believed, besides the screen, and
/// for which `STOP` has to last.
const SETTLE: f64 = 0.3;
/// The offset's limits, in volts at the input (the user manual of the HMO3000): at 1 and
/// 2 mV/div, up to 50 mV/div, and above.
const OFFSET: [(f64, f64); 3] = [(0.005, 0.2), (0.1, 1.0), (f64::INFINITY, 20.0)];

pub(super) struct Hameg {
    attn: [f64; 2],
    /// The trigger level is sent with a recognised probe's factor.
    scaled: bool,
    /// Which way `TIMebase:POSition` and the offset count.
    delay_sign: f64,
    offset_sign: f64,
    /// The state has been running since arming.
    busy: bool,
    /// Armed, and the capture not yet finished.
    waiting: bool,
    /// Since when the state is `STOP`, in seconds from arming.
    stopped: Option<f64>,
    forced: bool,
    repeats: Repeats,
}

impl Default for Hameg {
    fn default() -> Self {
        Hameg {
            attn: [1.0; 2],
            scaled: true,
            delay_sign: 1.0,
            offset_sign: 1.0,
            busy: false,
            waiting: false,
            stopped: None,
            forced: false,
            repeats: Repeats::default(),
        }
    }
}

impl Hameg {
    /// What came with the samples shows which way the offset counts (the manuals disagree)
    /// and the trigger's position (they do not say): half of the codes' range is the
    /// screen's centre, which shows the offset or minus it, and so for the time. True
    /// where one is the other way, which it is then taken to be.
    fn other_way(what: &str, sign: &mut f64, (centre, wanted, division): (f64, f64, f64)) -> bool {
        let turned = (centre - wanted).abs() > division && (centre + wanted).abs() < 0.5 * division;
        if turned {
            *sign = -*sign;
            log::note(&format!("{what} of {wanted} shows {centre} at the centre: it counts the other way"));
        }
        turned
    }
}

impl CommandSet for Hameg {
    fn capabilities(&self) -> Capabilities {
        // Ranges and timebases by the manual. The samples are the screen's 4,800 over its
        // 12 divisions; the HMO3054 takes 4 GS/s.
        base_capabilities(Lists {
            volts: (1e-3, 10.0),
            offset: &OFFSET,
            times: (1e-9, 50.0),
            rate: 4e9,
            record: 4800,
            on_screen: 4000,
            level: 5.0,
        })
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
            io.write(&format!("CHANnel{n}:POLarity NORMal"))?;
        }
        io.write("FORMat:DATA UINT,8")?;
        io.write("TIMebase:ZOOM:STATe OFF")?;
        io.write("TIMebase:ROLL:ENABle OFF")?;
        io.write("TIMebase:REFerence 50")?;
        io.write("ACQuire:SEGMented:STATe OFF")?;
        // For all the channels.
        io.write("CHANnel1:ARIThmetics OFF")?;
        io.write("ACQuire:PEAKdetect OFF")?;
        io.write("ACQuire:HRESolution OFF")?;
        // What this model or its options lack is no fault, and not worth a message.
        io.scpi.wait(TIMEOUT).map_err(fault)?;
        for e in io.scpi.errors().map_err(fault)? {
            log::note(&format!("at the start: {e}"));
        }
        Ok(())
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
            io.write(&format!("CHANnel{n}:SCALe {}", text(ch.volts_per_div * attn)))?;
            io.write(&format!("CHANnel{n}:POSition 0"))?;
            io.write(&format!("CHANnel{n}:OFFSet {}", text(self.offset_sign * ch.offset * attn)))?;
            io.write(&format!("CHANnel{n}:DATA:POINts DEFault"))?;
        }
        let tdiv = want.time_per_div;
        io.write(&format!("TIMebase:SCALe {}", text(tdiv)))?;
        let delay = (0.5 - want.trigger_at) * DIVS * tdiv;
        io.write(&format!("TIMebase:POSition {}", text(self.delay_sign * delay)))?;
        if let TriggerOn::Channel { channel, condition } = want.trigger.on {
            let n = channel + 1;
            // The program forces a capture itself in its Auto sweep.
            io.write("TRIGger:A:MODE NORMal")?;
            io.write("TRIGger:A:TYPE EDGE")?;
            io.write(&format!("TRIGger:A:SOURce CH{n}"))?;
            let slope = if condition.slope == Slope::Rising { "POSitive" } else { "NEGative" };
            io.write(&format!("TRIGger:A:EDGE:SLOPe {slope}"))?;
            let command = format!("TRIGger:A:LEVel{n}");
            io.set_level(
                (&command, "", &format!("{command}?")),
                (condition.level, self.attn[channel], want.channels[channel].volts_per_div / 25.0),
                &mut self.scaled,
            )?;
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
            let offset = self.offset_sign * io.number(&format!("CHANnel{n}:OFFSet?"))? / attn;
            channels.push(Channel { on, coupling, volts_per_div, offset });
        }
        let tdiv = io.number("TIMebase:SCALe?")?;
        let delay = self.delay_sign * io.number("TIMebase:POSition?")?;
        let source = io.ask("TRIGger:A:SOURce?")?;
        if source != format!("CH{}", trigger + 1) {
            (io.say)(format!("Hameg: the trigger stays on {source}; CH{} was asked for", trigger + 1));
        }
        let level = io.number(&format!("TRIGger:A:LEVel{}?", trigger + 1))? / self.attn[trigger];
        let slope = match io.ask("TRIGger:A:EDGE:SLOPe?")?.starts_with("NEG") {
            true => Slope::Falling,
            false => Slope::Rising,
        };
        Ok(Read { channels, tdiv, delay, level, slope })
    }

    fn arm(&mut self, io: &mut Io) -> Result<()> {
        if self.waiting {
            io.write("ACQuire:STATe BREak")?;
        }
        (self.busy, self.forced, self.stopped, self.waiting) = (false, false, None, true);
        io.write("SINGle")
    }

    fn done(&mut self, io: &mut Io, since: f64, tdiv: f64) -> Result<bool> {
        let state = io.ask("ACQuire:STATe?")?;
        let screen = SETTLE + 12.0 * tdiv;
        let done = match state.as_str() {
            s if s.starts_with("COMP") || s.starts_with("BRE") => self.busy || since > screen,
            s if s.starts_with("STOP") => {
                let stopped = *self.stopped.get_or_insert(since);
                // After running, or forced to end: it stays at that, and calls it finished.
                (self.busy || self.forced) && since - stopped > screen
            }
            s if s.starts_with("RUN") => {
                (self.busy, self.stopped) = (true, None);
                false
            }
            _ => return Err(Error::Failed(format!("Hameg: \"ACQuire:STATe?\" answered \"{state}\""))),
        };
        self.waiting = !done;
        Ok(done)
    }

    fn force(&mut self, io: &mut Io) -> Result<()> {
        self.forced = true;
        io.write("*TRG")
    }

    fn stop(&mut self, io: &mut Io) -> Result<()> {
        self.waiting = false;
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
            let step = io.number(&format!("CHANnel{n}:DATA:YINCrement?"))? / self.attn[c];
            let zero = io.number(&format!("CHANnel{n}:DATA:YORigin?"))? / self.attn[c];
            let tdiv = setup.time_per_div;
            let delay = ((first + last) / 2.0, (0.5 - setup.trigger_at) * DIVS * tdiv, tdiv);
            let offset = (zero + 127.5 * step, ch.offset, ch.volts_per_div);
            let delay_turned = Self::other_way("a trigger position", &mut self.delay_sign, delay);
            if Self::other_way("an offset", &mut self.offset_sign, offset) || delay_turned {
                self.set(io, setup)?;
                return Err(Error::Failed("set up the other way now".into()));
            }
            let data = io.block(&format!("CHANnel{n}:DATA?"))?;
            if data.len() as f64 != count {
                return Err(Error::Failed(format!("Hameg: CH{n} gave {} of {count} samples", data.len())));
            }
            channels.push(Some(Samples {
                raw: data.iter().map(|&b| b as i16).collect(),
                volts_per_step: step,
                volts_at_zero: zero,
            }));
        }
        self.repeats.check(self.busy, &channels)?;
        // With both channels off there is no header: say what was set.
        if rate == 0.0 {
            rate = setup.sample_rate;
        }
        Ok(Capture { frequency: vec![None; channels.len()], channels, sample_rate: rate, trigger_at, triggered: None })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::{self, Fake, next, opened, want};
    use super::*;

    const REPORT: &str = include_str!("../../../../tests/data/scopes/hameg-hmo3054.txt");

    /// 4,800 points over 12 divisions of the 1 V square of 1 kHz, as the manual
    /// describes them. What can be otherwise on a real one: "ends with" the state after
    /// a capture, "probe" a recognised one's factor, "level times it" the level multiplied
    /// by that, "delay turned" and "offset turned" the other way.
    fn scope_says(fake: &mut Fake, said: &str) -> bool {
        let has = |f: &Fake, key: &str| f.values.contains_key(key);
        let probe = |f: &Fake| f.values.get("probe").map_or(1.0, |p| p.parse::<f64>().unwrap());
        let times = |f: &Fake| {
            let sign = if has(f, "delay turned") { -1.0 } else { 1.0 };
            let (tdiv, centre) = (f.value("TIMebase:SCALe"), sign * f.value("TIMebase:POSition"));
            (centre - 6.0 * tdiv, 12.0 * tdiv / 4800.0)
        };
        // The screen's 8 divisions over the byte's range, from the lowest.
        let scaling = |f: &Fake, channel: &str| {
            let scale = f.value(&format!("{channel}:SCALe"));
            let sign = if has(f, "offset turned") { -1.0 } else { 1.0 };
            let offset = sign * f.value(&format!("{channel}:OFFSet"));
            (scale / 25.0, offset - 128.0 * scale / 25.0)
        };
        let Some((channel, what)) = said.split_once(":DATA") else {
            match said {
                "SINGle" => drop(fake.values.insert("asked".into(), "0".into())),
                "*TRG" => drop(fake.values.insert("forced".into(), String::new())),
                "STOP" | "ACQuire:STATe BREak" => drop(fake.values.insert("asked".into(), "9".into())),
                "ACQuire:STATe?" => {
                    let asked = fake.value("asked") + 1.0;
                    // Within the signal, or forced.
                    let level = fake.value("TRIGger:A:LEVel1") / probe(fake);
                    let triggered = level.abs() < 0.5 || has(fake, "forced");
                    let ends = fake.values.get("ends with").cloned().unwrap_or("COMP".into());
                    let state = match asked {
                        // Still of the capture before.
                        1.0 => ends.as_str(),
                        2.0 => "RUN",
                        3.0 if !triggered => "RUN",
                        3.0 => "STOP",
                        _ => ends.as_str(),
                    };
                    if asked != 3.0 || triggered {
                        fake.values.insert("asked".into(), asked.to_string());
                    }
                    if asked == 3.0 {
                        fake.values.remove("forced");
                    }
                    fake.say(state);
                }
                "*OPC?" => fake.say("1"),
                "SYST:ERR?" => {
                    let error = fake.values.remove("error");
                    fake.say(error.as_deref().unwrap_or("0,\"No error\""));
                }
                // An option it has not got.
                "ACQuire:SEGMented:STATe OFF" => {
                    fake.values.insert("error".into(), "-241,\"Hardware missing\"".into());
                }
                _ if said.ends_with(":SETup:TYPE?") => fake.say(if has(fake, "probe") { "10:1" } else { "NONE" }),
                _ if said.ends_with(":SETup:ATTenuation?") => fake.say(&probe(fake).to_string()),
                _ if said.starts_with("TRIGger:A:LEVel1 ") => {
                    let factor = if has(fake, "level times it") { probe(fake) } else { 1.0 };
                    let level = scpi::number(said).unwrap() * factor;
                    fake.values.insert("TRIGger:A:LEVel1".into(), format!("{level:E}"));
                }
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
                assert_eq!(fake.value("asked").min(4.0), 4.0, "fetched before it was complete");
                let (inc, origin) = scaling(fake, channel);
                let volts = |t: f64| fake::square(t) * probe(fake);
                let data: Vec<u8> =
                    (0..4800).map(|i| ((volts(first + i as f64 * step) - origin) / inc).round() as u8).collect();
                let block = scpi::make_block(&data);
                fake.answers.push_back(block);
            }
            _ => return false,
        }
        true
    }

    fn fake(otherwise: &[(&str, &str)]) -> Fake {
        let mut fake = Fake::new(REPORT, |a| a, scope_says);
        fake.values.insert("asked".into(), "9".into());
        for (key, value) in otherwise {
            fake.values.insert(key.to_string(), value.to_string());
        }
        fake
    }

    fn count(said: &[String], what: &str) -> usize {
        said.iter().filter(|s| *s == what).count()
    }

    #[test]
    fn sets_and_captures_the_screen() {
        let said = fake::sets_and_captures(fake(&[]));
        for what in ["CHANnel1:SCALe 5E-1", "CHANnel1:OFFSet 2.5E-1", "TIMebase:SCALe 5E-4", "TIMebase:POSition 1.5E-3"]
        {
            assert!(said.contains(&what.to_string()), "{what} in {said:?}");
        }
        // Triggered: armed once, neither forced nor interrupted.
        assert_eq!((count(&said, "SINGle"), count(&said, "*TRG"), count(&said, "ACQuire:STATe BREak")), (1, 0, 0));
    }

    #[test]
    fn what_the_scope_has_not_got_is_not_complained_of() {
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let s = said.clone();
        let link = Box::new(fake(&[]));
        let mut scope =
            ScpiScope::open(link, crate::clock::Stepping::new(0.0), Box::new(move |l| s.lock().unwrap().push(l)))
                .unwrap();
        scope.apply(&want()).unwrap();
        assert_eq!(*said.lock().unwrap(), [""; 0]);
    }

    #[test]
    fn a_recognised_probes_factor_is_taken_out() {
        for multiplied in [false, true] {
            let mut otherwise = vec![("probe", "10")];
            if multiplied {
                otherwise.push(("level times it", ""));
            }
            let fake = fake(&otherwise);
            let sent = fake.sent.clone();
            let (mut scope, took) = opened(fake, &want());
            assert_eq!(took, want());
            fake::check_square(&next(&mut scope).unwrap());
            assert!(sent.lock().unwrap().contains(&"CHANnel1:SCALe 5E0".to_string()));
        }
    }

    #[test]
    fn a_scope_whose_capture_ends_in_stop_is_believed_after_a_while() {
        let (mut scope, _) = opened(fake(&[("ends with", "STOP")]), &want());
        fake::check_square(&next(&mut scope).unwrap());
    }

    #[test]
    fn an_untriggered_capture_is_forced_in_the_auto_sweep() {
        let mut want = want();
        let TriggerOn::Channel { condition, .. } = &mut want.trigger.on else { unreachable!() };
        condition.level = 2.0;
        let fake = fake(&[]);
        let sent = fake.sent.clone();
        let (mut scope, _) = opened(fake, &want);
        next(&mut scope).unwrap();
        assert_eq!(count(&sent.lock().unwrap(), "*TRG"), 1);
    }

    #[test]
    fn an_offset_that_counts_the_other_way_is_turned() {
        let mut want = want();
        // More than a division, to be told from none.
        want.channels[0].offset = 0.75;
        let (mut scope, _) = opened(fake(&[("offset turned", "")]), &want);
        let c = next(&mut scope).unwrap();
        fake::check_square(&c);
        // The middle of the codes is at the offset wanted.
        assert!((c.channels[0].as_ref().unwrap().volts_at_zero + 128.0 * 0.02 - 0.75).abs() < 1e-6);
    }

    #[test]
    fn a_delay_that_counts_the_other_way_is_turned() {
        let fake = fake(&[("delay turned", "")]);
        let sent = fake.sent.clone();
        let (mut scope, _) = opened(fake, &want());
        let c = next(&mut scope).unwrap();
        fake::check_square(&c);
        // At 2 of 10 divisions, so 3 of the screen's 12: 400 samples each.
        assert_eq!(c.trigger_at.round(), 1200.0);
        let sent = sent.lock().unwrap();
        let delays: Vec<_> = sent.iter().filter(|s| s.starts_with("TIMebase:POSition ")).collect();
        assert_eq!(delays, ["TIMebase:POSition 1.5E-3", "TIMebase:POSition -1.5E-3"]);
    }
}

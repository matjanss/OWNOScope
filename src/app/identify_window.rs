//! "What is this signal": the Identify button, its window with what was found on each
//! input, and the click that sets up the trigger and decoder that go with a finding.

use super::tool_window::{contents, tool_window};
use std::time::Duration;

use super::ui_kit;
use super::*;
use crate::decode::Parity;
use crate::identify::{self, Decoder, Finding, Kind};
use crate::lang::{fill, tr};
use crate::settings::{Slope, TrigKind, WidthIs, fmt_si};

/// What Identify has found, and what it waits for.
#[derive(Default)]
pub(super) struct Identified {
    pub(super) findings: Vec<Finding>,
    /// Looked at once, so that "nothing found" is told from "not asked yet".
    pub(super) asked: bool,
    /// After auto set: look at the first capture made with its settings, from this time.
    pub(super) due: Option<Duration>,
}

/// The channels of a finding, as "CH1" or "CH1 + CH2".
fn channels(f: &Finding) -> String {
    f.channels.iter().map(|c| format!("CH{}", c + 1)).collect::<Vec<_>>().join(" + ")
}

fn percent(x: f64) -> String {
    format!("{:.1}", x * 100.0)
}

fn parity_letter(p: Parity) -> char {
    match p {
        Parity::None => 'N',
        Parity::Even => 'E',
        Parity::Odd => 'O',
    }
}

/// What the finding is, in a sentence.
fn describe(f: &Finding) -> String {
    let (hz, v) = (|x| fmt_si(x, "Hz"), |x| fmt_si(x, "V"));
    let ch = |i: usize| (f.channels.get(i).copied().unwrap_or(0) + 1).to_string();
    match &f.kind {
        Kind::Dc { level } => fill(tr("DC {}"), &[&v(*level)]),
        Kind::Step { rising, low, high } => {
            let text =
                if *rising { tr("A single rising edge, {} to {}") } else { tr("A single falling edge, {} to {}") };
            fill(text, &[&v(*low), &v(*high)])
        }
        Kind::Clock { freq, duty, low, high } => {
            fill(tr("Clock {}, duty {} %, {} to {}"), &[&hz(*freq), &percent(*duty), &v(*low), &v(*high)])
        }
        Kind::Pwm { freq, duty_min, duty_max } => {
            fill(tr("PWM {}, duty {} to {} %"), &[&hz(*freq), &percent(*duty_min), &percent(*duty_max)])
        }
        Kind::PulseTrain { freq, width, anomalies: 0, .. } => {
            fill(tr("Pulse train {}, {} wide"), &[&hz(*freq), &fmt_si(*width, "s")])
        }
        Kind::PulseTrain { freq, width, anomalies, .. } => fill(
            tr("Pulse train {}, {} wide, {} odd or missing pulses"),
            &[&hz(*freq), &fmt_si(*width, "s"), &anomalies.to_string()],
        ),
        Kind::Uart { baud, idle_high, data_bits, parity, characters } => {
            let format = format!("{data_bits}{}1", parity_letter(*parity));
            let mut text = fill(
                tr("UART {} baud {}, {} characters read"),
                &[&format!("{baud:.0}"), &format, &characters.to_string()],
            );
            if !idle_high {
                text += " ";
                text += tr("(line rests low)");
            }
            text
        }
        Kind::Can { rate, fd: false, frames, .. } => {
            fill(tr("CAN {}, {} frames with a good CRC"), &[&fmt_si(*rate, "bit/s"), &frames.to_string()])
        }
        Kind::Can { rate, data_rate, frames, .. } => fill(
            tr("CAN FD {}, data at {}, {} frames with a good CRC"),
            &[&fmt_si(*rate, "bit/s"), &fmt_si(data_rate.unwrap_or(*rate), "bit/s"), &frames.to_string()],
        ),
        Kind::OneWire { resets, bytes } => {
            fill(tr("1-Wire, {} resets, {} bytes read"), &[&resets.to_string(), &bytes.to_string()])
        }
        Kind::Lin { baud, frames } => fill(tr("LIN {} baud, {} frames"), &[&format!("{baud:.0}"), &frames.to_string()]),
        Kind::I2c { rate, addresses } => fill(
            tr("I2C {}, {} addresses (SDA CH{}, SCL CH{})"),
            &[&fmt_si(*rate, "Hz"), &addresses.to_string(), &ch(0), &ch(1)],
        ),
        Kind::Spi { rate, mode, bits, words } => fill(
            tr("SPI mode {} {}, {} bits, {} words (clock CH{}, data CH{})"),
            &[&mode.to_string(), &hz(*rate), &bits.to_string(), &words.to_string(), &ch(0), &ch(1)],
        ),
        Kind::Irregular { edge_rate, low, high } => fill(
            tr("Digital signal, no pattern found: {} edges per second, {} to {}"),
            &[&format!("{edge_rate:.0}"), &v(*low), &v(*high)],
        ),
        Kind::NoSignal { swing } => {
            fill(tr("No signal: only picks up {} from the other input"), &[&fmt_si(*swing, "V")])
        }
        Kind::Sine { freq, amp } => fill(tr("Sine {}, {} peak"), &[&hz(*freq), &v(*amp)]),
        Kind::Mains { freq, vrms } => fill(tr("Mains {}, {} RMS"), &[&hz(*freq), &v(*vrms)]),
        Kind::Triangle { freq, amp } => fill(tr("Triangle {}, {} peak"), &[&hz(*freq), &v(*amp)]),
        Kind::Sawtooth { freq, amp, rising } => fill(
            tr("Sawtooth {} ({}), {} peak"),
            &[&hz(*freq), &tr(if *rising { "rising" } else { "falling" }), &v(*amp)],
        ),
        Kind::Periodic { freq, thd } => fill(tr("Periodic signal {}, distortion {} %"), &[&hz(*freq), &percent(*thd)]),
        Kind::Noise { rms } => fill(tr("Noise, {} RMS"), &[&v(*rms)]),
    }
}

fn decoder_protocol(d: &Decoder) -> Protocol {
    match d {
        Decoder::Uart(_) => Protocol::Uart,
        Decoder::I2c(_) => Protocol::I2c,
        Decoder::Spi(_) => Protocol::Spi,
        Decoder::Can(_) => Protocol::Can,
        Decoder::Lin(_) => Protocol::Lin,
        Decoder::OneWire(_) => Protocol::OneWire,
    }
}

/// What a click on Apply will do.
fn offer(f: &Finding) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(t) = f.trigger {
        let source = (t.source + 1).to_string();
        parts.push(match t.width {
            None => {
                let slope = if t.slope == Slope::Rising { tr("rising") } else { tr("falling") };
                fill(tr("Trigger: CH{} {} edge at {}"), &[&source, &slope, &fmt_si(t.level, "V")])
            }
            Some((is, seconds)) => {
                let polarity = if t.slope == Slope::Rising { tr("positive") } else { tr("negative") };
                let than = if is == WidthIs::Shorter { tr("shorter than") } else { tr("longer than") };
                fill(
                    tr("Trigger: CH{} {} pulse {} {} at {}"),
                    &[&source, &polarity, &than, &fmt_si(seconds, "s"), &fmt_si(t.level, "V")],
                )
            }
        });
    }
    if let Some(d) = &f.decoder {
        parts.push(fill(tr("Decoder: {}"), &[&tr(decoder_protocol(d).label())]));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

impl OscApp {
    /// Name what is on the inputs now, from the capture on screen.
    pub(super) fn identify_now(&mut self) {
        let Some(f) = self.frame.clone() else {
            self.message = Some(tr("Nothing captured yet.").into());
            return;
        };
        self.identified.findings = identify::identify_frame(&f, self.s.ignore_crosstalk);
        self.identified.asked = true;
        self.identified.due = None;
        self.show_identify = true;
    }

    /// After auto set, when asked for in Settings: look once the first capture made
    /// with the new settings has come.
    pub(super) fn identify_after_auto_set(&mut self) {
        if self.s.identify_with_auto_set {
            // As long as auto set itself waits for a capture of the new settings.
            let wait = Duration::from_secs_f64(crate::settings::HDIVS * self.st().tdiv() * 1.2 + 0.2);
            self.identified.due = Some(self.started.elapsed() + wait);
        }
    }

    /// Called with every new capture.
    pub(super) fn identify_frame(&mut self) {
        let Some(due) = self.identified.due else { return };
        if self.auto.is_some() || self.started.elapsed() < due {
            return;
        }
        let Some(f) = &self.frame else { return };
        // A capture of the ranges that auto set chose.
        if f.settings.ch != self.s.settings.ch || f.settings.time_per_div != self.s.settings.time_per_div {
            return;
        }
        self.identify_now();
    }

    /// Set up the trigger and the decoder of a finding.
    pub(super) fn apply_finding(&mut self, f: &Finding) {
        if let Some(t) = f.trigger {
            let trigger = &mut self.s.settings.trigger;
            trigger.kind = if t.width.is_some() { TrigKind::Pulse } else { TrigKind::Edge };
            if let Some((is, seconds)) = t.width {
                (trigger.width_is, trigger.width) = (is, seconds);
            }
            trigger.external = false;
            trigger.alternate = false;
            trigger.source = Chan::of(t.source);
            trigger.level = t.level;
            trigger.slope = t.slope;
        }
        let Some(d) = &f.decoder else { return };
        self.s.decode_on = true;
        self.s.protocol = decoder_protocol(d);
        match *d {
            Decoder::Uart(u) => self.s.uart = u,
            Decoder::I2c(i) => self.s.i2c = i,
            Decoder::Spi(s) => self.s.spi = s,
            Decoder::Can(c) => self.s.can = c,
            Decoder::Lin(l) => self.s.lin = l,
            Decoder::OneWire(o) => self.s.onewire = o,
        }
        self.message = Some(fill(tr("Set up: {}"), &[&offer(f).unwrap_or_default()]));
    }

    pub(super) fn identify_window(&mut self, ctx: &egui::Context) {
        tool_window("Identify signals").default_size([520.0, 360.0]).show(
            self,
            ctx,
            |app| &mut app.show_identify,
            Self::identify_body,
        );
    }

    fn identify_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let mut apply = None;
        contents(ui, |ui| {
            if self.identified.findings.is_empty() {
                let text = if self.identified.asked {
                    tr("Nothing found: no signal on the inputs.")
                } else {
                    tr("Press Identify to name what is on the inputs.")
                };
                ui.label(RichText::new(text).weak());
            }
            for (i, f) in self.identified.findings.iter().enumerate() {
                ui_kit::group(ui, pal, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(channels(f)).strong());
                        ui.label(
                            RichText::new(fill(tr("{} % sure"), &[&format!("{:.0}", f.confidence * 100.0)]))
                                .weak()
                                .small(),
                        );
                    });
                    ui.label(describe(f));
                    if let Some(text) = offer(f) {
                        ui.horizontal(|ui| {
                            if ui
                                .button(tr("Apply"))
                                .on_hover_text(tr("Set the trigger and the decoder as shown"))
                                .clicked()
                            {
                                apply = Some(i);
                            }
                            ui.label(RichText::new(text).weak().small());
                        });
                    }
                });
            }
            if ui.button(tr("Identify again")).clicked() {
                self.identify_now();
            }
        });
        if let Some(f) = apply.and_then(|i| self.identified.findings.get(i).cloned()) {
            self.apply_finding(&f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::i2c::I2cSettings;
    use crate::identify::Trigger;
    use crate::settings::SourcePref;

    fn app() -> OscApp {
        let ctx = egui::Context::default();
        let mut s = super::super::Saved::default();
        s.settings.source = SourcePref::Demo;
        OscApp::build(&ctx, s, None)
    }

    #[test]
    fn applying_a_finding_sets_the_trigger_and_the_decoder_and_nothing_else() {
        let mut app = app();
        let before = app.s.settings;
        let found = Finding {
            channels: vec![1, 0],
            kind: Kind::I2c { rate: 100_000.0, addresses: 2 },
            confidence: 0.9,
            trigger: Some(Trigger { source: 1, level: 1.65, slope: Slope::Falling, width: None }),
            decoder: Some(Decoder::I2c(I2cSettings { scl: Chan::CH1 })),
        };
        assert!(!app.s.decode_on, "nothing is decoded before the click");
        app.apply_finding(&found);
        let t = app.st().trigger;
        assert!(t.source == Chan::CH2 && t.level == 1.65 && t.slope == Slope::Falling && t.kind == TrigKind::Edge);
        assert!(app.s.decode_on && app.s.protocol == Protocol::I2c && app.s.i2c.scl == Chan::CH1);
        // The ranges and the timebase are the operator's.
        assert_eq!((app.st().time_per_div, app.st().ch), (before.time_per_div, before.ch));
        app.close();
    }

    #[test]
    fn a_pulse_width_trigger_is_set_as_one() {
        let mut app = app();
        let found = Finding {
            channels: vec![0],
            kind: Kind::OneWire { resets: 1, bytes: 9 },
            confidence: 0.85,
            trigger: Some(Trigger {
                source: 0,
                level: 1.65,
                slope: Slope::Falling,
                width: Some((WidthIs::Longer, 400e-6)),
            }),
            decoder: Some(Decoder::OneWire(crate::decode::onewire::OneWireSettings { channel: Chan::CH1 })),
        };
        let text = offer(&found).unwrap();
        assert!(text.contains("negative pulse longer than 400.0 µs"), "{text}");
        app.apply_finding(&found);
        let t = app.st().trigger;
        assert!(t.kind == TrigKind::Pulse && t.slope == Slope::Falling && t.width_is == WidthIs::Longer);
        assert!((t.width - 400e-6).abs() < 1e-9);
        assert!(app.s.protocol == Protocol::OneWire && app.s.decode_on);
        app.close();
    }

    #[test]
    fn every_kind_has_a_sentence_and_a_finding_with_nothing_to_set_offers_nothing() {
        let found = Finding {
            channels: vec![0],
            kind: Kind::Noise { rms: 0.01 },
            confidence: 0.6,
            trigger: None,
            decoder: None,
        };
        assert!(offer(&found).is_none());
        assert!(describe(&found).starts_with("Noise"));
        let uart = Finding {
            channels: vec![0],
            kind: Kind::Uart { baud: 9600.0, idle_high: false, data_bits: 8, parity: Parity::Even, characters: 12 },
            confidence: 0.9,
            trigger: None,
            decoder: None,
        };
        let text = describe(&uart);
        assert!(text.contains("9600") && text.contains("8E1") && text.contains("rests low"), "{text}");
    }

    #[test]
    fn auto_set_identifies_only_when_preferences_say_so() {
        let mut app = app();
        app.identify_after_auto_set();
        assert!(app.identified.due.is_none() && !app.s.identify_with_auto_set);
        app.s.identify_with_auto_set = true;
        app.identify_after_auto_set();
        assert!(app.identified.due.is_some());
        app.close();
    }
}

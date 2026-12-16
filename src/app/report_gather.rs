//! What goes into a test report, taken from the window as it is, and saving it with
//! a picture of the window.

use super::screen::{math_label, trigger_text};
use super::*;
use crate::report::{self, Report, Section};
use crate::settings::MAX_CHANNELS;
use ownoscope_instruments::lock::Locked;

/// A report asked for: where it goes, and whether to open it afterwards.
pub(super) struct ReportRequest {
    path: PathBuf,
    open: bool,
}

fn row<const N: usize>(cells: [&str; N]) -> Vec<String> {
    cells.map(String::from).to_vec()
}

impl OscApp {
    /// Ask where to save a report. For printing it goes to a temporary file that the
    /// browser opens.
    pub(super) fn test_report(&mut self, print: bool) {
        let path = if print {
            Some(std::env::temp_dir().join(format!("ownoscope-report-{}.html", std::process::id())))
        } else {
            rfd::FileDialog::new().add_filter("Web page", &["html"]).set_file_name("report.html").save_file()
        };
        if let Some(path) = path {
            self.report_request = Some(ReportRequest { path, open: print });
        }
    }

    pub(super) fn handle_report_request(&mut self, ctx: &egui::Context) {
        let Some(request) = self.report_request.take() else { return };
        let content = self.report();
        self.message = Some(if request.open {
            "Opening the report in the browser: print it from there.".into()
        } else {
            format!("Saving the report as {}", request.path.display())
        });
        let outcome = self.report_outcome.clone();
        let ctx2 = ctx.clone();
        ctx.request_screenshot(move |img| {
            let [w, h] = img.size;
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
            let mut png = std::io::Cursor::new(Vec::new());
            let picture = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
                .and_then(|i| i.write_to(&mut png, image::ImageFormat::Png).ok())
                .map(|()| png.into_inner());
            let page = report::html(&content, picture.as_deref());
            let written = std::fs::write(&request.path, page)
                .map_err(|e| e.to_string())
                .and_then(|()| if request.open { report::open_in_browser(&request.path) } else { Ok(()) });
            if let Err(e) = written {
                *outcome.locked() = Some(format!("Could not make the report: {e}"));
            }
            ctx2.request_repaint();
        });
    }

    /// The report's content as things are now.
    pub(super) fn report(&self) -> Report {
        let st = self.frame.as_ref().map_or(*self.st(), |f| Settings { ch: f.settings.ch, ..*self.st() });
        let mut r = Report { title: "OWNO Scope test report".into(), ..Default::default() };
        let taken = self.frame.as_ref().map_or(0.0, |f| f.time);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let day = |t: f64| format!("{} {} UTC", acquisition::date_text(t), acquisition::clock_text(t));
        r.when = format!("Made {}", day(now));
        if taken > 0.0 {
            r.when.push_str(&format!("; capture taken {}", day(taken)));
        }
        for c in 0..MAX_CHANNELS {
            if self.analysis.clipped[c] {
                r.warnings.push(format!("{} is overloaded: its readings are not to be trusted.", st.channel_label(c)));
            }
        }
        let source = match self.frame.as_ref().map(|f| f.source) {
            Some(SourceKind::Scope) => match &self.status() {
                Status::Connected(info) => info.clone(),
                _ => "scope".into(),
            },
            Some(SourceKind::File) => {
                self.opened.as_ref().map_or("saved capture".into(), |o| format!("file {}", o.name))
            }
            Some(SourceKind::Demo) => "demo signal (no scope)".into(),
            Some(SourceKind::Sound) => "sound input of the computer (not calibrated)".into(),
            None => "nothing captured".into(),
        };
        if self.frame.as_ref().is_some_and(|f| !f.triggered) {
            r.warnings.push("The capture was not triggered.".into());
        }

        let mut channels = vec![row(["Channel", "Scale", "Coupling", "Probe", "Position", "Filter", "Inverted"])];
        for (c, cs) in st.ch.iter().enumerate() {
            if !cs.on {
                channels.push(vec![st.channel_label(c), "off".into()]);
                continue;
            }
            let filter = match (cs.low_pass > 0.0, cs.filter.is_band()) {
                (false, _) => "off".into(),
                (true, false) => format!("{} {}", cs.filter.label(), fmt_si(cs.low_pass, "Hz")),
                (true, true) => {
                    format!("{} {} to {}", cs.filter.label(), fmt_si(cs.low_pass, "Hz"), fmt_si(cs.upper, "Hz"))
                }
            };
            channels.push(vec![
                st.channel_label(c),
                format!("{}/div", fmt_knob(cs.vdiv(), cs.unit())),
                format!("{:?}", cs.coupling),
                format!("×{}", cs.probe),
                format!("{:+.2} div", cs.offset_div),
                filter,
                if cs.invert { "yes".into() } else { "no".into() },
            ]);
        }
        r.sections.push(Section { heading: "Channels".into(), rows: channels });

        let math = match self.s.math {
            MathOp::Formula(f) => f.text().to_string(),
            m => math_label(m).to_string(),
        };
        let mut setup = vec![
            row(["Setting", "Value"]),
            vec!["Source".into(), source],
            vec!["Time".into(), format!("{}/div", fmt_knob(st.tdiv(), "s"))],
            vec!["Sample rate".into(), fmt_si(self.sample_rate(), "S/s")],
            vec![
                "Trigger".into(),
                format!("CH{} {} ({:?})", st.trigger.source.index() + 1, trigger_text(&st), st.trigger.mode),
            ],
            vec!["Acquire".into(), format!("{}, average {}", st.acquire.label(), st.average)],
            vec!["Math".into(), math],
        ];
        if let Some((a, b)) = self.gate() {
            setup.push(vec!["Readings between".into(), format!("{} and {}", fmt_si(a, "s"), fmt_si(b, "s"))]);
        }
        r.sections.push(Section { heading: "Settings".into(), rows: setup });

        let mut readings = vec![row(["Trace", "Reading", "Now", "Mean", "Lowest", "Highest", "Std. dev.", "Captures"])];
        let math_unit = self.frame.as_ref().and_then(|f| analysis::math_trace(self.s.math, f)).map(|m| m.unit);
        let traces = [
            (st.ch[0].on, st.channel_label(0), self.analysis.meas[0], &self.meas_stats[0], st.ch[0].unit()),
            (st.ch[1].on, st.channel_label(1), self.analysis.meas[1], &self.meas_stats[1], st.ch[1].unit()),
            (math_unit.is_some(), "Math".into(), self.analysis.math, &self.math_stats, math_unit.unwrap_or_default()),
        ];
        for (shown, name, meas, stats, unit) in traces {
            let Some(meas) = meas.filter(|_| shown) else { continue };
            for &metric in &self.s.metrics {
                let text = |v: f64| metric.format_in(v, unit);
                let stats = &stats[metric as usize];
                let of = |v: f64| if stats.n == 0 { "--".into() } else { text(v) };
                readings.push(vec![
                    name.clone(),
                    metric.label().into(),
                    metric.value(&meas).map_or("--".into(), text),
                    of(stats.mean()),
                    of(stats.min),
                    of(stats.max),
                    of(stats.std()),
                    stats.n.to_string(),
                ]);
            }
        }
        r.sections.push(Section { heading: "Readings".into(), rows: readings });

        if self.s.delay_shown && self.stats.n > 0 {
            let d = self.s.delay;
            let name = format!(
                "CH{} {} to CH{} {}",
                d.from_ch.index() + 1,
                d.from_slope.symbol(),
                d.to_ch.index() + 1,
                d.to_slope.symbol()
            );
            let s = &self.stats;
            let t = |v: f64| fmt_si(v, "s");
            r.sections.push(Section {
                heading: "Delay".into(),
                rows: vec![
                    row(["Edges", "Last", "Mean", "Lowest", "Highest", "Std. dev.", "Captures"]),
                    vec![name, t(s.last), t(s.mean()), t(s.min), t(s.max), t(s.std()), s.n.to_string()],
                ],
            });
        }

        let mask = self.core().mask().read();
        if mask.passed + mask.failed > 0 {
            let total = mask.passed + mask.failed;
            let mut rows = vec![
                row(["Mask test", "Value"]),
                vec!["Captures judged".into(), total.to_string()],
                vec!["Passed".into(), mask.passed.to_string()],
                vec!["Failed".into(), format!("{} ({:.2} %)", mask.failed, 100.0 * mask.failed as f64 / total as f64)],
            ];
            rows.push(vec!["Result".into(), if mask.failed == 0 { "PASS".into() } else { "FAIL".into() }]);
            r.sections.push(Section { heading: "Mask test".into(), rows });
        }
        r
    }
}

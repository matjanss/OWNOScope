//! One reading over many captures: a chart of its value against time and a histogram
//! of how often each value came.

use super::controls::channel_options;
use super::tool_window::contents;
use super::*;
use crate::lang::{fill, tr};
use crate::settings::MAX_CHANNELS;

/// `TrendOf::trace` for the delay between edges; 0 and 1 are the channels.
pub(super) const DELAY: usize = MATH_CURSOR + 1;
pub(super) const BINS: usize = 60;

/// The reading whose trend is looked at.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct TrendOf {
    /// A channel, `MATH_CURSOR` for the math trace, or `DELAY`.
    pub trace: usize,
    /// Which reading of that trace; the delay has only one.
    pub metric: Metric,
}

impl Default for TrendOf {
    fn default() -> Self {
        TrendOf { trace: DELAY, metric: Metric::Frequency }
    }
}

/// A number for a file: all that the reading holds.
fn number(v: f64) -> String {
    format!("{v:.9e}")
}

/// `time_s` from the first value, the same moment in seconds since 1970, and the value.
fn values_csv(name: &str, times: &[f64], values: &[f64]) -> String {
    let first = times.first().copied().unwrap_or(0.0);
    let mut out = format!("time_s,unix_s,{name}\n");
    for (t, v) in times.iter().zip(values) {
        out.push_str(&format!("{:.3},{t:.3},{}\n", t - first, number(*v)));
    }
    out
}

fn histogram_csv(name: &str, values: &[f64]) -> String {
    let mut out = format!("{name}_from,{name}_to,count\n");
    if let Some((lo, hi, count)) = measure::histogram(values.iter().copied(), BINS) {
        let step = (hi - lo) / count.len() as f64;
        for (i, n) in count.iter().enumerate() {
            let from = lo + i as f64 * step;
            out.push_str(&format!("{},{},{n}\n", number(from), number(from + step)));
        }
    }
    out
}

/// A span of time as people say it.
pub(super) fn span_text(seconds: f64) -> String {
    if seconds < 120.0 {
        format!("{seconds:.1} s")
    } else if seconds < 7200.0 {
        format!("{:.1} min", seconds / 60.0)
    } else {
        format!("{:.2} h", seconds / 3600.0)
    }
}

/// A chart of values against time (seconds since 1970, in order). Where several
/// values share a column of the screen, their whole range shows.
pub(super) fn time_chart(
    ui: &mut Ui,
    pal: &theme::Palette,
    size: egui::Vec2,
    times: &[f64],
    values: &[f64],
    color: Color32,
    text: &dyn Fn(f64) -> String,
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, pal.background);
    let n = times.len().min(values.len());
    if n == 0 {
        return;
    }
    let (lo, hi) = values[..n].iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    // A value that never changes still needs a height to be drawn in.
    let margin = if hi > lo { 0.0 } else { (hi.abs() * 0.01).max(1e-12) };
    let (bottom, top) = (lo - margin, hi + margin);
    let (first, span) = (times[0], (times[n - 1] - times[0]).max(1e-3));
    let plot = rect.shrink2(vec2(4.0, 16.0));
    let x_of = |t: f64| plot.left() + ((t - first) / span) as f32 * plot.width();
    let y_of = |v: f64| plot.bottom() - ((v - bottom) / (top - bottom)) as f32 * plot.height();
    let stroke = Stroke::new(1.2, color);
    let mut line = Vec::new();
    // The column being collected: its place, lowest and highest value.
    let mut column: Option<(i32, f64, f64)> = None;
    let flush = |line: &mut Vec<Pos2>, (x, a, b): (i32, f64, f64)| {
        line.push(pos2(x as f32, y_of(a)));
        if b > a {
            line.push(pos2(x as f32, y_of(b)));
        }
    };
    for i in 0..n {
        let (x, v) = (x_of(times[i]).round() as i32, values[i]);
        match &mut column {
            Some((at, a, b)) if *at == x => (*a, *b) = (a.min(v), b.max(v)),
            _ => {
                if let Some(done) = column.replace((x, v, v)) {
                    flush(&mut line, done);
                }
            }
        }
    }
    if let Some(done) = column {
        flush(&mut line, done);
    }
    if line.len() < 2 {
        p.circle_filled(line[0], 2.0, color);
    } else {
        p.line(line, stroke);
    }
    let font = FontId::monospace(11.0);
    p.text(rect.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, text(hi), font.clone(), pal.label);
    // The two ends can read alike: the distance between them says more.
    let mut low = text(lo);
    if low == text(hi) && hi > lo {
        low.push_str(&fill(tr("   spread {}"), &[&text(hi - lo)]));
    }
    p.text(rect.left_bottom() + vec2(4.0, -2.0), Align2::LEFT_BOTTOM, low, font.clone(), pal.label);
    p.text(rect.right_bottom() + vec2(-4.0, -2.0), Align2::RIGHT_BOTTOM, span_text(span), font, pal.label);
    if let Some(at) = resp.hover_pos() {
        let t = first + ((at.x - plot.left()) / plot.width()) as f64 * span;
        let after = times[..n].partition_point(|&x| x < t).min(n - 1);
        let i = if after > 0 && t - times[after - 1] < times[after] - t { after - 1 } else { after };
        p.circle_filled(pos2(x_of(times[i]), y_of(values[i])), 3.0, pal.cursor);
        resp.on_hover_text_at_pointer(format!(
            "{}\nafter {}  ({} UTC)",
            text(values[i]),
            span_text(times[i] - first),
            acquisition::clock_text(times[i])
        ));
    }
}

/// Bars that count how often values came in `BINS` steps from the lowest to the highest.
pub(super) fn histogram_chart(
    ui: &mut Ui,
    pal: &theme::Palette,
    size: egui::Vec2,
    values: &[f64],
    color: Color32,
    text: &dyn Fn(f64) -> String,
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, pal.background);
    let Some((lo, hi, count)) = measure::histogram(values.iter().copied(), BINS) else { return };
    let most = count.iter().copied().max().unwrap_or(1).max(1) as f32;
    let width = rect.width() / count.len() as f32;
    for (i, &n) in count.iter().enumerate() {
        let height = (rect.height() - 4.0) * n as f32 / most;
        let x = rect.left() + i as f32 * width;
        let bar = Rect::from_min_max(pos2(x + 0.5, rect.bottom() - height), pos2(x + width - 0.5, rect.bottom()));
        p.rect_filled(bar, 0.0, color.gamma_multiply(0.75));
    }
    if let Some(at) = resp.hover_pos() {
        let i = (((at.x - rect.left()) / width) as usize).min(count.len() - 1);
        let step = (hi - lo) / count.len() as f64;
        let range = format!("{} … {}: {}", text(lo + i as f64 * step), text(lo + (i + 1) as f64 * step), count[i]);
        resp.on_hover_text_at_pointer(range);
    }
}

impl OscApp {
    /// The statistics, name and unit of a reading.
    fn trend_source(&self, of: TrendOf) -> (&Stats, String, &'static str) {
        match of.trace {
            DELAY => (&self.stats, tr("Delay").into(), "s"),
            MATH_CURSOR => {
                let unit =
                    self.frame.as_ref().and_then(|f| analysis::math_trace(self.s.math, f)).map_or("", |m| m.unit);
                (&self.math_stats[of.metric as usize], format!("Math {}", of.metric.label()), unit)
            }
            c => {
                let unit = self.frame.as_ref().map_or("V", |f| f.settings.ch[c.min(MAX_CHANNELS - 1)].unit());
                // Plain: it becomes a column name in files.
                let name = format!("CH{} {}", c.min(MAX_CHANNELS - 1) + 1, of.metric.label());
                (&self.meas_stats[c.min(MAX_CHANNELS - 1)][of.metric as usize], name, unit)
            }
        }
    }

    pub(super) fn trend_window(&mut self, ctx: &egui::Context) {
        if !self.open.trend || self.s.trend.trace > 1 {
            self.trend_counted.forget();
        } else {
            let c = self.s.trend.trace;
            self.trend_counted.collect(self.core.core(), self.frame.as_ref(), c, super::counter_window::VIEW_GATE);
        }
        if !self.open.trend {
            return;
        }
        tool_window("Trend").lively().default_size([560.0, 420.0]).show(
            self,
            ctx,
            |app| &mut app.open.trend,
            Self::trend_body,
        );
    }

    fn trend_body(&mut self, ui: &mut Ui) {
        let mut of = self.s.trend;
        let mut save = None;
        let colours = self.screen_colours();
        let pal = self.screen_pal();
        let ui_pal = self.ui_pal();
        let ui_colours = self.ui_colours();
        let mut traces: Vec<(usize, RichText)> = channel_options(self.st(), ui_colours);
        if self.s.math != MathOp::Off {
            traces.push((MATH_CURSOR, RichText::new(tr("Math")).color(ui_colours.math())));
        }
        traces.push((DELAY, RichText::new(tr("Delay"))));
        contents(ui, |ui| {
            ui_kit::group(ui, ui_pal, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "trace", "", |ui| {
                        ui_kit::segmented(ui, ui_pal, &mut of.trace, &traces);
                    });
                    if of.trace != DELAY {
                        ui_kit::field(ui, ui_pal, "metric", "", |ui| {
                            let name = |m: &Metric| tr(m.label()).to_string();
                            ui_kit::pick(ui, "trend_metric", 140.0, &mut of.metric, &Metric::ALL, name);
                        });
                    }
                });
            });
            let (stats, name, unit) = self.trend_source(of);
            let text = |v: f64| match of.trace {
                DELAY => fmt_si(v, "s"),
                _ => of.metric.format_in(v, unit),
            };
            let steady = |v: f64| match of.trace {
                DELAY => fmt_steady(v, "s"),
                _ => of.metric.steady_in(v, unit),
            };
            if stats.history.is_empty() {
                ui.label(tr("Nothing collected yet: the values come from triggered captures."));
                return;
            }
            let values: Vec<f64> = stats.history.iter().copied().collect();
            let times: Vec<f64> = stats.times.iter().copied().collect();
            ui.label(
                RichText::new(format!(
                    "{:>5} values   mean {}   σ {}   peak to peak {}",
                    values.len(),
                    steady(stats.mean()),
                    steady(stats.std()),
                    steady(stats.max - stats.min)
                ))
                .monospace(),
            );
            if of.trace <= 1 {
                ui.horizontal(|ui| {
                    ui_kit::name(ui, ui_pal, tr("Frequency"));
                    ui.monospace(self.trend_counted.line())
                        .on_hover_text(tr("The frequency counter, over a gate of 1 s"));
                });
            }
            let color = match of.trace {
                DELAY => pal.delay,
                MATH_CURSOR => colours.math(),
                c => colours.ch(c),
            };
            let height = ((ui.available_height() - 70.0) / 2.0).clamp(80.0, 1000.0);
            let width = ui.available_width();
            time_chart(ui, pal, vec2(width, height), &times, &values, color, &text);
            ui.label(RichText::new(tr("How often each value came")).weak().small());
            histogram_chart(ui, pal, vec2(width, height), &values, color, &text);
            // A column name without spaces, such as "ch1_frequency".
            let column = name.to_lowercase().replace(' ', "_").replace(['+', '−', '→'], "");
            ui.horizontal(|ui| {
                if ui.button(tr("Save values…")).clicked() {
                    save = Some((values_csv(&column, &times, &values), "trend.csv"));
                }
                if ui.button(tr("Save histogram…")).clicked() {
                    save = Some((histogram_csv(&column, &values), "histogram.csv"));
                }
                if ui.button(tr("Reset")).on_hover_text(tr("Clear all statistics")).clicked() {
                    self.reset_statistics();
                }
            });
        });
        self.s.trend = of;
        if let Some((text, name)) = save {
            self.save_text(text, name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trend_files_hold_every_value_with_its_time() {
        let csv = values_csv("ch1_vpp", &[100.0, 100.5, 102.0], &[1.0, 2.0, 3.0]);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "time_s,unix_s,ch1_vpp");
        assert_eq!(lines[3], "2.000,102.000,3.000000000e0");
        let csv = histogram_csv("delay", &[0.0, 1.0, 1.0, 6.0]);
        assert_eq!(csv.lines().count(), BINS + 1);
        let total: u32 = csv.lines().skip(1).map(|l| l.rsplit(',').next().unwrap().parse::<u32>().unwrap()).sum();
        assert_eq!(total, 4);
        assert_eq!(histogram_csv("delay", &[]).lines().count(), 1);
    }

    #[test]
    fn long_times_are_told_in_minutes_and_hours() {
        assert_eq!(span_text(5.0), "5.0 s");
        assert_eq!(span_text(600.0), "10.0 min");
        assert_eq!(span_text(36_000.0), "10.00 h");
    }
}

//! A picture of a whole capture as an SVG drawing: every sample of the record, also
//! what lies beside the screen, with the screen's scales. Pure, tested.

use crate::acquisition::{self, Frame};
use crate::analysis;
use crate::settings::MAX_CHANNELS;
use crate::settings::{MathOp, Settings, VDIVS, fmt_knob, fmt_si};

/// Height of the plot and the margins around it, in the drawing's units.
const PLOT_HEIGHT: f64 = 640.0;
const LEFT: f64 = 20.0;
const TOP: f64 = 70.0;
const BOTTOM: f64 = 40.0;
/// Widths of one time division: wide enough to read, and no drawing without end.
const DIV_WIDTH: f64 = 200.0;
const WIDEST: f64 = 40_000.0;

const COLOURS: [&str; 3] = ["#b07800", "#0079b8", "#8a3ab9"];

/// Text as it may stand in the drawing.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The drawing of a capture, with the settings now chosen for scales and positions.
pub fn svg(f: &Frame, view: &Settings, math: MathOp) -> String {
    let samples = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
    let (start, end) = (f.t0, f.t0 + samples.saturating_sub(1) as f64 * f.dt);
    let tdiv = view.tdiv();
    let span = (end - start).max(tdiv * 1e-3);
    let width = (span / tdiv * DIV_WIDTH).clamp(1000.0, WIDEST);
    let x = |t: f64| LEFT + (t - start) / span * width;
    let div = PLOT_HEIGHT / VDIVS;
    // Divisions above the middle to a height on the drawing.
    let y = |divs: f64| TOP + PLOT_HEIGHT / 2.0 - divs * div;
    let (full_w, full_h) = (width + 2.0 * LEFT, PLOT_HEIGHT + TOP + BOTTOM);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{full_w:.0}\" height=\"{full_h:.0}\" \
         viewBox=\"0 0 {full_w:.0} {full_h:.0}\" font-family=\"sans-serif\" font-size=\"14\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n\
         <clipPath id=\"plot\"><rect x=\"{LEFT}\" y=\"{TOP}\" width=\"{width:.1}\" height=\"{PLOT_HEIGHT}\"/></clipPath>\n"
    );
    let line = |out: &mut String, x1: f64, y1: f64, x2: f64, y2: f64, colour: &str, extra: &str| {
        out.push_str(&format!(
            "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{colour}\"{extra}/>\n"
        ));
    };
    let text = |out: &mut String, x: f64, y: f64, colour: &str, anchor: &str, s: &str| {
        out.push_str(&format!(
            "<text x=\"{x:.1}\" y=\"{y:.1}\" fill=\"{colour}\" text-anchor=\"{anchor}\">{}</text>\n",
            escaped(s)
        ));
    };
    for i in 0..=VDIVS as usize {
        let at = TOP + i as f64 * div;
        let strong = if i as f64 == VDIVS / 2.0 { "#8090a8" } else { "#d4dce4" };
        line(&mut out, LEFT, at, LEFT + width, at, strong, "");
    }
    // Time divisions counted from the trigger point.
    let first = (start / tdiv).ceil() as i64;
    let last = (end / tdiv).floor() as i64;
    // Labels apart from each other, whatever the width of a division.
    let every = (100.0 / (tdiv / span * width)).ceil().max(1.0) as i64;
    for k in first..=last.max(first - 1) {
        let at = x(k as f64 * tdiv);
        line(&mut out, at, TOP, at, TOP + PLOT_HEIGHT, if k == 0 { "#8090a8" } else { "#d4dce4" }, "");
        if k % every == 0 {
            let label = if k == 0 { "0 s".into() } else { fmt_si(k as f64 * tdiv, "s") };
            text(&mut out, at, TOP + PLOT_HEIGHT + 18.0, "#505a66", "middle", &label);
        }
    }
    let title = format!(
        "OWNO Scope   {}/div   {} samples at {}   {}{}",
        fmt_knob(tdiv, "s"),
        samples,
        fmt_si(1.0 / f.dt, "S/s"),
        if f.time > 0.0 { format!("{} UTC", acquisition::clock_text(f.time)) } else { String::new() },
        if f.triggered { "" } else { "   not triggered" }
    );
    text(&mut out, LEFT, 22.0, "#202830", "start", &title);

    let mut legend = LEFT;
    let mut trace = |out: &mut String, d: &[f32], to_divs: &dyn Fn(f64) -> f64, colour: &str, name: &str| {
        // Gaps, where there is no value, split the line.
        let mut points = String::new();
        let flush = |out: &mut String, points: &mut String| {
            if !points.is_empty() {
                out.push_str(&format!(
                    "<polyline clip-path=\"url(#plot)\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.2\" \
                     stroke-linejoin=\"round\" points=\"{}\"/>\n",
                    points.trim_end()
                ));
                points.clear();
            }
        };
        for (i, &v) in d.iter().enumerate() {
            if v.is_finite() {
                // Far outside the plot is as good as just outside it.
                let divs = to_divs(v as f64).clamp(-VDIVS, VDIVS);
                points.push_str(&format!("{:.2},{:.2} ", x(f.t0 + i as f64 * f.dt), y(divs)));
            } else {
                flush(out, &mut points);
            }
        }
        flush(out, &mut points);
        text(out, legend, 46.0, colour, "start", name);
        legend += 9.0 * name.chars().count() as f64 + 30.0;
    };
    for c in 0..MAX_CHANNELS {
        let cs = view.ch[c];
        if let (true, Some(d)) = (cs.on, &f.ch[c]) {
            let name = format!("{} {}/div", view.channel_label(c), fmt_knob(cs.vdiv(), cs.unit()));
            trace(&mut out, d, &|v| v / cs.vdiv() + cs.offset_div, COLOURS[c], &name);
        }
    }
    if let Some(m) = analysis::math_trace(math, f) {
        let name = match &math {
            MathOp::Formula(formula) => format!("Math {}", formula.text()),
            _ => "Math".into(),
        };
        let name = format!("{name} {}/div", fmt_si(m.per_div, m.unit));
        trace(&mut out, &m.data, &|v| v / m.per_div, COLOURS[2], &name);
    }
    // Where each channel's zero line is, and the trigger point.
    for c in 0..MAX_CHANNELS {
        let cs = view.ch[c];
        if cs.on && f.ch[c].is_some() && cs.offset_div.abs() <= VDIVS / 2.0 {
            let at = y(cs.offset_div);
            line(&mut out, LEFT, at, LEFT + 14.0, at, COLOURS[c], " stroke-width=\"4\"");
        }
    }
    if (start..=end).contains(&0.0) {
        out.push_str(&format!("<path d=\"M {0:.1} {TOP} l -7 -12 h 14 z\" fill=\"#be5200\"/>\n", x(0.0)));
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{frame, square};

    #[test]
    fn the_whole_record_is_drawn_with_its_scales() {
        let mut s = Settings { time_per_div: 100e-6, ..Settings::default() };
        s.ch[0].name = crate::settings::Name::new("a<b");
        let f = frame(s, [Some(square(5100, 500, 0, 0.0, 3.0)), Some(vec![0.0; 5100])]);
        let drawing = svg(&f, &s, MathOp::Div(Default::default()));
        assert!(drawing.starts_with("<svg") && drawing.ends_with("</svg>\n"));
        // 5100 µs at 200 units for each 100 µs.
        assert!(drawing.contains("width=\"10238\""), "{}", &drawing[..200]);
        // Both channels, and the math trace in the pieces its gaps leave.
        let lines = drawing.matches("<polyline").count();
        assert!(lines == 2, "{lines}: a division by zero everywhere has no line");
        assert!(drawing.contains("a&lt;b") && !drawing.contains("a<b"));
        let points = drawing.split("points=\"").nth(1).unwrap().split('"').next().unwrap();
        assert_eq!(points.split(' ').count(), 5100);
        let sum = svg(&f, &s, MathOp::Add(Default::default()));
        assert_eq!(sum.matches("<polyline").count(), 3);
        // Nothing captured: still a drawing.
        assert!(svg(&frame(s, []), &s, MathOp::Off).contains("</svg>"));
    }
}

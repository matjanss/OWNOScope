//! The eye diagram window.

use super::*;
use crate::eye::{COLS, Eye, ROWS};
use crate::spectrogram::colour;

#[derive(Default)]
pub(super) struct EyeView {
    channel: usize,
    /// The bit rate is the one typed, not found in the edges.
    typed: bool,
    rate: f64,
    eye: Eye,
    seen: u64,
    made_with: Option<(analysis::Comparable, usize, Option<u64>)>,
    /// Why the newest capture added nothing.
    problem: Option<&'static str>,
    texture: Option<((u32, usize), egui::TextureHandle)>,
    /// Counts the times the picture was started again.
    started: usize,
}

#[cfg(test)]
impl EyeView {
    pub(super) fn captures(&self) -> u32 {
        self.eye.captures
    }
}

impl OscApp {
    fn collect_eye(&mut self) {
        let Some(newest) = self.frame.clone() else { return };
        let v = &mut self.eye;
        let rate = (v.typed && v.rate > 0.0).then_some(v.rate);
        let c = v.channel.min(1);
        let with = (analysis::comparable(&newest), c, rate.map(f64::to_bits));
        if v.made_with.as_ref() != Some(&with) {
            v.made_with = Some(with);
            v.restart();
        }
        let frames = new_captures(&self.shared, &newest, &mut self.eye.seen);
        let v = &mut self.eye;
        for f in frames {
            let Some((t0, d)) = f.on_screen(c) else {
                v.problem = Some("the channel is off");
                continue;
            };
            let from = rate.is_none() && v.eye.captures > 0;
            // Once found, the rate holds: a capture of few edges could take two bits
            // for one.
            let rate = if from { Some(1.0 / v.eye.unit.mean()) } else { rate };
            v.problem = v.eye.add(d, t0, f.dt, rate, analysis::min_swing(&f.settings, c)).err();
        }
    }

    pub(super) fn eye_window(&mut self, ctx: &egui::Context) {
        if !self.show_eye {
            self.eye.restart();
            self.eye.made_with = None;
            return;
        }
        self.collect_eye();
        let mut open = true;
        let pal = self.screen_pal();
        let warning = self.ui_pal().overload;
        tool_window("Eye diagram").default_pos([40.0, 60.0]).open(&mut open).default_size([520.0, 460.0]).show(
            ctx,
            |ui| {
                let v = &mut self.eye;
                ui.horizontal_wrapped(|ui| {
                    for c in 0..2 {
                        ui.selectable_value(&mut v.channel, c, self.s.settings.channel_label(c));
                    }
                    ui.separator();
                    if ui.checkbox(&mut v.typed, "Bit rate").changed() && v.typed && v.eye.captures > 0 {
                        v.rate = (1.0 / v.eye.unit.mean()).round();
                    }
                    ui.add_enabled(
                        v.typed,
                        egui::DragValue::new(&mut v.rate).speed(10.0).range(0.0..=50e6).suffix(" bit/s"),
                    );
                    if ui.button("Clear").clicked() {
                        v.restart();
                    }
                });
                if let Some(why) = v.problem {
                    ui.label(RichText::new(why).color(warning));
                }
                if v.eye.captures == 0 {
                    ui.label("Collects bits from a serial data signal. Show some tens of bits on the screen.");
                    return;
                }
                let c = v.channel.min(1);
                let unit = self.s.settings.ch[c].unit();
                let e = &v.eye;
                let or_dash = |v: Option<f64>, unit: &str| v.map_or("--".into(), |v| fmt_si(v, unit));
                egui::Grid::new("eye readings").num_columns(4).spacing([12.0, 2.0]).show(ui, |ui| {
                    let bit = e.unit.mean();
                    let items = [
                        ("Bit rate", format!("{:.1} bit/s", 1.0 / bit)),
                        ("Bits", format!("{} in {} captures", e.high.count + e.low.count, e.captures)),
                        ("Eye height", or_dash(e.height(), unit)),
                        (
                            "Eye width",
                            e.width().map_or("--".into(), |w| {
                                format!("{} ({:.0} % of a bit)", fmt_si(w, "s"), 100.0 * w / bit)
                            }),
                        ),
                        ("Jitter RMS", fmt_si(e.jitter.std(), "s")),
                        ("Jitter peak to peak", fmt_si(e.jitter.max - e.jitter.min, "s")),
                        ("Levels", format!("{} / {}", fmt_si(e.low.mean(), unit), fmt_si(e.high.mean(), unit))),
                        ("Q", e.q().map_or("--".into(), |q| format!("{q:.1}"))),
                    ];
                    for (i, (name, value)) in items.into_iter().enumerate() {
                        ui.label(RichText::new(name).weak());
                        ui.monospace(value);
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
                let key = (e.captures, v.started);
                if v.texture.as_ref().is_none_or(|t| t.0 != key) {
                    // On a logarithmic scale, so that rare traces show too.
                    let most = (e.counts.iter().copied().max().unwrap_or(1) as f32).ln_1p();
                    let rgb: Vec<u8> = (0..ROWS)
                        .rev()
                        .flat_map(|r| &e.counts[r * COLS..(r + 1) * COLS])
                        .flat_map(|&n| {
                            let level = if n == 0 { 0.0 } else { 0.25 + 0.75 * (n as f32).ln_1p() / most };
                            colour(level)
                        })
                        .collect();
                    let image = egui::ColorImage::from_rgb([COLS, ROWS], &rgb);
                    v.texture = Some((key, ui.ctx().load_texture("eye", image, egui::TextureOptions::LINEAR)));
                }
                let size = vec2(ui.available_width().max(100.0), (ui.available_height() - 20.0).max(150.0));
                let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
                let p = ui.painter_at(rect);
                if let Some((_, texture)) = &v.texture {
                    p.image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                }
                let (bottom, top) = e.range;
                let font = FontId::monospace(11.0);
                pal.overlay_box(&p, rect.left_top() + vec2(4.0, 4.0), Align2::LEFT_TOP, &fmt_si(top, unit), pal.text);
                let low = fmt_si(bottom, unit);
                pal.overlay_box(&p, rect.left_bottom() + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, &low, pal.text);
                let span = format!("two bits, {}", fmt_si(2.0 * e.unit.mean(), "s"));
                ui.label(RichText::new(span).font(font).weak());
                if let Some(at) = resp.hover_pos() {
                    let t = ((at.x - rect.left()) / rect.width()) as f64 * 2.0 - 0.5;
                    let value = top - ((at.y - rect.top()) / rect.height()) as f64 * (top - bottom);
                    resp.on_hover_text_at_pointer(format!("{t:.2} bit  {}", fmt_si(value, unit)));
                }
            },
        );
        self.show_eye = open;
    }
}

impl EyeView {
    fn restart(&mut self) {
        self.eye = Eye::default();
        self.seen = 0;
        self.problem = None;
        self.started += 1;
    }
}

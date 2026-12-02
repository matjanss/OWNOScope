//! The spectrogram window: a waterfall of the spectra of captures as they come, or of
//! the stretches of the capture on screen.

use super::controls::channel_options;
use super::tool_window::contents;
use super::views::SPANS;
use super::*;
use crate::lang::tr;
use crate::spectrogram::{self, Painted, SEGMENTS, Waterfall};

pub(super) struct Spectrogram {
    /// Of the capture on screen instead of over captures.
    within: bool,
    segment: usize,
    /// How far down from the strongest the colours reach, in dB.
    range: f64,
    waterfall: Waterfall,
    painted: Painted,
    /// How far the wheel has turned towards another span.
    wheel: f32,
    /// Newest capture taken in, and what the rows were made with.
    seen: u64,
    made_with: Option<(analysis::Comparable, usize, Window, bool, usize, u64)>,
    /// The picture, and what it was made from.
    texture: Option<((u64, u64, u64, u64), egui::TextureHandle)>,
}

impl Default for Spectrogram {
    fn default() -> Self {
        Spectrogram {
            within: false,
            segment: 512,
            range: 60.0,
            waterfall: Waterfall::default(),
            painted: Painted::default(),
            wheel: 0.0,
            seen: 0,
            made_with: None,
            texture: None,
        }
    }
}

#[cfg(test)]
impl Spectrogram {
    pub(super) fn rows(&self) -> usize {
        self.waterfall.rows.len()
    }

    pub(super) fn look_within(&mut self) {
        self.within = true;
    }
}

/// Pixels across the picture.
const WIDTH: usize = 600;

/// The row that chooses the frequencies across the picture, and the frequencies chosen
/// at its edges. `from` is moved back where the span leaves it no room.
fn frequencies(ui: &mut Ui, pal: &theme::Palette, span: &mut usize, from: &mut f64, max_hz: f64) -> (f64, f64) {
    let last = SPANS.len() - 1;
    ui_kit::field(ui, pal, "span", tr("Span"), |ui| {
        let all: [usize; SPANS.len()] = std::array::from_fn(|i| i);
        let mut chosen = (*span).min(last);
        let name = |i: &usize| fmt_si(max_hz * SPANS[*i], "Hz");
        let picked = ui_kit::pick(ui, "spectrogram span", 90.0, &mut chosen, &all, name);
        if picked.on_hover_text(tr("Or turn the wheel over the picture")).changed() {
            *span = chosen;
        }
    });
    let width = max_hz * SPANS[(*span).min(last)];
    if width < max_hz {
        ui_kit::field(ui, pal, "from", tr("Starts at"), |ui| {
            let drag = egui::DragValue::new(from)
                .speed(width / 200.0)
                .range(0.0..=max_hz - width)
                .custom_formatter(|v, _| fmt_si(v, "Hz"));
            ui_kit::value_box(ui, 80.0, drag).on_hover_text(tr("Or drag the picture sideways"));
        });
    }
    *from = from.clamp(0.0, (max_hz - width).max(0.0));
    (*from, *from + width)
}

impl OscApp {
    /// Take in what is new since the last look.
    fn collect_spectrogram(&mut self) {
        let Some(newest) = self.frame.clone() else { return };
        let c = self.s.fft_source.min(1);
        let window = self.s.fft_window;
        let (within, segment) = (self.spectrogram.within, self.spectrogram.segment);
        // Within one capture the rows are that capture's; over captures they go on.
        let which = if within { newest.seq } else { 0 };
        let with = (analysis::comparable(&newest), c, window, within, segment, which);
        let g = &mut self.spectrogram;
        if g.made_with.as_ref() != Some(&with) {
            g.made_with = Some(with);
            g.seen = 0;
            let changes = g.waterfall.changes + 1;
            g.waterfall = Waterfall { changes, ..Default::default() };
        } else if within {
            return;
        }
        if within {
            if let Some(d) = &newest.ch[c] {
                let changes = g.waterfall.changes;
                g.waterfall = spectrogram::within(d, newest.t0, newest.dt, window, segment);
                g.waterfall.changes += changes;
            }
            return;
        }
        let mut frames = self.shared.history.lock().unwrap().newer_than(g.seen);
        if g.seen == 0 || !frames.iter().any(|f| f.seq == newest.seq) {
            frames = vec![newest.clone()];
        }
        g.seen = newest.seq;
        for f in frames {
            if analysis::comparable(&f) == analysis::comparable(&newest)
                && let Some(d) = &f.ch[c]
                && let Some(s) = spectrum::spectrum(d, f.dt, window)
            {
                self.spectrogram.waterfall.push(f.time, s);
            }
        }
    }

    pub(super) fn spectrogram_window(&mut self, ctx: &egui::Context) {
        if !self.show_spectrogram {
            // Nothing is kept for a closed window.
            self.spectrogram.waterfall.clear();
            self.spectrogram.made_with = None;
            return;
        }
        self.collect_spectrogram();
        tool_window("Spectrogram").default_pos([60.0, 120.0]).default_size([660.0, 460.0]).show(
            self,
            ctx,
            |app| &mut app.show_spectrogram,
            Self::spectrogram_body,
        );
    }

    fn spectrogram_body(&mut self, ui: &mut Ui) {
        let mut save = None;
        let pal = self.screen_pal();
        let ui_pal = self.ui_pal();
        let channels = channel_options(&self.s.settings, self.ui_colours());
        contents(ui, |ui| {
            let max_hz = self.spectrogram.waterfall.rows.front().map(|r| r.spectrum.max_hz());
            let mut range = None;
            ui_kit::group(ui, ui_pal, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "channel", "", |ui| {
                        ui_kit::segmented(ui, ui_pal, &mut self.s.fft_source, &channels);
                    });
                    ui_kit::field(ui, ui_pal, "within", "", |ui| {
                        ui_kit::segmented_hints(
                            ui,
                            ui_pal,
                            &mut self.spectrogram.within,
                            &[
                                (false, RichText::new(tr("Over captures"))),
                                (true, RichText::new(tr("Within the capture"))),
                            ],
                            &[
                                tr("A row for each capture, the newest at the bottom"),
                                tr("Rows for stretches of the capture on screen, from its start to its end"),
                            ],
                        );
                    });
                    if self.spectrogram.within {
                        ui_kit::field(ui, ui_pal, "segment", "", |ui| {
                            let name = |n: &usize| format!("{n} samples");
                            let g = &mut self.spectrogram;
                            ui_kit::pick(ui, "segment", 110.0, &mut g.segment, &SEGMENTS, name)
                                .on_hover_text(tr("Longer stretches: finer frequencies, coarser times"));
                        });
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "window", tr("Window"), |ui| {
                        super::views::window_choice(ui, "spectrogram window", &mut self.s.fft_window);
                    });
                    if let Some(max_hz) = max_hz {
                        let (span, from) = (&mut self.s.spectrogram_span, &mut self.s.spectrogram_from);
                        range = Some(frequencies(ui, ui_pal, span, from, max_hz));
                    }
                    ui_kit::field(ui, ui_pal, "colours", tr("Colours over"), |ui| {
                        let drag = egui::DragValue::new(&mut self.spectrogram.range)
                            .speed(0.5)
                            .range(20.0..=100.0)
                            .suffix(" dB");
                        ui_kit::value_box(ui, 64.0, drag);
                    });
                });
                ui.horizontal(|ui| {
                    if !self.spectrogram.within && ui.button(tr("Clear")).clicked() {
                        self.spectrogram.waterfall.clear();
                    }
                    if ui.button(tr("Save values…")).clicked() {
                        save = Some(spectrogram::to_csv(&self.spectrogram.waterfall));
                    }
                });
            });
            let g = &mut self.spectrogram;
            let (Some(max_hz), Some((from, until))) = (max_hz, range) else {
                ui.label(tr("No signal for the spectrum."));
                return;
            };
            if g.waterfall.rows.is_empty() {
                return;
            }
            let top = g.waterfall.rows.iter().map(|r| r.peak).fold(f32::MIN, f32::max) as f64;
            // In steps, so that the colours do not flicker from capture to capture.
            let top = (top / 5.0).ceil() * 5.0;
            let rows = g.waterfall.rows.len();
            let key = (g.waterfall.changes, from.to_bits(), until.to_bits(), (top - g.range).to_bits() ^ top.to_bits());
            if g.texture.as_ref().is_none_or(|t| t.0 != key) {
                let levels = g.painted.picture(&g.waterfall, from, until, WIDTH, top, g.range);
                let colours: [[u8; 3]; 256] = std::array::from_fn(|i| spectrogram::colour(i as f32 / 255.0));
                let rgb: Vec<u8> = levels.iter().flat_map(|&v| colours[v as usize]).collect();
                let image = egui::ColorImage::from_rgb([WIDTH, rows], &rgb);
                let options = egui::TextureOptions::NEAREST;
                g.texture = Some((key, ui.ctx().load_texture("spectrogram", image, options)));
            }
            let size = vec2(ui.available_width().max(100.0), (ui.available_height() - 20.0).max(100.0));
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            // Dragged sideways, and narrower or wider with the wheel, about the pointer.
            if resp.dragged() {
                let moved = (resp.drag_delta().x / rect.width()) as f64 * (until - from);
                self.s.spectrogram_from = (from - moved).clamp(0.0, (max_hz - (until - from)).max(0.0));
            }
            if let Some(p) = resp.hover_pos() {
                g.wheel += ui.input(|i| i.smooth_scroll_delta().y);
                if g.wheel.abs() > 40.0 {
                    let now = self.s.spectrogram_span;
                    let next = if g.wheel > 0.0 { (now + 1).min(SPANS.len() - 1) } else { now.saturating_sub(1) };
                    let part = ((p.x - rect.left()) / rect.width()) as f64;
                    let at = from + part * (until - from);
                    self.s.spectrogram_span = next;
                    self.s.spectrogram_from = (at - part * max_hz * SPANS[next]).max(0.0);
                    g.wheel = 0.0;
                }
            }
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 0.0, pal.background);
            // Over captures the picture fills from the top until there are enough rows.
            let filled = if g.within { 1.0 } else { (rows as f32 / 100.0).min(1.0) };
            let shown = Rect::from_min_size(rect.min, vec2(rect.width(), rect.height() * filled));
            if let Some((_, texture)) = &g.texture {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                p.image(texture.id(), shown, uv, Color32::WHITE);
            }
            let newest = g.waterfall.rows.back().map_or(0.0, |r| r.time);
            let when = |time: f64| match g.within {
                true => fmt_si(time, "s"),
                false => format!("{:.1} s before the newest", newest - time),
            };
            let (first, last) = (g.waterfall.rows[0].time, newest);
            let font = FontId::monospace(11.0);
            let label = |at: Pos2, align: Align2, text: String| pal.overlay_box(&p, at, align, &text, pal.text);
            label(rect.left_top() + vec2(4.0, 4.0), Align2::LEFT_TOP, when(first));
            label(shown.left_bottom() + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, when(last));
            let (under, _) = ui.allocate_exact_size(vec2(rect.width(), 14.0), Sense::hover());
            let colour = ui.visuals().text_color();
            for (x, align, hz) in [
                (under.left(), Align2::LEFT_TOP, from),
                (under.center().x, Align2::CENTER_TOP, (from + until) / 2.0),
                (under.right(), Align2::RIGHT_TOP, until),
            ] {
                ui.painter().text(pos2(x, under.top()), align, fmt_si(hz, "Hz"), font.clone(), colour);
            }
            if let Some(at) = resp.hover_pos().filter(|p| shown.contains(*p)) {
                let hz = from + ((at.x - rect.left()) / rect.width()) as f64 * (until - from);
                let row = (((at.y - shown.top()) / shown.height()) * rows as f32) as usize;
                if let Some(r) = g.waterfall.rows.get(row.min(rows - 1)) {
                    let unit = self.s.settings.ch[self.s.fft_source.min(1)].unit();
                    let (offset, name) = self.s.fft_db_unit.scale(unit);
                    let level = r.spectrum.level_at(hz) as f64 + offset;
                    resp.on_hover_text_at_pointer(format!("{}  {level:.1} {name}\n{}", fmt_si(hz, "Hz"), when(r.time)));
                }
            }
        });
        if let Some(text) = save {
            self.save_text(text, "spectrogram.csv");
        }
    }
}

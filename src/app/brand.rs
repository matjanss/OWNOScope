//! The program's icon and the wordmark in the toolbar, both made from the pictures in
//! `assets/images`.

use std::sync::{Arc, OnceLock};

use egui::{Color32, ColorImage, IconData, Rect, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2};
use image::imageops::{self, FilterType};

const ICON: &[u8] = include_bytes!("../../assets/images/logo-icon-512.png");
const WORDMARK: &[u8] = include_bytes!("../../assets/images/logo-wordmark.png");

/// The part of the wordmark picture that holds the name: left, top, width, height.
const NAME: [u32; 4] = [556, 183, 1068, 156];
/// Where "OWNO" ends and "Scope" begins, from the left of that part.
const SPLIT: u32 = 552;
/// The picture's colours: its background, "OWNO" and "Scope". Green tells the letters
/// from the background best, in both.
const BACKGROUND: u8 = 13;
const GREEN: Color32 = Color32::from_rgb(156, 255, 87);
const WHITE: Color32 = Color32::from_rgb(242, 244, 247);
/// "OWNO" where the picture's green would be too pale to read.
const DARK_GREEN: Color32 = Color32::from_rgb(46, 125, 20);
/// Height of the name in the toolbar, in points, and of the row it stands in.
const HEIGHT: f32 = 18.0;
const ROW: f32 = 26.0;
/// Where the middle of the capitals lies, from the top of the name: the "p" reaches
/// further down.
const MIDDLE: f32 = 62.0 / 156.0;

/// The icon of the program's windows.
pub fn icon() -> Arc<IconData> {
    static MADE: OnceLock<Arc<IconData>> = OnceLock::new();
    MADE.get_or_init(|| {
        let full = image::load_from_memory(ICON).expect("the icon is a PNG").to_rgba8();
        let small = imageops::resize(&full, 256, 256, FilterType::Lanczos3);
        Arc::new(IconData { width: 256, height: 256, rgba: small.into_raw() })
    })
    .clone()
}

/// The name `height` pixels high on a clear background, each half in its colour.
fn wordmark_image(height: u32, owno: Color32, scope: Color32) -> ColorImage {
    let full = image::load_from_memory(WORDMARK).expect("the wordmark is a PNG").to_rgb8();
    let [x, y, w, h] = NAME;
    let name = imageops::crop_imm(&full, x, y, w, h).to_image();
    let width = (height * w + h / 2) / h;
    let small = imageops::resize(&name, width, height, FilterType::Lanczos3);
    let split = SPLIT * width / w;
    let mut out = ColorImage::filled([width as usize, height as usize], Color32::TRANSPARENT);
    for (i, (px, pixel)) in small.enumerate_pixels().map(|(px, _, p)| (px, p)).enumerate() {
        let (was, is) = if px < split { (GREEN, owno) } else { (WHITE, scope) };
        // How much of the letter, rather than the background, this pixel shows.
        let part = pixel[1].saturating_sub(BACKGROUND) as f32 / (was.g() - BACKGROUND) as f32;
        let alpha = (part.min(1.0) * 255.0).round() as u8;
        out.pixels[i] = Color32::from_rgba_unmultiplied(is.r(), is.g(), is.b(), alpha);
    }
    out
}

/// The wordmark as last made, for one size and appearance.
#[derive(Default)]
pub(super) struct Wordmark(Option<((u32, bool, Color32), TextureHandle)>);

impl Wordmark {
    pub(super) fn show(&mut self, ui: &mut Ui) {
        let pixels = ui.ctx().pixels_per_point();
        let height = (HEIGHT * pixels).round().max(1.0) as u32;
        let dark = ui.visuals().dark_mode;
        let text = ui.visuals().strong_text_color();
        let key = (height, dark, text);
        if self.0.as_ref().is_none_or(|m| m.0 != key) {
            let image = match dark {
                true => wordmark_image(height, GREEN, WHITE),
                false => wordmark_image(height, DARK_GREEN, text),
            };
            self.0 = Some((key, ui.ctx().load_texture("wordmark", image, TextureOptions::LINEAR)));
        }
        if let Some((_, texture)) = &self.0 {
            let [w, h] = texture.size();
            // A pixel of the picture for a pixel of the screen.
            let size = vec2(w as f32, h as f32) / pixels;
            // As high as the buttons beside it, with the capitals in the middle.
            let (row, _) = ui.allocate_exact_size(vec2(size.x, ROW), Sense::hover());
            let top = ((row.center().y - MIDDLE * size.y) * pixels).round() / pixels;
            let at = Rect::from_min_size(pos2(row.left(), top), size);
            egui::Image::new((texture.id(), size)).alt_text("OWNO Scope").paint_at(ui, at);
        }
    }
}

/// The round-cornered logo mark, drawn square at the size asked for.
#[derive(Default)]
pub(super) struct Mark(Option<(u32, TextureHandle)>);

impl Mark {
    pub(super) fn show(&mut self, ui: &mut Ui, size: f32) {
        let pixels = ui.ctx().pixels_per_point();
        let side = (size * pixels).round().max(1.0) as u32;
        if self.0.as_ref().is_none_or(|m| m.0 != side) {
            let full = image::load_from_memory(ICON).expect("the icon is a PNG").to_rgba8();
            let small = imageops::resize(&full, side, side, FilterType::Lanczos3);
            let image = ColorImage::from_rgba_unmultiplied([side as usize; 2], small.as_raw());
            self.0 = Some((side, ui.ctx().load_texture("mark", image, TextureOptions::LINEAR)));
        }
        if let Some((_, texture)) = &self.0 {
            ui.add(egui::Image::new((texture.id(), vec2(size, size))).alt_text("OWNO Scope"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wordmark_is_cut_out_of_its_background() {
        let image = wordmark_image(36, GREEN, Color32::BLACK);
        assert_eq!(image.size, [246, 36]);
        let split = (SPLIT * 246 / NAME[2]) as usize;
        let solid = |left: bool| {
            image
                .pixels
                .iter()
                .enumerate()
                .filter(|(i, p)| (i % 246 < split) == left && p.a() == 255)
                .map(|(_, p)| *p)
                .collect::<Vec<_>>()
        };
        let (owno, scope) = (solid(true), solid(false));
        assert!(owno.len() > 300 && owno.iter().all(|&p| p == GREEN), "{}", owno.len());
        assert!(scope.len() > 300 && scope.iter().all(|&p| p == Color32::BLACK), "{}", scope.len());
        // Clear around the letters.
        assert_eq!(image.pixels[0], Color32::TRANSPARENT);
        assert!(image.pixels.iter().filter(|p| p.a() == 0).count() > 4000);
    }

    #[test]
    fn the_icon_has_clear_corners() {
        let icon = icon();
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert!(icon.rgba[3] == 0 && icon.rgba[(128 * 256 + 20) * 4 + 3] == 255);
    }
}

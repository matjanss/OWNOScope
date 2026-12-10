//! Icons from the Phosphor font (MIT, `assets/fonts/Phosphor.ttf`): one character each,
//! drawn by the font registered as a fallback of the proportional family.
pub const CAMERA: &str = "\u{e10e}";
pub const DOWNLOAD: &str = "\u{e20c}";
pub const SLIDERS: &str = "\u{e434}";
pub const SPARKLE: &str = "\u{e6a2}";
pub const PLAY: &str = "\u{e3d0}";
pub const STOP: &str = "\u{e46c}";
pub const LIGHTNING: &str = "\u{e2de}";
pub const FOLDER_OPEN: &str = "\u{e256}";
pub const QUESTION: &str = "\u{e3e8}";
pub const BARS: &str = "\u{e150}";
pub const GRID: &str = "\u{e296}";
pub const INFINITY: &str = "\u{e634}";
pub const ZOOM: &str = "\u{e310}";
pub const TREND: &str = "\u{e156}";
pub const MAGNIFYING_GLASS: &str = "\u{e30c}";
pub const CHART_LINE: &str = "\u{e154}";
pub const CARET_DOWN: &str = "\u{e136}";
pub const CARET_LEFT: &str = "\u{e138}";
pub const CARET_UP: &str = "\u{e13c}";
pub const CARET_RIGHT: &str = "\u{e13a}";
pub const PLUS: &str = "\u{e3d4}";
pub const MINUS: &str = "\u{e32a}";
pub const EYE: &str = "\u{e220}";
pub const PULSE: &str = "\u{e000}";
pub const WAVE_SQUARE: &str = "\u{ea9e}";
pub const FILE_TEXT: &str = "\u{e23a}";
pub const TIMER: &str = "\u{e492}";
pub const CLOCK: &str = "\u{e19a}";
pub const FILM_STRIP: &str = "\u{e792}";
pub const TABLE: &str = "\u{e476}";
pub const LINE_SEGMENTS: &str = "\u{e6d4}";
pub const BATTERY: &str = "\u{e0ba}";
pub const FUNCTION: &str = "\u{ebe4}";
pub const BINARY: &str = "\u{ee60}";
pub const CLOSE: &str = "\u{e4f6}";
pub const PUSH_PIN: &str = "\u{e3e2}";
pub const GEAR: &str = "\u{e270}";
pub const PLUG: &str = "\u{e946}";
pub const LIST_CHECKS: &str = "\u{eadc}";
pub const CROSSHAIR: &str = "\u{e1d6}";
pub const SCROLL: &str = "\u{eb7a}";
pub const LIST_MAGNIFYING_GLASS: &str = "\u{ebe0}";
pub const SIDEBAR: &str = "\u{ec24}";
pub const DOTS_VERTICAL: &str = "\u{eae2}";
pub const CURSOR: &str = "\u{e1dc}";
pub const IMAGES: &str = "\u{e836}";
pub const FILE_ARROW_UP: &str = "\u{e61e}";
pub const ARROW_COUNTER_CLOCKWISE: &str = "\u{e038}";
pub const LAYOUT: &str = "\u{e6d6}";
pub const FILE_CSV: &str = "\u{eb1c}";
pub const EXPORT: &str = "\u{eaf0}";
pub const FILE_HTML: &str = "\u{eb38}";
pub const PRINTER: &str = "\u{e3dc}";
pub const IMAGE: &str = "\u{e2ca}";
pub const FILE_SVG: &str = "\u{ed08}";
pub const FLOPPY: &str = "\u{e248}";
pub const FLOPPY_BACK: &str = "\u{eaf4}";
pub const CLOCK_BACK: &str = "\u{e1a0}";
pub const STETHOSCOPE: &str = "\u{e7ea}";
pub const RULER: &str = "\u{e6b8}";
pub const BOOK: &str = "\u{e0e6}";
pub const KEYBOARD: &str = "\u{e2d8}";
pub const TERMINAL: &str = "\u{eae8}";
pub const INFO: &str = "\u{e2ce}";
pub const SKIP_FORWARD: &str = "\u{e5a6}";

/// The family that holds only the icons: Inter has pictures of its own on some of the
/// same private-use characters, so the icons are drawn in a family of their own.
pub fn family() -> egui::FontFamily {
    egui::FontFamily::Name("icons".into())
}

/// An icon as text of the icon family.
pub fn text(icon: &str, size: f32) -> egui::RichText {
    egui::RichText::new(icon).family(family()).size(size)
}

/// An icon, a gap and a word, in one line of text.
pub fn with_label(icon: &str, label: &str, size: f32, colour: egui::Color32) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    job.append(
        icon,
        0.0,
        TextFormat { font_id: egui::FontId::new(size + 1.0, family()), color: colour, ..Default::default() },
    );
    job.append(
        label,
        7.0,
        TextFormat { font_id: egui::FontId::proportional(size), color: colour, ..Default::default() },
    );
    job
}

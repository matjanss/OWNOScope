//! Temporary, for the split of `OscApp`: what every window draws, as text.
use super::*;
use egui::{Shape, epaint::ClippedShape};
use std::fmt::Write;

fn walk(s: &Shape, out: &mut String) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
        Shape::Noop => {}
        Shape::Text(t) => {
            let _ = writeln!(out, "T {:.0},{:.0} {:?}", t.pos.x, t.pos.y, t.galley.text());
        }
        other => {
            let r = other.visual_bounding_rect();
            let kind = match other {
                Shape::Rect(_) => "R",
                Shape::Circle(_) => "C",
                Shape::LineSegment { .. } => "L",
                Shape::Path(_) => "P",
                Shape::Mesh(_) => "M",
                _ => "O",
            };
            let _ = writeln!(out, "{kind} {:.0},{:.0} {:.0}x{:.0}", r.min.x, r.min.y, r.width(), r.height());
        }
    }
}

#[test]
#[ignore]
fn dump_the_windows() {
    let dir = PathBuf::from(std::env::var("DUMP_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let fixture = PathBuf::from(std::env::var("DUMP_CAPTURE").unwrap());
    let size = [2200.0, 1800.0];
    let run = |name: &str, setup: &dyn Fn(&mut OscApp)| {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        if !fixture.exists() {
            let started = Instant::now();
            while app.frame.is_none() {
                assert!(started.elapsed().as_secs() < 20);
                let mut o = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                o.textures_delta.clear();
            }
            std::fs::write(&fixture, export::to_csv(app.frame.as_ref().unwrap(), app.st())).unwrap();
        }
        app.open_file(&fixture);
        setup(&mut app);
        let mut shapes: Vec<ClippedShape> = Vec::new();
        for i in 0..40 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                time: Some(i as f64 * 0.1),
                ..Default::default()
            };
            let mut o = ctx.run_ui(input, |ui| app.draw(ui));
            o.textures_delta.clear();
            shapes = o.shapes;
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut out = String::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        app.close();
        std::fs::write(dir.join(name), out).unwrap();
    };
    for view in [
        "trend",
        "components",
        "decoded",
        "log",
        "search",
        "softtrig",
        "logger",
        "declog",
        "charge",
        "count",
        "mask",
        "bode",
        "hunt",
        "probe",
        "eye",
        "jitter",
        "breakdown",
        "power",
        "spectrogram",
        "counter",
        "identify",
    ] {
        run(view, &|app| {
            app.s.fft = matches!(view, "components" | "spectrogram");
            app.s.decode_on = view == "decoded";
            app.open_views(view);
        });
    }
    run("keys", &|app| app.show_keys = true);
    run("calibration", &|app| app.open_calibration());
    for (i, section) in theme::Section::ALL.into_iter().enumerate() {
        run(&format!("settings{i}"), &|app| {
            app.show_settings = true;
            app.prefs_section = section;
        });
    }
    for (i, which) in corner::Corner::ALL.into_iter().enumerate() {
        run(&format!("corner{i}"), &|app| {
            app.s.fft = true;
            app.s.zoom = true;
            match which {
                corner::Corner::Math => app.show_math = true,
                corner::Corner::Decode => app.show_decode = true,
                which => app.open_popup = Some(which),
            }
        });
    }
}

use super::*;
use crate::settings::{Acquire, Filter};
use crate::stimulus::{Shape, Signal};

/// Draw the window without a display until captures have been processed.
fn draw(setup: Saved, size: [f32; 2]) -> OscApp {
    let ctx = egui::Context::default();
    let mut setup = setup;
    setup.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, setup, None);
    let started = Instant::now();
    let mut passes = 0;
    while passes < 30 || app.past.history.len() < 3 {
        assert!(started.elapsed().as_secs() < 20, "no captures arrived");
        let screen = Rect::from_min_size(Pos2::ZERO, size.into());
        // Keep the pointer over the middle of the screen for the hover readouts.
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(pos2(size[0] * 0.35, size[1] * 0.6))],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.draw(ui));
        assert!(!output.shapes.is_empty());
        // There is no renderer to hand the font texture to.
        output.textures_delta.clear();
        passes += 1;
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.close();
    app
}

/// Frames of an app on the demo signal; `each` may change it before every frame.
fn run_frames(app: &mut OscApp, ctx: &egui::Context, size: [f32; 2], frames: usize) -> std::time::Duration {
    let started = Instant::now();
    for _ in 0..frames {
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| app.draw(ui));
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    started.elapsed()
}

#[test]
fn every_popup_and_preference_section_draws_in_every_look() {
    use theme::{Accent, Density, Section};
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    run_frames(&mut app, &ctx, [1360.0, 820.0], 5);
    for (accent, density, scale) in [
        (Accent::Lime, Density::Comfortable, 0),
        (Accent::Blue, Density::Compact, 80),
        (Accent::Mono, Density::Comfortable, 150),
    ] {
        (app.s.accent, app.s.density, app.s.ui_scale) = (accent, density, scale);
        app.open.settings = true;
        for size in [[1360.0, 820.0], [1366.0, 768.0], [900.0, 560.0]] {
            for open in [false, true] {
                (app.open.math, app.open.decode) = (open, open);
                for section in Section::ALL {
                    app.prefs.section = section;
                    run_frames(&mut app, &ctx, size, 2);
                }
            }
            app.prefs.search = "colour".into();
            run_frames(&mut app, &ctx, size, 2);
            app.prefs.search = "no such thing".into();
            run_frames(&mut app, &ctx, size, 2);
            app.prefs.search.clear();
        }
    }
    assert_eq!(ctx.zoom_factor(), 1.5);
    app.close();
}

/// `cargo test --release frame_time -- --ignored --nocapture`
#[test]
#[ignore]
fn frame_time_of_the_window() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    run_frames(&mut app, &ctx, [1360.0, 820.0], 30);
    let n = 200;
    let total = run_frames(&mut app, &ctx, [1360.0, 820.0], n);
    // Each frame also sleeps 2 ms.
    let per = total.as_secs_f64() * 1000.0 / n as f64 - 2.0;
    println!("{per:.2} ms per frame");
    app.close();
}

#[test]
fn the_calibration_window_draws_in_every_state() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.open_calibration();
    for state in [
        CalState::Idle,
        CalState::Running(0.4),
        CalState::Gain(1, 3.3),
        CalState::Done("done".into()),
        CalState::Failed("a signal".into()),
    ] {
        app.core().send(Command::Calibrate(state));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();
    }
    // Without a scope a request is turned down.
    app.core().send(Command::Calibrate(CalState::Start));
    let started = Instant::now();
    while !matches!(app.core().calibration(), CalState::Failed(_)) {
        assert!(started.elapsed().as_secs() < 5, "no answer to the request");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.close();
}

#[test]
fn the_symbols_used_in_the_window_can_be_drawn() {
    let ctx = egui::Context::default();
    install_font(&ctx);
    let mut output = ctx.run_ui(Default::default(), |_| {});
    output.textures_delta.clear();
    ctx.fonts_mut(|f| {
        let definitions = f.definitions();
        assert_eq!(definitions.families[&egui::FontFamily::Proportional][0], "Inter-Medium");
        for font in [FontId::proportional(13.0), FontId::monospace(13.0)] {
            let missing: String = "ΩµσΔ→←↑↓↗↘×÷−±≥≤≈·…—–°²■▶◀●".chars().filter(|&c| !f.has_glyph(&font, c)).collect();
            assert!(missing.is_empty(), "missing in {:?}: {missing}", font.family);
        }
    });
}

#[test]
fn the_window_draws_and_measures_with_its_parts_hidden() {
    let parts = layout::Parts { measurements: false, pointer: false, strip: false, inspector: false, rail: false };
    let app = draw(Saved { parts, ..Default::default() }, [900.0, 560.0]);
    assert!((app.analysis.meas[0].unwrap().freq.unwrap() - 1000.0).abs() < 5.0);
}

#[test]
fn roll_mode_with_captures_only_offers_to_keep_its_trace() {
    let mut s = Saved { scrollback: false, ..Default::default() };
    s.settings.time_per_div = 500e-3;
    let ctx = egui::Context::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let started = Instant::now();
    while !app.frame.as_ref().is_some_and(|f| f.rolling) {
        assert!(started.elapsed().as_secs() < 20, "no moving trace");
        run_frames(&mut app, &ctx, [1360.0, 820.0], 1);
    }
    assert!(app.roll_not_kept());
    assert!(app.core().timeline().read().is_empty());
    app.set_keeping(timeline_bar::Keep::Everything);
    assert!(!app.roll_not_kept());
    let started = Instant::now();
    while app.core().timeline().read().is_empty() {
        assert!(started.elapsed().as_secs() < 20, "the trace is not kept");
        run_frames(&mut app, &ctx, [1360.0, 820.0], 1);
    }
    app.close();
}

#[test]
fn the_wheel_over_the_screen_changes_time_and_trigger_position_and_moves_the_view() {
    let parts = layout::Parts { measurements: false, pointer: false, strip: false, inspector: false, rail: false };
    let mut app = draw(Saved { parts, ..Default::default() }, [1360.0, 820.0]);
    app.s.settings.running = false;
    let ctx = egui::Context::default();
    let wheel = |app: &mut OscApp, y: f32, modifiers: egui::Modifiers, notches: f32| {
        let at = pos2(680.0, y);
        let turn = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, notches),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers,
        };
        for events in [vec![egui::Event::PointerMoved(at)], vec![turn], vec![]] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
        }
    };
    let before = app.s.settings;
    wheel(&mut app, 400.0, egui::Modifiers::NONE, 1.0);
    assert_eq!(app.s.settings.timebase() + 1, before.timebase());
    // Half a notch at a time, as a touchpad gives them.
    wheel(&mut app, 400.0, egui::Modifiers::NONE, -0.5);
    wheel(&mut app, 400.0, egui::Modifiers::NONE, -0.5);
    assert_eq!(app.s.settings.timebase(), before.timebase());
    // The demo's record reaches beyond the screen: Shift moves the view along it, a
    // division a notch, and leaves the volts.
    wheel(&mut app, 400.0, egui::Modifiers::SHIFT, -1.0);
    assert!((app.panned() - before.tdiv()).abs() < 1e-9, "{}", app.panned());
    wheel(&mut app, 400.0, egui::Modifiers::SHIFT, 1.0);
    assert!(app.panned().abs() < 1e-9);
    assert_eq!((app.s.settings.range(0), app.s.settings.range(1)), (before.range(0), before.range(1)));
    wheel(&mut app, 400.0, egui::Modifiers::COMMAND, 2.0);
    assert!((app.s.settings.hpos - before.hpos - 0.04).abs() < 1e-9, "{}", app.s.settings.hpos);
    assert_eq!(app.s.settings.timebase(), before.timebase());
    app.close();
}

#[test]
fn the_standard_window_draws_and_measures() {
    for size in [[1360.0, 820.0], [900.0, 560.0]] {
        let app = draw(Saved::default(), size);
        assert!((app.analysis.meas[0].unwrap().freq.unwrap() - 1000.0).abs() < 5.0);
        assert!(app.stats.n > 0);
    }
}

#[test]
fn every_view_and_panel_draws() {
    let mut s = Saved {
        zoom: true,
        fft: true,
        statistics: true,
        persist: Persist::Recent,
        metrics: Metric::ALL.to_vec(),
        math: MathOp::Div(Default::default()),
        cursor_mode: CursorMode::Time,
        ..Saved::default()
    };
    s.decode_on = true;
    s.raster = true;
    // 2 ms/div shows enough of the demo square wave to decode it as serial data.
    s.settings.time_per_div = 2e-3;
    s.settings.average = 4;
    s.settings.acquire = Acquire::HighRes;
    s.settings.ch[1].low_pass = 10e3;
    for size in [[1360.0, 820.0], [900.0, 560.0]] {
        let app = draw(s.clone(), size);
        assert!(!app.decoded_uart()[0].1.as_ref().unwrap().characters.is_empty());
    }
    // Voltage cursors on the math trace, and with the math trace switched off.
    for math in [MathOp::Mul(Default::default()), MathOp::Off] {
        let s = Saved { math, cursor_mode: CursorMode::Volts, cursor_ch: MATH_CURSOR, statistics: true, ..s.clone() };
        let app = draw(s, [1360.0, 820.0]);
        assert_eq!(app.analysis.math.is_some(), math != MathOp::Off);
        assert_eq!(app.math_stats[Metric::Vpp as usize].n > 0, math != MathOp::Off);
        assert_eq!(app.cursor_channel(), if math == MathOp::Off { 0 } else { MATH_CURSOR });
    }
    // Decoding with a threshold set by hand, and without the logic trace.
    for logic_trace in [true, false] {
        let mut s = Saved { logic_trace, ..s.clone() };
        s.logic[0] = Threshold { manual: true, level: 1.6, hysteresis: 0.6 };
        let app = draw(s, [1360.0, 820.0]);
        assert_eq!(app.logic(0).unwrap().level, 1.6);
        assert!(!app.decoded_uart()[0].1.as_ref().unwrap().characters.is_empty());
    }
    // Both channels at once, in a small window and with one of them off.
    let mut both = Saved { uart: UartSettings { channel: Wires::Both, ..s.uart }, ..s.clone() };
    for size in [[1360.0, 820.0], [900.0, 560.0]] {
        let app = draw(both.clone(), size);
        let decoded = app.decoded_uart();
        assert_eq!(decoded.iter().map(|d| d.0).collect::<Vec<_>>(), [0, 1]);
        assert!(decoded.iter().all(|d| !d.1.as_ref().unwrap().characters.is_empty()));
    }
    both.settings.ch[0].on = false;
    let mut app = draw(both, [1360.0, 820.0]);
    assert!(app.decoded_uart()[0].1.is_err() && app.decoded_uart()[1].1.is_ok());
    // The list of results, next to the reason CH1 gives nothing.
    app.open.decoded = true;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    }
    app.close();
    let xy = Saved { xy: true, persist: Persist::Infinite, cursor_mode: CursorMode::Volts, ..Saved::default() };
    draw(xy, [1360.0, 820.0]);
}

#[test]
fn the_bode_plot_collects_and_draws_in_every_mode() {
    use bode_window::Source;
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    // Several periods of the demo's 1 kHz on screen.
    s.settings.time_per_div = 1e-3;
    let mut app = OscApp::build(&ctx, s, None);
    app.open.bode = true;
    for source in [Source::Captures, Source::Manual, Source::Sweep] {
        app.s.bode.source = source;
        let started = Instant::now();
        loop {
            for size in [[1360.0, 820.0], [900.0, 560.0]] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
            }
            let enough = match source {
                Source::Captures => app.bode.transfer.count >= 3,
                Source::Manual => !app.bode.by_hand.is_empty(),
                Source::Sweep => true,
            };
            if enough {
                break;
            }
            assert!(started.elapsed().as_secs() < 20, "{source:?}: no points");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    // CH2 follows CH1 through a delay: the odd harmonics of the square wave.
    app.s.bode.source = Source::Captures;
    assert!(app.bode_points().len() > 3);
    // The controls of every generator, with a second level.
    app.s.bode.source = Source::Sweep;
    for kind in crate::stimulus::Kind::ALL {
        (app.s.generator.source, app.s.bode.sine) = (kind, true);
        app.follow_generator();
        app.s.bode.bands = vec![crate::stimulus::Band { from: 10e3, level: 1.0 }];
        app.s.bode.sanitize();
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    }
    app.s.generator.source = Default::default();
    // A sweep without a generator ends by itself and puts the settings back.
    let before = *app.st();
    app.s.bode.source = Source::Sweep;
    app.s.generator.port = "/nonexistent/port".into();
    app.start_sweep(&ctx);
    assert!(app.bode.running.is_some() && *app.st() != before);
    let started = Instant::now();
    while app.bode.running.is_some() {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        assert!(started.elapsed().as_secs() < 10, "the sweep did not give up");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.bode.note.contains("could not open"), "{}", app.bode.note);
    assert_eq!(*app.st(), before);
    app.close();
}

#[test]
fn the_spectrum_draws_in_other_db_units() {
    for (fft_db_unit, fft_ref) in [(spectrum::DbUnit::Dbm, Some(20.0)), (spectrum::DbUnit::Dbu, None)] {
        let s = Saved { fft: true, fft_db_unit, fft_ref, fft_marker: Some(1000.0), ..Saved::default() };
        let mut app = draw(s, [1360.0, 820.0]);
        app.open.components = true;
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
    }
}

#[test]
fn a_formula_draws_and_is_measured() {
    for text in ["ch1 xor ch2", "int(ch1 - mean(ch1))", "ch1 +"] {
        let formula = Formula::new(text);
        let s = Saved {
            math: MathOp::Formula(formula),
            formula,
            statistics: true,
            cursor_mode: CursorMode::Volts,
            cursor_ch: MATH_CURSOR,
            ..Saved::default()
        };
        let app = draw(s, [900.0, 560.0]);
        assert_eq!(app.analysis.math.is_some(), text != "ch1 +", "{text}");
    }
}

#[test]
fn the_report_holds_settings_readings_and_mask_counts() {
    let s = Saved { statistics: true, math: MathOp::Sub(Default::default()), ..Saved::default() };
    let app = draw(s, [1360.0, 820.0]);
    {
        // Counts as a test would leave them.
        let mut mask = app.core().mask().locked();
        (mask.passed, mask.failed) = (99, 1);
    }
    let r = app.report();
    let headings: Vec<&str> = r.sections.iter().map(|s| s.heading.as_str()).collect();
    assert_eq!(headings, ["Channels", "Settings", "Readings", "Delay", "Mask test"]);
    let page = crate::report::html(&r, None);
    for part in ["demo signal", "<td>Math</td>", "1.000 kHz", "<td>FAIL</td>", "1 (1.00 %)"] {
        assert!(page.contains(part), "{part}\n{page}");
    }
}

#[test]
fn the_probe_helper_judges_the_demo_square_wave() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.settings.time_per_div = 500e-6;
    let mut app = OscApp::build(&ctx, s, None);
    app.open.probe = true;
    for (channel, kind) in [(0, ProbeKind::One), (1, ProbeKind::One), (0, ProbeKind::Several)] {
        app.probe_help.channel = channel;
        app.probe_help.kind = kind;
        let started = Instant::now();
        let mut passes = 0;
        while passes < 20 || app.frame.is_none() {
            assert!(started.elapsed().as_secs() < 20);
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            passes += 1;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    app.close();
}

#[test]
fn the_probe_helper_guides_through_several_screws() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.settings.running = false;
    let mut app = OscApp::build(&ctx, s, None);
    app.s.settings.running = false;
    let settings = Settings { time_per_div: 500e-6, hpos: 0.0, ..*app.st() };
    app.s.settings = settings;
    // A 1 kHz square, 0.1 us apart, with a peak after each edge.
    let wave: Vec<f32> = (0..30000)
        .map(|i| {
            let t = (i + 300) % 10000;
            let level = if t < 5000 { 1.0 } else { 0.0 };
            level + if t % 5000 < 300 { 0.2 * (-((t % 5000) as f32) / 100.0).exp() } else { 0.0 }
        })
        .collect();
    let mut frame = crate::testutil::frame(settings, [Some(wave), None]);
    frame.dt = 1e-7;
    app.show_capture(export::Capture { frame, view: settings }, std::path::Path::new("probe.csv"));
    app.open.probe = true;
    app.probe_help.channel = 0;
    app.probe_help.kind = ProbeKind::Several;
    // A scope of 100 MS/s offers the first screw only; one of 1 GS/s all three.
    for (rate, steps) in [(1e8, 1), (1e9, 3)] {
        app.probe_help.rate = Some(rate);
        assert_eq!(app.probe_steps(), steps);
    }
    for step in 0..3 {
        app.probe_help.step = step;
        app.probe_help.seen = None;
        for _ in 0..3 {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
        let help = &app.probe_help;
        match step {
            // The flat top and the knee are judged; samples 0.1 us apart show nothing of the third.
            0 | 1 => assert!(help.coaches[step].now.is_some() && help.problem.is_none(), "{step}"),
            _ => assert!(help.problem.is_some(), "{step}"),
        }
    }
    app.close();
}

#[test]
fn clocked_buses_decode_and_draw_in_the_window() {
    let ctx = egui::Context::default();
    let mut s = Saved { decode_on: true, protocol: Protocol::I2c, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    s.settings.running = false;
    let mut app = OscApp::build(&ctx, s, None);
    app.s.settings.running = false;
    // One transfer on a 1 µs grid, starting at the trigger point.
    let mut bus = crate::decode::i2c::testing::Bus::new();
    bus.start().byte(0xA0, true).byte(0x5A, false).stop();
    let volts = |l: &[bool]| l.iter().map(|&h| if h { 3.3f32 } else { 0.0 }).collect::<Vec<f32>>();
    let settings = Settings { time_per_div: 50e-6, hpos: 0.0, ..*app.st() };
    app.s.settings = settings;
    let frame = crate::testutil::frame(settings, [Some(volts(&bus.scl)), Some(volts(&bus.sda))]);
    app.show_capture(export::Capture { frame, view: settings }, std::path::Path::new("bus.csv"));
    app.open.decoded = true;
    for protocol in [Protocol::I2c, Protocol::Spi] {
        app.s.protocol = protocol;
        // On I2C's clock and data, SPI reads the same bits and acknowledgements.
        app.s.spi.bits = 9;
        for size in [[1360.0, 820.0], [900.0, 560.0]] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
        }
    }
    app.s.protocol = Protocol::I2c;
    assert_eq!(app.decoded_text(), ["S 50W+ 5A- P"]);
    app.s.protocol = Protocol::Spi;
    // The stop adds one more rising edge, in step with the bytes' nine.
    assert!(app.decoded_text()[0].starts_with("140 0B5"), "{:?}", app.decoded_text());
    // With a channel off there is nothing to read.
    app.s.settings.ch[1].on = false;
    app.s.protocol = Protocol::I2c;
    app.frame = None;
    assert!(app.decoded_text().is_empty());
    app.close();
}

/// The limits of a scope with this many channels, as if one had been opened.
fn with_channels(n: usize) -> crate::limits::Limits {
    let mut scope = ownoscope_instruments::mock_scpi::capabilities();
    scope.channels = n;
    crate::limits::Limits::of(&scope)
}

#[test]
fn a_bus_on_ch3_and_ch4_is_read_on_the_pair_chosen() {
    let ctx = egui::Context::default();
    let mut s = Saved { decode_on: true, protocol: Protocol::I2c, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    s.i2c.lines = Pair::new(Chan::of(3), Chan::of(2));
    let mut app = OscApp::build(&ctx, s, None);
    app.s.settings.running = false;
    let mut bus = crate::decode::i2c::testing::Bus::new();
    bus.start().byte(0xA0, true).byte(0x5A, false).stop();
    let volts = |l: &[bool]| l.iter().map(|&h| if h { 3.3f32 } else { 0.0 }).collect::<Vec<f32>>();
    let mut settings = Settings { time_per_div: 50e-6, hpos: 0.0, ..*app.st() };
    settings.ch[2].on = true;
    settings.ch[3].on = true;
    app.s.settings = settings;
    let mut frame = crate::testutil::frame(settings, [None, None]);
    // SCL on CH4, SDA on CH3.
    (frame.ch[3], frame.ch[2]) = (Some(volts(&bus.scl)), Some(volts(&bus.sda)));
    app.show_capture(export::Capture { frame, view: settings }, std::path::Path::new("bus.csv"));
    // A scope with two channels has no such lines: the choice is kept and said so.
    assert!(app.decoded_text().is_empty());
    app.s.settings.limits = with_channels(4);
    assert_eq!(app.decoded_text(), ["S 50W+ 5A- P"]);
    app.close();
}

#[test]
fn the_window_and_screen_follow_the_system_between_light_and_dark() {
    let ctx = egui::Context::default();
    let mut s = Saved {
        zoom: true,
        fft: true,
        fft_cursors: true,
        cursor_mode: CursorMode::Volts,
        decode_on: true,
        persist: Persist::Infinite,
        graded: true,
        appearance: theme::Appearance::System,
        dark_screen: false,
        ..Saved::default()
    };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    // Starting dark, then switched by the system while running.
    for theme in [egui::Theme::Dark, egui::Theme::Light, egui::Theme::Dark] {
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0))),
                system_theme: Some(theme),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let dark = theme == egui::Theme::Dark;
        assert_eq!(ctx.global_style().visuals.dark_mode, dark);
        assert_eq!(app.ui_pal().dark, dark);
        assert_eq!(app.screen_pal().dark, dark);
        // Our own style, not egui's, and a screen that goes with it.
        let panel = ctx.global_style().visuals.panel_fill;
        assert_eq!(panel.r() < 128, dark);
        assert_eq!(app.screen_pal().background.r() < 128, dark);
        assert_eq!(ctx.global_style().spacing.item_spacing, vec2(6.0, 6.0));
    }
    app.close();
}

#[test]
fn the_chosen_appearance_overrides_the_system() {
    use theme::Appearance;
    let ctx = egui::Context::default();
    let mut s = Saved { appearance: Appearance::Light, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.open.settings = true;
    for (appearance, dark_screen, window, screen) in [
        (Appearance::Light, false, false, false),
        (Appearance::Light, true, false, true),
        (Appearance::Dark, false, true, true),
        (Appearance::System, false, false, false),
    ] {
        (app.s.appearance, app.s.dark_screen) = (appearance, dark_screen);
        for _ in 0..3 {
            // A light system throughout.
            let input = egui::RawInput { system_theme: Some(egui::Theme::Light), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
        }
        assert_eq!((app.ui_pal().dark, app.screen_pal().dark), (window, screen), "{appearance:?}");
    }
    app.close();
}

#[test]
fn persistence_and_dots_draw_and_collect_captures() {
    let size = [1360.0, 820.0];
    use display::TraceStyle::{Dots, Linear, Sinc};
    for (persist, graded, traces) in [
        (Persist::Recent, true, Sinc),
        (Persist::Seconds(5.0), false, Dots),
        (Persist::Seconds(0.5), true, Linear),
        (Persist::Infinite, true, Dots),
        (Persist::Recent, false, Dots),
    ] {
        let s = Saved { persist, graded, traces, grid: 2.0, zoom: true, ..Saved::default() };
        let app = draw(s, size);
        let raster = &app.screen.raster;
        if persist == Persist::Recent {
            assert!(raster.captures() <= crate::persistence::RECENT as u32, "{}", raster.captures());
        }
        assert!(raster.captures() >= 2, "{persist:?}");
        // The demo's high level is 3.8 divisions above the bottom on CH1 and some
        // capture went through it in the middle of a high stretch.
        let rows = (0..crate::persistence::ROWS).filter(|&r| raster.hits(0, 200, r) > 0).count();
        assert!(rows > 0, "{persist:?}");
    }
}

#[test]
fn roll_mode_draws_a_plain_moving_trace_without_statistics() {
    let ctx = egui::Context::default();
    let mut s = Saved { persist: Persist::Infinite, graded: true, statistics: true, ..Saved::default() };
    (s.settings.source, s.settings.time_per_div) = (SourcePref::Demo, 0.5);
    let mut app = OscApp::build(&ctx, s, None);
    let started = Instant::now();
    // Long enough for several looks at the trace; a slow computer may need longer for
    // the first.
    while started.elapsed().as_secs_f64() < 0.6 || !app.frame.as_ref().is_some_and(|f| f.rolling) {
        assert!(started.elapsed().as_secs() < 20);
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    app.close();
    assert!(app.frame.as_ref().is_some_and(|f| f.rolling));
    assert!(!app.uses_raster() && app.past.history.is_empty());
    assert_eq!((app.screen.raster.captures(), app.meas_stats[0][0].n), (0, 0));
}

#[test]
fn persistence_restarts_when_the_view_changes_and_stays_while_stopped() {
    let ctx = egui::Context::default();
    let mut s = Saved { persist: Persist::Seconds(0.5), ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(40));
    };
    let started = Instant::now();
    while app.screen.raster.captures() < 3 {
        assert!(started.elapsed().as_secs() < 20);
        pass(&mut app);
    }
    // Stopped: nothing ages away.
    app.s.settings.running = false;
    // A capture on its way may still arrive.
    for _ in 0..3 {
        pass(&mut app);
    }
    let held = app.screen.raster.captures();
    std::thread::sleep(std::time::Duration::from_millis(700));
    pass(&mut app);
    assert_eq!(app.screen.raster.captures(), held);
    // Another range: only the capture on screen is left.
    app.s.settings.step_volts(0, -1);
    pass(&mut app);
    assert_eq!(app.screen.raster.captures(), 1);
    app.s.persist = Persist::Off;
    pass(&mut app);
    assert_eq!(app.screen.raster.captures(), 0);
    app.close();
}

#[test]
fn the_digital_phosphor_lights_fades_and_holds() {
    use digital::Scheme;
    for scheme in Scheme::ALL {
        let ctx = egui::Context::default();
        // Persistence set as well: the phosphor takes its place.
        let mut s =
            Saved { dpo: true, dpo_decay: 0.1, dpo_scheme: scheme, persist: Persist::Infinite, ..Saved::default() };
        (s.graded, s.settings.source) = (true, SourcePref::Demo);
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "light", |a| a.digital.light() > 0.0);
        assert!(app.shows_digital() && !app.uses_raster());
        assert_eq!(app.screen.raster.captures(), 0);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(40));
        };
        // Stopped, it holds.
        app.s.settings.running = false;
        for _ in 0..3 {
            pass(&mut app);
        }
        let held = app.digital.light();
        std::thread::sleep(std::time::Duration::from_millis(500));
        pass(&mut app);
        assert_eq!(app.digital.light(), held);
        // Another range starts it again, with the capture on screen alone.
        app.s.settings.step_volts(0, -1);
        pass(&mut app);
        assert!(app.digital.light() > 0.0 && app.digital.light() < held);
        app.s.traces = display::TraceStyle::Dots;
        pass(&mut app);
        assert!(app.digital.light() > 0.0);
        app.s.dpo = false;
        pass(&mut app);
        assert_eq!(app.digital.light(), 0.0);
        assert!(app.uses_raster());
        app.close();
    }
}

#[test]
fn settings_from_before_the_version_number_are_not_read() {
    let mut store = Store::default();
    let now = Saved { grid: 0.5, ..Saved::default() };
    eframe::set_value(&mut store, "k", &now);
    let back = eframe::get_value::<Saved>(&store, "k").and_then(Saved::migrate).unwrap();
    assert!(back.version == VERSION && back.grid == 0.5);
    assert!(serde_json::from_str::<Saved>(r#"{"grid": 0.5}"#).unwrap().migrate().is_none());
    let path = std::env::temp_dir().join(format!("ownoscope-old-setup-{}.json", std::process::id()));
    std::fs::write(&path, now.setup_text().unwrap()).unwrap();
    assert_eq!(Saved::read(&path).map(|s| s.version), Ok(VERSION));
    std::fs::write(&path, r#"{"grid": 0.5}"#).unwrap();
    assert!(Saved::read(&path).is_err());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn settings_with_the_old_colours_get_the_new_ones() {
    let own: display::Colours =
        serde_json::from_str(r#"{"channels": [[1, 2, 3], [4, 5, 6]], "math": [7, 8, 9]}"#).unwrap();
    let old = Saved { version: 1, colours: own, light_colours: own, ..Saved::default() };
    let new = old.migrate().unwrap();
    assert_eq!((new.colours, new.light_colours), (display::Colours::default(), display::Colours::light()));
    // From then on a picked colour stays.
    let picked = Saved { colours: own, ..Saved::default() };
    assert_eq!(picked.migrate().unwrap().colours, own);
}

#[test]
fn eight_named_references_draw_and_save() {
    let mut app = draw(Saved::default(), [1360.0, 820.0]);
    let frame = app.frame.clone().unwrap();
    // One from a file, then from the screen until no place is left.
    let text = export::to_csv(&frame, &frame.settings);
    let file = std::env::temp_dir().join(format!("ownoscope-ref-{}.csv", std::process::id()));
    std::fs::write(&file, text).unwrap();
    app.add_reference_files(&[file.clone(), file.with_extension("missing")]);
    assert_eq!(app.references.len(), 1);
    assert_eq!(app.references[0].name, file.file_stem().unwrap().to_string_lossy());
    assert!(app.message.as_ref().unwrap().contains("missing"), "{:?}", app.message);
    for _ in 1..references::MAX {
        assert!(app.add_reference(None, frame.clone()));
    }
    assert!(!app.add_reference(None, frame.clone()));
    app.add_reference_files(std::slice::from_ref(&file));
    assert!(app.message.as_ref().unwrap().contains("all 8"), "{:?}", app.message);
    let _ = std::fs::remove_file(&file);
    // A removed place is used again, with its number.
    app.references.remove(2);
    app.add_reference(None, frame);
    assert_eq!(app.references.last().unwrap().name, "Ref 3");
    app.references[1].shown = false;
    app.compare = Some(app.references[0].colour_place());
    let (r, differences) = app.differences().unwrap();
    assert!(!r.name.is_empty() && differences[0].is_some());
    let ctx = egui::Context::default();
    for size in [[1360.0, 820.0], [900.0, 560.0]] {
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| app.draw(ui));
        output.textures_delta.clear();
    }
    app.close();
}

#[test]
fn a_capture_is_edited_between_the_cursors_and_run_goes_back() {
    let mut app = draw(Saved { cursor_mode: CursorMode::Time, ..Default::default() }, [1360.0, 820.0]);
    app.s.settings.running = false;
    let st = *app.st();
    let span = st.t_right() - st.t_left();
    app.s.cursor_t = [st.t_left() + span * 0.25, st.t_left() + span * 0.5];
    let len = |app: &OscApp| app.frame.as_ref().unwrap().ch[0].as_ref().unwrap().len();
    let whole = len(&app);
    app.edit_capture(editing::Edit::Cut);
    let cut = len(&app);
    assert!(cut < whole && app.opened.is_some(), "{cut} {whole}");
    app.edit_capture(editing::Edit::Paste);
    assert_eq!(len(&app), whole);
    app.undo_edit();
    assert_eq!(len(&app), cut);
    app.undo_edit();
    assert_eq!(len(&app), whole);
    app.edit_capture(editing::Edit::Keep);
    assert_eq!(len(&app), whole - cut);
    app.close_capture();
    assert!(app.opened.is_none());
    app.close();
}

#[test]
fn the_xy_view_draws_on_a_phosphor_screen_and_replays() {
    let setup = Saved { xy: true, xy_phosphor: true, ..Default::default() };
    let mut app = draw(setup, [1360.0, 820.0]);
    app.replay.start();
    let ctx = egui::Context::default();
    for _ in 0..5 {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.replay.reached().is_some_and(|at| at > 0.0));
    app.close();
}

#[test]
fn every_decoder_draws_and_the_bytes_read_as_pn532_frames() {
    for protocol in Protocol::ALL {
        let setup = Saved { decode_on: true, protocol, pn532: true, ..Default::default() };
        let mut app = draw(setup, [1360.0, 820.0]);
        app.open.decoded = true;
        app.close();
    }
}

#[test]
fn the_whole_window_draws_in_every_language() {
    for language in crate::lang::Language::ALL {
        let setup = Saved { language, fft: true, zoom: true, ..Default::default() };
        draw(setup, [1360.0, 820.0]).close();
    }
    crate::lang::choose(Default::default());
}

#[test]
fn the_spectrogram_collects_captures_and_cuts_one_up() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.open.spectrogram = true;
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let started = Instant::now();
    while app.spectrogram.rows() < 4 {
        assert!(started.elapsed().as_secs() < 20, "no rows arrived");
        pass(&mut app);
    }
    app.spectrogram.look_within();
    pass(&mut app);
    assert!(app.spectrogram.rows() > 20);
    // Its own span, which leaves the spectrum view's alone; a start beyond what the
    // span leaves room for is moved back.
    (app.s.spectrogram_span, app.s.spectrogram_from) = (2, 1e12);
    pass(&mut app);
    let edge = app.s.spectrogram_from;
    assert!(edge > 0.0 && edge < 1e12, "{edge}");
    assert_eq!((app.s.fft_span, app.s.fft_from), (0, 0.0));
    // As a surface, in every style, with a logarithmic axis and its settings open.
    (app.s.spectrogram_span, app.s.spectrogram_3d) = (0, true);
    for (style, log) in [
        (crate::surface::Style::Surface, false),
        (crate::surface::Style::Mesh, true),
        (crate::surface::Style::Lines, false),
    ] {
        (app.s.spectrogram_style, app.s.spectrogram_log) = (style, log);
        app.open_popup = Some(corner::Corner::Spectrogram);
        pass(&mut app);
        pass(&mut app);
        assert!(app.spectrogram.triangles() > 1000, "{style:?}");
    }
    app.close();
}

#[test]
fn the_spectrogram_surface_turns_zooms_and_holds_a_cursor() {
    use egui::{Event, Modifiers, PointerButton};
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    (s.spectrogram_3d, s.settings.running) = (true, true);
    let mut app = OscApp::build(&ctx, s, None);
    app.open.spectrogram = true;
    let mut time = 0.0;
    let mut pass = |app: &mut OscApp, events: Vec<Event>| {
        time += 0.05;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0)));
        let input = egui::RawInput { events, screen_rect, time: Some(time), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let started = Instant::now();
    while app.spectrogram.rows() < 10 || app.spectrogram.picture_rect().is_none() {
        assert!(started.elapsed().as_secs() < 20, "no surface");
        pass(&mut app, Vec::new());
    }
    // Stopped, so that the rows stay as they are.
    app.s.settings.running = false;
    for _ in 0..5 {
        pass(&mut app, Vec::new());
    }
    let middle = app.spectrogram.picture_rect().unwrap().center();
    let button = |pos, pressed, button| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
    let drag = |pass: &mut dyn FnMut(&mut OscApp, Vec<Event>), app: &mut OscApp, which| {
        pass(app, vec![Event::PointerMoved(middle)]);
        pass(app, vec![button(middle, true, which)]);
        pass(app, vec![Event::PointerMoved(middle + vec2(50.0, 10.0))]);
        pass(app, vec![button(middle + vec2(50.0, 10.0), false, which)]);
    };
    let before = app.s.spectrogram_view;
    drag(&mut pass, &mut app, PointerButton::Primary);
    let turned = app.s.spectrogram_view;
    assert!(turned.yaw < before.yaw && turned.pitch > before.pitch && turned.pan == before.pan, "{turned:?}");
    drag(&mut pass, &mut app, PointerButton::Secondary);
    let moved = app.s.spectrogram_view;
    assert!(moved.pan[0] > 0.0 && moved.yaw == turned.yaw, "{moved:?}");
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 120.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    pass(&mut app, vec![Event::PointerMoved(middle), wheel]);
    for _ in 0..20 {
        pass(&mut app, Vec::new());
    }
    assert!(app.s.spectrogram_view.zoom > 1.2, "{:?}", app.s.spectrogram_view);
    // Twice in the same place: back to the usual view, but as high as chosen.
    app.s.spectrogram_view.height = 0.8;
    for _ in 0..2 {
        pass(&mut app, vec![button(middle, true, PointerButton::Primary)]);
        pass(&mut app, vec![button(middle, false, PointerButton::Primary)]);
    }
    assert_eq!(app.s.spectrogram_view, crate::surface::View { height: 0.8, ..Default::default() });
    // A click on the surface holds the cursor, the next one lets it go.
    for _ in 0..20 {
        pass(&mut app, Vec::new());
    }
    for held in [true, false] {
        pass(&mut app, vec![button(middle, true, PointerButton::Primary)]);
        pass(&mut app, vec![button(middle, false, PointerButton::Primary)]);
        assert_eq!(app.spectrogram.holds_cursor(), held);
        for _ in 0..20 {
            pass(&mut app, Vec::new());
        }
    }
    app.close();
}

#[test]
fn the_eye_and_jitter_windows_collect_the_demo_signal() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    // Several periods of the demo's 1 kHz.
    s.settings.time_per_div = 500e-6;
    let mut app = OscApp::build(&ctx, s, None);
    (app.open.eye, app.open.jitter) = (true, true);
    let started = Instant::now();
    while app.eye.captures() < 3 || app.jitter.captures() < 3 {
        assert!(started.elapsed().as_secs() < 20, "nothing collected");
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // The breakdown, with each of its charts, as a clock and as data.
    use jitter_breakdown::Chart;
    for data in [false, true] {
        for chart in [Chart::Histogram, Chart::OverTime, Chart::Spectrum, Chart::ByEdge] {
            app.jitter.show_breakdown(data, chart);
            let started = Instant::now();
            // A few frames after the first capture, so that the chart has something.
            let mut drawn = 0;
            while drawn < 3 {
                assert!(started.elapsed().as_secs() < 20, "nothing broken down");
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
                std::thread::sleep(std::time::Duration::from_millis(5));
                // The demo's square wave keeps no bit clock worth the name.
                drawn += u32::from(data || app.jitter.broken_down() > 0);
            }
        }
    }
    app.close();
}

#[test]
fn the_power_window_draws_with_and_without_a_current() {
    for current in [false, true] {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.settings.time_per_div = 500e-6;
        s.settings.ch[1].current = current;
        let mut app = OscApp::build(&ctx, s, None);
        app.open.power = true;
        app.power.use_typed(1000.0);
        let started = Instant::now();
        let mut passes = 0;
        while passes < 10 || app.frame.is_none() {
            assert!(started.elapsed().as_secs() < 20, "no captures arrived");
            let screen = Rect::from_min_size(Pos2::ZERO, [1360.0, 820.0].into());
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
            passes += 1;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.close();
    }
}

#[test]
fn alternate_and_external_triggers_draw() {
    let mut s = Saved::default();
    s.settings.trigger.alternate = true;
    s.settings.multi = MultiOut::Level;
    let app = draw(s.clone(), [900.0, 560.0]);
    let f = app.frame.as_ref().unwrap();
    // Both demo channels are triggered, and phase between them means nothing.
    assert!(f.triggered && f.settings.alternating());
    assert!(app.analysis.meas[1].unwrap().phase.is_none() && app.analysis.delay.is_none());
    (s.settings.trigger.alternate, s.settings.trigger.external) = (false, true);
    let app = draw(s, [1360.0, 820.0]);
    // Nothing is wired to the demo signal's multi port.
    assert!(!app.frame.as_ref().unwrap().triggered);
}

#[test]
fn pulse_and_slope_triggers_draw_and_find_the_demo_signal() {
    for kind in [TrigKind::Pulse, TrigKind::Slope] {
        let mut s = Saved::default();
        let t = &mut s.settings.trigger;
        (t.kind, t.level, t.level2) = (kind, 1.6, 0.5);
        // The demo's pulses are 500 µs wide and its edges take 40 ns.
        (t.width_is, t.width) = match kind {
            TrigKind::Pulse => (WidthIs::Equal, 500e-6),
            _ => (WidthIs::Shorter, 10e-6),
        };
        let app = draw(s, [1360.0, 820.0]);
        assert!(app.frame.as_ref().unwrap().triggered, "{kind:?}");
    }
    // Each of the two slope levels is dragged by its own marker.
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    (s.settings.trigger.kind, s.settings.trigger.level, s.settings.trigger.level2) = (TrigKind::Slope, 2.5, 0.5);
    let mut app = OscApp::build(&ctx, s, None);
    let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: false, icon: Default::default() };
    mouse.pass(&mut app, Vec::new());
    // CH1's zero is half a division up from the middle: 50 points a volt.
    let y = |volts: f32| 1.0 + 200.0 - (volts + 0.5) * 50.0;
    mouse.drag(&mut app, pos2(1.0 + 999.0, y(0.5)), pos2(1.0 + 999.0, y(1.0)));
    let t = app.st().trigger;
    assert!((t.level2 - 1.0).abs() < 0.03 && t.level == 2.5, "{t:?}");
    mouse.drag(&mut app, pos2(1.0 + 999.0, y(2.5)), pos2(1.0 + 999.0, y(2.0)));
    assert!((app.st().trigger.level - 2.0).abs() < 0.03);
    app.close();
}

#[test]
fn graded_colours_run_from_blue_to_red() {
    let (rare, often) = (display::graded(1, 1000), display::graded(1000, 1000));
    assert!(rare.b() > rare.r() && often.r() > often.b());
    assert_eq!(display::graded(1, 1), often);
}

/// The settings store of the window, in memory: it writes RON.
#[derive(Default)]
struct Store(std::collections::HashMap<String, String>);
impl eframe::Storage for Store {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

#[test]
fn a_channel_the_scope_has_not_got_stays_chosen() {
    let third = Chan::of(2);
    let mut s = Saved { decode_on: true, logic_trace: true, ..Saved::default() };
    s.uart.channel = Wires::One(third);
    s.kline.channel = Wires::One(third);
    (s.can.channel, s.lin.channel, s.onewire.channel) = (third, third, third);
    (s.smartcard.channel, s.infrared.channel, s.magstripe.channel) = (third, third, third);
    let lines = Pair::new(third, Chan::CH1);
    (s.i2c.lines, s.spi.lines, s.usb.lines, s.ps2.lines, s.wiegand.lines) = (lines, lines, lines, lines, lines);
    (s.mask.channel, s.search.channel, s.soft.channel) = (third, third, third);
    s.tidy();
    // Kept through a setup file and the settings' own store.
    let mut store = Store::default();
    eframe::set_value(&mut store, "k", &s);
    for back in [
        serde_json::from_str::<Saved>(&serde_json::to_string(&s).unwrap()).unwrap(),
        eframe::get_value::<Saved>(&store, "k").unwrap(),
    ] {
        assert_eq!((back.uart.channel, back.can.channel, back.spi.clock()), (Wires::One(third), third, third));
    }
    // And every decoder draws on the demo's two channels, with nothing to read.
    for protocol in Protocol::ALL {
        s.protocol = protocol;
        draw(s.clone(), [1360.0, 820.0]);
    }
}

#[test]
fn the_spectrum_can_be_of_the_math_trace() {
    let mut s = Saved {
        fft: true,
        fft_source: MATH_CURSOR,
        math: MathOp::Mul(Default::default()),
        fft_quality: true,
        ..Saved::default()
    };
    let app = draw(s.clone(), [1360.0, 820.0]);
    let (spec, unit) = app.spectrum().expect("a spectrum of CH1 × CH2");
    assert_eq!(unit, "V²");
    assert!(spec.peak().is_some());
    assert_eq!(app.spectrum_state.held_source, (MATH_CURSOR, Some(MathOp::Mul(Default::default()))));
    // A computed trace has no converter, so no bits of it are claimed.
    let text = app.quality_text().expect("quality readings");
    assert!(!text.contains("ENOB") && !text.contains("of range"), "{text}");
    // Without a math trace there is nothing to transform.
    s.math = MathOp::Off;
    assert!(draw(s, [1360.0, 820.0]).spectrum().is_none());
}

#[test]
fn current_display_draws_and_measures_in_amps() {
    let mut s = Saved {
        math: MathOp::Mul(Default::default()),
        cursor_mode: CursorMode::Volts,
        cursor_ch: 1,
        fft: true,
        fft_source: 1,
        statistics: true,
        ..Saved::default()
    };
    s.settings.ch[1].current = true;
    s.settings.ch[1].volts_per_amp = 10.0;
    // 100 mA/div on screen, and a trigger level in volts on CH1.
    let app = draw(s.clone(), [1360.0, 820.0]);
    // The demo's 2.5 V across 10 ohms.
    assert!((app.analysis.meas[1].unwrap().vmax - 0.25).abs() < 0.02);
    assert_eq!(app.cursor_scale(1).2, "A");
    assert_eq!(app.cursor_scale(MATH_CURSOR).2, "W");
    s.xy = true;
    let mut app = draw(s, [900.0, 560.0]);
    // A new sensitivity takes the trigger level, cursors and capture with it.
    app.s.settings.trigger.source = Chan::CH2;
    app.s.settings.trigger.level = 0.1;
    app.s.cursor_v = [0.05, 0.2];
    app.s.logic[1] = Threshold { manual: true, level: 0.1, hysteresis: 0.02 };
    let before = app.st().ch[1];
    app.s.settings.ch[1].volts_per_amp = 1.0;
    app.follow_scale(1, before);
    app.rescale_frame();
    assert!((app.st().trigger.level - 1.0).abs() < 1e-9 && (app.s.cursor_v[1] - 2.0).abs() < 1e-9);
    let th = app.s.logic[1];
    assert!((th.level - 1.0).abs() < 1e-9 && (th.hysteresis - 0.2).abs() < 1e-9);
    app.analyze();
    assert!((app.analysis.meas[1].unwrap().vmax - 2.5).abs() < 0.2);
}

#[test]
fn linear_spectrum_with_cursors_and_list_draws() {
    let s = Saved {
        fft: true,
        fft_linear: true,
        fft_cursors: true,
        fft_cursor: [1000.0, 3000.0],
        fft_phase: true,
        fft_channel: spectrum::ChannelSetup { on: true, ..Default::default() },
        fft_marker: Some(1000.0),
        fft_window: Window::Hamming,
        // Enough periods on screen to separate the harmonics.
        settings: Settings { time_per_div: 2e-3, ..Settings::default() },
        ..Saved::default()
    };
    for size in [[1360.0, 820.0], [900.0, 560.0]] {
        let mut app = draw(s.clone(), size);
        let (spec, unit) = app.spectrum().unwrap();
        assert_eq!(unit, "V");
        // The demo's 1 kHz square wave.
        assert!((spec.components(5)[0].hz - 1000.0).abs() < 20.0);
        // The wave rises through its middle at the trigger.
        let deg = app.phase_of(spec.components(5)[0].hz).unwrap();
        assert!((deg + 90.0).abs() < 15.0, "{deg}");
        app.open.components = true;
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    }
}

#[test]
fn the_counter_counts_the_demo_signal() {
    let ctx = egui::Context::default();
    let mut s = Saved { settings: Settings { time_per_div: 2e-3, ..Settings::default() }, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.open.counter = true;
    let started = Instant::now();
    while app.counter.counted[0].counter.total().is_none_or(|t| t.captures < 3) {
        assert!(started.elapsed().as_secs() < 20, "no reading");
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let t = app.counter.counted[0].counter.total().unwrap();
    assert!((t.hz - 1000.0).abs() < 1.0, "{t:?}");
    app.close();
}

#[test]
fn a_probe_correction_reaches_the_captures_and_is_saved() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let point = |hz, gain_db| crate::bode::Point { hz, gain_db, phase_deg: 0.0, coherence: None };
    s.correction[0] = Correction::new(&[point(10.0, 0.0), point(100.0, -6.0206)]).map(Arc::new);
    let saved: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(saved.correction, s.correction);
    let mut app = OscApp::build(&ctx, s, None);
    let started = Instant::now();
    // The demo's 1 kHz lies above the curve, where it has half the size: doubled.
    while app.analysis.meas[0].is_none_or(|m| m.top - m.base < 5.0) {
        assert!(started.elapsed().as_secs() < 20, "not corrected");
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let f = app.frame.as_ref().unwrap();
    assert!(f.unprocessed[0].is_some() && f.unprocessed[1].is_none());
    app.close();
}

#[test]
fn every_sample_is_recorded_until_the_timebase_changes() {
    let ctx = egui::Context::default();
    // 50 ms/div, 10 kS/s: the samples held span half a second, so that a slow
    // machine does not leave gaps.
    let mut s = Saved { settings: Settings { time_per_div: 50e-3, ..Settings::default() }, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.open.logger = true;
    let path = std::env::temp_dir().join(format!("ownoscope-record-{}.csv", std::process::id()));
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    pass(&mut app);
    app.record_to(path.clone());
    let started = Instant::now();
    let samples = |app: &OscApp| match &app.core().record() {
        crate::acquisition::RecordState::Running(p) => p.samples,
        _ => 0,
    };
    while samples(&app) < 20_000 {
        assert!(started.elapsed().as_secs() < 20, "nothing recorded");
        pass(&mut app);
    }
    assert!(app.recording() && app.frame.as_ref().is_some_and(|f| f.rolling));
    app.s.settings.time_per_div = 100e-3;
    while app.recording() {
        assert!(started.elapsed().as_secs() < 20, "it went on");
        pass(&mut app);
    }
    let crate::acquisition::RecordState::Done(text) = app.core().record() else {
        panic!("no summary");
    };
    assert!(text.contains("timebase") && text.contains("no gaps"), "{text}");
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.lines().count() > 20_000 && file.starts_with("time_s,ch1_V,ch2_V\n"));
    // Ordinary captures come again.
    let seq = app.frame.as_ref().unwrap().seq;
    while app.frame.as_ref().is_some_and(|f| f.seq <= seq || f.rolling) {
        assert!(started.elapsed().as_secs() < 20, "no capture after it");
        pass(&mut app);
    }
    app.close();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn an_opened_capture_replaces_the_signal_until_run() {
    let live = Settings { time_per_div: 2e-3, ..Settings::default() };
    let mut app = draw(Saved { settings: live, ..Saved::default() }, [1360.0, 820.0]);
    // Save what is on screen, as if the scope had been on a slower timebase.
    let text = export::to_csv(app.frame.as_ref().unwrap(), app.st());
    app.s.settings.time_per_div = 50e-9;
    app.s.settings.ch[1].on = false;
    let capture = export::from_csv(&text, *app.st()).unwrap();
    let samples = capture.frame.ch[0].as_ref().unwrap().len();
    app.show_capture(capture, std::path::Path::new("/somewhere/saved.csv"));
    assert_eq!(app.opened.as_ref().unwrap().name, "saved.csv");
    assert!(!app.st().running && app.st().time_per_div == 2e-3 && app.st().ch[1].on);
    assert!((app.analysis.meas[0].unwrap().freq.unwrap() - 1000.0).abs() < 5.0);
    assert!(app.stats.n == 1);

    // Everything that works on a capture works on it, and live frames stay out.
    app.s.fft = true;
    app.s.zoom = true;
    app.s.decode_on = true;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    let f = app.frame.clone().unwrap();
    assert!(f.source == SourceKind::File && f.ch[0].as_ref().unwrap().len() == samples);
    assert!(app.spectrum().is_some() && !app.decoded_uart().is_empty());
    assert!((app.sample_rate() - 1.0 / f.dt).abs() < 1.0);

    // Opening another file keeps the way back to the live settings.
    let again = export::from_csv(&text, *app.st()).unwrap();
    app.show_capture(again, std::path::Path::new("again.csv"));
    app.toggle_run();
    assert!(app.opened.is_none() && app.frame.is_none() && app.st().running);
    assert!(app.st().time_per_div == 50e-9 && !app.st().ch[1].on);

    // Single also leaves the file.
    let capture = export::from_csv(&text, *app.st()).unwrap();
    app.show_capture(capture, std::path::Path::new("saved.csv"));
    app.single();
    assert!(app.opened.is_none() && app.st().running && app.st().trigger.mode == TrigMode::Single);
    app.close();
}

#[test]
fn readings_and_spectrum_can_be_limited_to_the_cursors() {
    // The demo's CH1 is high for the first half millisecond after the trigger.
    let s = Saved { cursor_mode: CursorMode::Time, cursor_t: [4e-4, 1e-4], gate: true, ..Saved::default() };
    let mut app = draw(s, [1360.0, 820.0]);
    assert_eq!(app.span(), (1e-4, 4e-4));
    let m = app.analysis.meas[0].unwrap();
    assert!(m.vmin > 2.0 && m.freq.is_none(), "{m:?}");
    let bins = app.spectrum().unwrap().0.db.len();
    // Cursors off screen leave nothing to read, and nothing breaks.
    app.s.cursor_t = [1.0, 2.0];
    app.analyze();
    assert!(app.analysis.meas[0].is_none() && app.spectrum().is_none());
    // Without the time cursors the gate does nothing.
    app.s.cursor_mode = CursorMode::Off;
    app.analyze();
    assert!(app.analysis.meas[0].unwrap().freq.is_some());
    assert!(app.spectrum().unwrap().0.db.len() > bins);
}

#[test]
fn the_trend_of_any_reading_collects_with_its_times_and_draws() {
    let s = Saved { math: MathOp::Add(Default::default()), ..Saved::default() };
    let mut app = draw(s, [1360.0, 820.0]);
    let freq = &app.meas_stats[0][Metric::Frequency as usize];
    assert!(freq.history.len() > 1 && freq.history.len() == freq.times.len());
    assert!(freq.times.iter().zip(freq.times.iter().skip(1)).all(|(a, b)| b >= a && *a > 1e9));
    app.open.trend = true;
    let ctx = egui::Context::default();
    for trace in [0, 1, MATH_CURSOR, trend::DELAY] {
        app.s.trend = trend::TrendOf { trace, metric: Metric::Vpp };
        for _ in 0..2 {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
    }
    // Nothing collected, and a value that never changes.
    app.reset_statistics();
    let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
    output.textures_delta.clear();
    app.stats.add(1e-6, 5.0);
    let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
    output.textures_delta.clear();
    app.close();
}

#[test]
fn the_scrollback_is_looked_through_while_the_scope_goes_on() {
    let mut s = Saved::default();
    (s.settings.time_per_div, s.settings.source) = (5e-3, SourcePref::Demo);
    let ctx = egui::Context::default();
    let mut app = OscApp::build(&ctx, s, None);
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    };
    let kept = |app: &OscApp| app.core().timeline().read().span().map_or(0.0, |(a, b)| b - a);
    // Captures made before the first drawing switched the scrollback on may lie
    // before the stretch read without gaps: that is what is looked at.
    let stretch = |app: &OscApp| {
        let runs = app.core().timeline().read().runs(f64::MIN, f64::MAX);
        runs.iter().find(|r| !r.capture && r.len as f64 * r.dt > 0.15).map(|r| r.start + 0.075)
    };
    let started = Instant::now();
    while stretch(&app).is_none() || kept(&app) < 0.5 {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(10));
        pass(&mut app);
    }
    let (oldest, _) = app.core().timeline().read().span().unwrap();
    let at = stretch(&app).unwrap();
    app.scroll_to(at);
    pass(&mut app);
    let f = app.frame.clone().unwrap();
    assert_eq!(app.trigger_state().0, "Looking back");
    assert!(!f.rolling && f.ch[0].as_ref().unwrap().len() >= 4999);
    // It lies on the screen where it was in time: the place asked for is in the
    // middle of the screen.
    let middle = app.st().t_left() + HDIVS * app.st().tdiv() / 2.0;
    let end = f.t0 + f.ch[0].as_ref().unwrap().len() as f64 * f.dt;
    assert!((f.time - (end - middle) - at).abs() < 1e-3);
    // The scope goes on meanwhile, and the screen stays.
    let before = kept(&app);
    std::thread::sleep(std::time::Duration::from_millis(100));
    pass(&mut app);
    assert!(kept(&app) > before);
    assert_eq!(app.frame.as_ref().unwrap().seq, f.seq);
    // Another range does not change what was seen.
    app.s.settings.step_volts(0, 1);
    pass(&mut app);
    pass(&mut app);
    assert_ne!(app.frame.as_ref().unwrap().settings.range(0), app.st().range(0));
    app.step_scroll(-1.0);
    pass(&mut app);
    assert!(app.scrolled_back().unwrap() > 0.0);
    // Zoomed in on a stretch, the strip shows it and the screen its middle.
    app.zoom_strip(oldest + 0.1, oldest + 0.4);
    pass(&mut app);
    let (left, right) = app.strip_range().unwrap();
    assert!((right - 1e-3 - left - 0.3).abs() < 1e-6 && (left - (oldest + 0.1)).abs() < 1e-6, "{left} {right}");
    let at = app.past.scroll.as_ref().unwrap().at;
    assert!(at > left && at < right);
    // No less than a screen's worth.
    app.zoom_strip(at, at + 1e-4);
    let (left, right) = app.strip_range().unwrap();
    assert!((right - 1e-3 - left - HDIVS * app.st().tdiv()).abs() < 1e-6);
    app.back_to_live();
    pass(&mut app);
    app.scroll_to(at);
    // Back to live forgets the zoom.
    let (left, right) = app.strip_range().unwrap();
    assert!((right - 1e-3 - left - 10.0).abs() < 1e-6);
    app.back_to_live();
    pass(&mut app);
    assert!(app.past.scroll.is_none() && app.frame.as_ref().unwrap().seq < 1 << 62);
    // Stopped, it is looked through all the same; Run goes back to the live signal.
    app.s.settings.running = false;
    pass(&mut app);
    app.scroll_to(oldest + 0.1);
    pass(&mut app);
    assert!(app.past.scroll.is_some());
    app.toggle_run();
    pass(&mut app);
    assert!(app.past.scroll.is_none());
    // Captures only: there is still something to look at.
    app.set_keeping(timeline_bar::Keep::Captures);
    assert!(app.s.keep_captures && !app.s.scrollback);
    pass(&mut app);
    app.clear_looking_back();
    let started = Instant::now();
    while app.core().timeline().read().marks().len() < 3 {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(10));
        pass(&mut app);
    }
    app.step_capture(-1);
    pass(&mut app);
    assert!(app.mark_place().is_some());
    // Nothing: what there was is let go, and nothing more comes; the window goes on.
    app.set_keeping(timeline_bar::Keep::Nothing);
    assert!(app.past.scroll.is_none());
    let seen = app.core().frames();
    let started = Instant::now();
    while app.core().frames() < seen + 5 {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(10));
        pass(&mut app);
    }
    assert!(app.core().timeline().read().is_empty() && !app.core().keep_captures());
    app.step_capture(-1);
    pass(&mut app);
    assert!(app.past.scroll.is_none());
    // With no strip to say it, the status pill takes the share of the time seen:
    // from the rate where nothing is kept, else from what the scrollback has.
    app.rates.fps = 20.0;
    let f = app.frame.clone().unwrap();
    let samples = f.ch.iter().flatten().map(Vec::len).max().unwrap();
    let share = (20.0 * samples as f64 * f.dt).min(1.0) * 100.0;
    let said: f64 = app.seen_unsaid().unwrap().parse().unwrap();
    assert!((said - share).abs() <= 0.5, "{said} {share}");
    app.set_keeping(timeline_bar::Keep::Captures);
    app.s.parts.strip = true;
    assert_eq!(app.seen_unsaid(), None);
    app.s.parts.strip = false;
    let started = Instant::now();
    while app.seen_unsaid().is_none() {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(50));
        pass(&mut app);
    }
    app.s.settings.running = false;
    assert_eq!(app.seen_unsaid(), None);
    app.close();
}

#[test]
fn captures_are_stepped_through_played_saved_and_opened() {
    let mut app = draw(Saved { statistics: true, ..Saved::default() }, [1360.0, 820.0]);
    let ctx = egui::Context::default();
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    };
    app.s.settings.running = false;
    pass(&mut app);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let n = app.core().timeline().read().marks().len();
    assert!(n >= 3, "{n}");
    let counted = app.stats.n;
    app.step_capture(-1);
    pass(&mut app);
    assert_eq!(app.mark_place(), Some((n - 2, n)));
    let seq = |app: &OscApp, i: usize| app.core().timeline().read().marks()[i].seq;
    assert_eq!(app.frame.as_ref().unwrap().seq, seq(&app, n - 2));
    app.step_capture(-1000);
    pass(&mut app);
    assert_eq!(app.mark_place(), Some((0, n)));
    // Looking back adds nothing to the statistics.
    assert_eq!(app.stats.n, counted);
    // Between two captures, one step goes to the next that way.
    let between = {
        let t = app.core().timeline().read();
        (t.marks()[1].trigger() + t.marks()[2].trigger()) / 2.0
    };
    app.look_at(between, None);
    app.step_capture(1);
    assert_eq!(app.mark_place(), Some((2, n)));
    app.look_at(between, None);
    app.step_capture(-1);
    assert_eq!(app.mark_place(), Some((1, n)));
    // Playing goes forth to the end and stops there.
    app.past.play_rate = 1000.0;
    app.past.playing = Some(Instant::now());
    let started = Instant::now();
    while app.past.playing.is_some() {
        assert!(started.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(2));
        pass(&mut app);
    }
    assert_eq!(app.mark_place(), Some((n - 1, n)));

    // All of it into a file and back.
    let (text, times) = {
        let t = app.core().timeline().read();
        let frames: Vec<Frame> = (0..n).filter_map(|i| t.capture(i)).collect();
        (export::to_series(frames.iter()), frames.iter().map(|f| f.time).collect::<Vec<_>>())
    };
    let file = std::env::temp_dir().join(format!("ownoscope-series-{}.csv", std::process::id()));
    std::fs::write(&file, text).unwrap();
    app.open_file(&file);
    let _ = std::fs::remove_file(&file);
    pass(&mut app);
    assert_eq!(app.mark_place(), Some((n - 1, n)));
    app.step_capture(-1);
    pass(&mut app);
    let f = app.frame.clone().unwrap();
    assert!(f.source == SourceKind::File && (f.time - times[n - 2]).abs() < 1e-3);
    // Less memory does not shorten a file's captures.
    app.s.memory_mb = 64;
    pass(&mut app);
    assert_eq!(app.core().timeline().read().marks().len(), n);
    // Run leaves the file and its captures behind.
    app.toggle_run();
    pass(&mut app);
    assert!(app.past.scroll.is_none() && app.core().timeline().read().loaded().is_none());
    assert!(app.core().timeline().read().marks().iter().all(|m| m.made.source == SourceKind::Demo));
    app.close();
}

#[test]
fn a_search_steps_through_its_matches() {
    let mut app = draw(Saved::default(), [1360.0, 820.0]);
    let ctx = egui::Context::default();
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    };
    app.open.search = true;
    pass(&mut app);
    let search = |app: &mut OscApp| {
        app.run_search();
        let started = Instant::now();
        while app.searching() {
            assert!(started.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(2));
            pass(app);
        }
        pass(app);
    };
    app.s.settings.running = false;
    pass(&mut app);
    std::thread::sleep(std::time::Duration::from_millis(100));
    search(&mut app);
    let captures = app.core().timeline().read().marks().len();
    // The demo's 1 kHz square wave rises once or twice on a 2 ms screen.
    let n = app.found.hits.len();
    assert!(n >= captures, "{n} in {captures}");
    assert_eq!(app.found.at, Some(0));
    assert_eq!(app.mark_place().unwrap().0, 0);
    assert!(!app.matches_on_screen().is_empty());
    app.step_match(-1);
    pass(&mut app);
    assert_eq!((app.found.at, app.mark_place().unwrap().0), (Some(n - 1), captures - 1));
    app.step_match(1);
    assert_eq!(app.found.at, Some(0));
    // Readings, and the capture on screen alone.
    for what in [crate::search::What::Reading, crate::search::What::Rarest, crate::search::What::Runt] {
        app.s.search = crate::search::Query { what, max: Some(1.0), ..Default::default() };
        search(&mut app);
        assert_eq!(app.found.hits.is_empty(), app.found.at.is_none());
    }
    app.s.search_place = crate::search::Place::Screen;
    app.s.search = Default::default();
    search(&mut app);
    let seq = app.frame.as_ref().unwrap().seq;
    assert!(!app.found.hits.is_empty() && app.found.hits.iter().all(|h| h.seq == Some(seq)));
    // Decoded frames, with every decoder's rows drawn; changing it forgets them.
    app.s.search.what = crate::search::What::Frame;
    app.s.search.wanted = crate::search::Wanted::Address;
    for protocol in crate::decode::Protocol::ALL {
        app.s.protocol = protocol;
        for place in [crate::search::Place::Screen, crate::search::Place::All] {
            app.s.search_place = place;
            search(&mut app);
        }
    }
    assert!(app.s.decode_on);
    app.close();
}

#[test]
fn the_logger_collects_rows_and_draws() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.log.interval = 0.0;
    let mut app = OscApp::build(&ctx, s, None);
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    };
    app.open.logger = true;
    pass(&mut app);
    app.start_log(None);
    let started = Instant::now();
    while app.core().logger().read().as_ref().unwrap().rows.len() < 3 {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(20));
        pass(&mut app);
    }
    app.stop_log();
    pass(&mut app);
    let rows = app.core().logger().read().as_ref().unwrap().rows.len();
    std::thread::sleep(std::time::Duration::from_millis(150));
    let guard = app.core().logger().read();
    let log = guard.as_ref().unwrap();
    // Ended: nothing more is added. CH1's frequency is the demo's.
    assert_eq!(log.rows.len(), rows);
    let freq = log.columns.iter().position(|c| c.metric == Metric::Frequency).unwrap();
    assert!((log.rows[0].cells[freq].unwrap().mean - 1000.0).abs() < 5.0);
    drop(guard);
    app.close();
}

#[test]
fn the_decoded_log_follows_the_line_and_draws() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.settings.time_per_div = 5e-3;
    s.declog.uart.read_as(crate::decode::stack::ReadAs::Bytes);
    let mut app = OscApp::build(&ctx, s, None);
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    };
    app.open.declog = true;
    pass(&mut app);
    let path = std::env::temp_dir().join(format!("ownoscope-declog-window-{}.csv", std::process::id()));
    app.start_declog(path.clone());
    let started = Instant::now();
    while app.core().declog().read().as_ref().is_none_or(|l| l.elapsed() < 0.8) {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(20));
        pass(&mut app);
    }
    app.declog.filter = "bytes".into();
    pass(&mut app);
    app.core().send(Command::DecodedLog(crate::acquisition::api::DecodedLogCommand::Stop));
    std::thread::sleep(std::time::Duration::from_millis(100));
    pass(&mut app);
    assert!(!app.core().declog().read().as_ref().unwrap().running);
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("time,elapsed_s,message"));
    std::fs::remove_file(&path).unwrap();
    app.close();
}

#[test]
fn the_hunt_ends_on_a_trigger_or_at_the_end_of_its_list() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.hunt = crate::hunt::Setup { from: 3.8, to: 4.4, steps: 2, dwell: 0.2, passes: 1, ..Default::default() };
    let mut app = OscApp::build(&ctx, s, None);
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    app.open.hunt = true;
    pass(&mut app);
    let original = app.s.settings;
    // Far above the demo signal: nothing triggers, and the settings come back.
    app.start_hunt();
    assert!(app.hunt.running.is_some() && app.s.settings.trigger.level == 3.8);
    let started = Instant::now();
    while app.hunt.running.is_some() {
        assert!(started.elapsed().as_secs() < 20, "the hunt did not end");
        pass(&mut app);
    }
    assert!(app.hunt.note.contains("Nothing triggered in 2 tries"), "{}", app.hunt.note);
    assert_eq!(app.s.settings.trigger, original.trigger);
    // Across the signal: the first level triggers, and the scope stops on the capture.
    app.s.hunt = crate::hunt::Setup { from: 1.0, to: 2.0, steps: 2, dwell: 5.0, passes: 1, ..Default::default() };
    app.start_hunt();
    let started = Instant::now();
    while app.hunt.running.is_some() {
        assert!(started.elapsed().as_secs() < 20, "nothing was caught");
        pass(&mut app);
    }
    assert!(app.hunt.note.starts_with("Caught at"), "{}", app.hunt.note);
    assert!(!app.s.settings.running);
    assert!(app.frame.as_ref().is_some_and(|f| f.triggered));
    app.close();
}

#[test]
fn charge_is_counted_from_captures_and_from_every_sample() {
    // 200 us/div: captures. 100 ms/div with the scrollback: every sample.
    for (tdiv, every_sample) in [(2e-4, false), (0.1, true)] {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.settings.time_per_div = tdiv;
        let mut app = OscApp::build(&ctx, s, None);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        app.core().send(Command::Scrollback(true));
        app.open.charge = true;
        pass(&mut app);
        app.start_count();
        let started = Instant::now();
        while app.core().charge().read().total().time < 1.5 {
            assert!(started.elapsed().as_secs() < 20, "nothing counted at {tdiv}");
            pass(&mut app);
        }
        app.core().send(ChargeCommand::SetZero);
        assert!(app.core().charge().read().zero().is_some());
        pass(&mut app);
        // Counting goes on with the window closed.
        app.open.charge = false;
        let before = app.core().charge().read().total().time;
        let started = Instant::now();
        while app.core().charge().read().total().time <= before {
            assert!(started.elapsed().as_secs() < 20);
            pass(&mut app);
        }
        app.stop_count();
        pass(&mut app);
        let count = app.core().charge().read();
        let total = count.total();
        assert!(!count.running && !count.is_empty() && total.watt_hours.is_some(), "{total:?}");
        assert_eq!(total.is_estimate(), !every_sample, "{total:?}");
        drop(count);
        assert!(!app.core().charge_on());
        app.close();
    }
}

#[test]
fn a_mask_test_counts_stops_and_shows_its_failures() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let pass = |app: &mut OscApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    while app.frame.is_none() {
        pass(&mut app);
    }
    app.open.mask = true;
    pass(&mut app);
    app.make_mask();
    app.core().send(MaskCommand::Running(true));
    let tested = |app: &OscApp| {
        let t = app.core().mask().read();
        (t.passed, t.failed)
    };
    let started = Instant::now();
    while tested(&app).0 < 3 {
        assert!(started.elapsed().as_secs() < 20, "{:?}", tested(&app));
        pass(&mut app);
    }
    assert_eq!(tested(&app).1, 0);
    // A zone across the high level of CH1: the next capture fails and stops it all.
    app.core().send(MaskCommand::StopOnFail(true));
    app.s.mask.channel = Chan::CH1;
    app.add_zone([1e-3, 0.0], [10.0, 2.0]);
    assert_eq!(app.core().mask().read().mask.zones[0].time, [0.0, 1e-3]);
    let started = Instant::now();
    while app.st().running {
        assert!(started.elapsed().as_secs() < 20);
        pass(&mut app);
    }
    for _ in 0..10 {
        pass(&mut app);
    }
    assert_eq!(tested(&app), (0, 1));
    let failures = app.failures();
    assert_eq!(failures.len(), 1);
    let failed = app.core().timeline().read().marks()[failures[0]].seq;
    assert_eq!(app.frame.as_ref().unwrap().seq, failed);
    assert_eq!(app.mark_place().unwrap().0, failures[0]);
    app.step_capture(-1);
    app.show_failure();
    pass(&mut app);
    assert_eq!(app.mark_place().unwrap().0, failures[0]);
    app.close();
}

/// Draw until something holds.
fn draw_until(app: &mut OscApp, ctx: &egui::Context, what: &str, holds: impl Fn(&OscApp) -> bool) {
    draw_within(app, ctx, 20, what, holds);
}

/// The same, for what takes many captures from a slower scope: a slow test machine may
/// need far longer than this one.
fn draw_within(app: &mut OscApp, ctx: &egui::Context, seconds: u64, what: &str, holds: impl Fn(&OscApp) -> bool) {
    let started = Instant::now();
    while !holds(app) {
        assert!(started.elapsed().as_secs() < seconds, "{what}");
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Nothing in the inspector may make it wider than it is: no value, trigger kind
/// or language.
#[test]
fn nothing_widens_the_inspector() {
    use crate::lang::Language;
    use crate::softtrig::{Kind, Lasts, Want};
    // The least width of the panel, less its margins.
    const ROOM: f32 = 320.0 - 16.0;
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    // The generator card open, with what widens it most.
    app.s.panel.generator_open = true;
    app.s.generator.signal = Signal { shape: Shape::Pulse, hz: 99_999.9, spike: 1.0, ..app.s.generator.signal };
    app.s.generator.both = true;
    app.save_preset("A signal with a rather long name, as names go".into());
    app.generator.got = Some(1.0);
    app.generator.note = "Switched off: ".to_string() + &"x".repeat(80);
    let widest = |app: &mut OscApp, what: &str| {
        let mut width = 0.0;
        for _ in 0..3 {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(ROOM, 1600.0));
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| width = app.inspector(ui).x);
            output.textures_delta.clear();
        }
        assert!(width <= ROOM + 0.5, "{what}: {width} points wide");
    };
    for language in [Language::English, Language::German, Language::French] {
        app.s.language = language;
        crate::lang::choose(language);
        // Values with long names, on both channels.
        for c in &mut app.s.settings.ch {
            (c.probe, c.volts_per_div, c.offset_div) = (1000.0, 0.1, -3.99);
        }
        app.s.settings.trigger.level = -123.456;
        app.s.settings.hpos = 1.0;
        for kind in [TrigKind::Edge, TrigKind::Pulse, TrigKind::Slope, TrigKind::Video] {
            app.s.settings.trigger.kind = kind;
            app.s.settings.trigger.second.kind = kind;
            for (soft, alternate) in [(false, false), (false, true), (true, false), (true, true)] {
                (app.soft.tab, app.s.settings.trigger.alternate) = (soft, alternate);
                widest(&mut app, &format!("{language:?} {kind:?} soft {soft} alternate {alternate}"));
            }
        }
        (app.soft.tab, app.s.settings.trigger.alternate) = (false, false);
        for filter in Filter::ALL {
            (app.s.settings.ch[0].filter, app.s.settings.ch[0].low_pass) = (filter, 12_345.0);
            (app.s.settings.ch[0].upper, app.s.settings.ch[1].on) = (1.2345e6, false);
            app.s.settings.acquire = Acquire::HighRes;
            app.s.settings.average = 128;
            {
                widest(&mut app, &format!("{language:?} {filter:?}"));
            }
        }
        app.s.settings.ch[1].on = true;
        app.soft.tab = true;
        app.soft.on = true;
        for kind in Kind::ALL {
            app.s.soft.kind = kind;
            (app.s.soft.pattern, app.s.soft.lasts) = ([Want::High, Want::High, Want::Any, Want::Any], Lasts::Longer);
            (app.s.soft.low, app.s.soft.high) = (-123.456, 123.456);
            app.s.soft.zones.clear();
            app.add_trigger_zone([-9.999e-3, 9.999e-3], [-123.456, 123.456]);
            widest(&mut app, &format!("{language:?} {kind:?}"));
        }
        app.s.soft.kind = Kind::Protocol;
        for protocol in Protocol::ALL {
            app.s.protocol = protocol;
            widest(&mut app, &format!("{language:?} {protocol:?}"));
        }
        app.s.protocol = Protocol::Uart;
        app.soft.on = false;
    }
    // The cards folded.
    for language in [Language::English, Language::German, Language::French] {
        app.s.language = language;
        crate::lang::choose(language);
        app.s.panel.rows_folded = [true; 2];
        widest(&mut app, &format!("{language:?} folded channels"));
        (app.s.panel.timebase_folded, app.s.panel.trigger_folded) = (true, true);
        for kind in [TrigKind::Edge, TrigKind::Pulse, TrigKind::Slope, TrigKind::Video] {
            app.s.settings.trigger.kind = kind;
            widest(&mut app, &format!("{language:?} folded {kind:?}"));
        }
        app.s.settings.trigger.kind = TrigKind::Edge;
        (app.s.panel.timebase_folded, app.s.panel.trigger_folded) = (false, false);
        app.s.panel.rows_folded = [false; 2];
        app.s.panel.rows_closed = [true; 2];
        widest(&mut app, &format!("{language:?} closed channels"));
        app.s.panel.rows_closed = [false; 2];
    }
    crate::lang::choose(Language::English);
    app.close();
}

/// The panel needs no scrolling in a window of 1360 by 820, which leaves it some
/// 770 points under the top bar (with a slope trigger, only to reach the generator).
#[test]
fn the_panel_fits_the_window() {
    use crate::lang::Language;
    const ROOM: egui::Vec2 = vec2(320.0, 770.0);
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    for language in [Language::English, Language::German, Language::French] {
        app.s.language = language;
        crate::lang::choose(language);
        for kind in [TrigKind::Edge, TrigKind::Pulse, TrigKind::Slope] {
            app.s.settings.trigger.kind = kind;
            let mut height = 0.0;
            for _ in 0..3 {
                let screen = Rect::from_min_size(Pos2::ZERO, ROOM);
                let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| height = app.inspector(ui).y);
                output.textures_delta.clear();
            }
            // The tallest trigger card pushes the generator's folded one off the end.
            let room = ROOM.y + if kind == TrigKind::Slope { 30.0 } else { 0.0 };
            assert!(height <= room, "{language:?} {kind:?}: {height} points high");
        }
    }
    crate::lang::choose(Language::English);
    app.close();
}

/// The arrow under either channel folds both cards of its row, and unfolds them.
#[test]
fn a_channel_cards_arrow_folds_both_of_them() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let mut ui = Clicker::new(ctx);
    ui.frame(&mut app, Vec::new());
    ui.frame(&mut app, Vec::new());
    assert!(!ui.at("Probe").is_empty());
    ui.click_nth(&mut app, "Show less of the channels", 1);
    ui.frame(&mut app, Vec::new());
    assert_eq!(app.s.panel.rows_folded, [true, false]);
    assert!(ui.at("Probe").is_empty());
    assert_eq!(ui.at("AC").len(), 2);
    ui.click_nth(&mut app, "Show more of the channels", 0);
    assert_eq!(app.s.panel.rows_folded, [false, false]);
    app.close();
}

/// The arrow in either channel card's head folds both cards of its row to one line.
#[test]
fn a_channel_cards_head_closes_both_of_them() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let mut ui = Clicker::new(ctx);
    ui.frame(&mut app, Vec::new());
    ui.frame(&mut app, Vec::new());
    ui.click_nth(&mut app, "CH2", 0);
    ui.frame(&mut app, Vec::new());
    assert_eq!(app.s.panel.rows_closed, [true, false]);
    assert!(ui.at("AC").is_empty());
    assert!(ui.at("Show less of the channels").is_empty());
    ui.click_nth(&mut app, "CH1", 0);
    ui.frame(&mut app, Vec::new());
    assert_eq!(app.s.panel.rows_closed, [false, false]);
    assert_eq!(ui.at("AC").len(), 2);
    app.close();
}

/// With four channels, CH1 and CH2 fold apart from CH3 and CH4.
#[test]
fn each_row_of_channel_cards_folds_on_its_own() {
    use ownoscope_instruments::clock::System;
    let fake = ownoscope_instruments::sds1104xe::fake::FakeScope::new(std::sync::Arc::new(System));
    let port = fake.serve("127.0.0.1", 0).unwrap();
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{port}")).unwrap();
    let mut app = OscApp::build(&ctx, s, None);
    draw_within(&mut app, &ctx, 180, "a capture", |a| a.frame.is_some());
    let mut ui = Clicker::new(ctx);
    ui.frame(&mut app, Vec::new());
    ui.frame(&mut app, Vec::new());
    ui.click_nth(&mut app, "CH3", 0);
    ui.frame(&mut app, Vec::new());
    assert_eq!(app.s.panel.rows_closed, [false, true]);
    ui.click_nth(&mut app, "Show less of the channels", 0);
    ui.frame(&mut app, Vec::new());
    assert_eq!(app.s.panel.rows_folded, [true, false]);
    app.close();
}

/// The tabs of the Trigger card set the scope's trigger; the software one leaves
/// it as it was.
#[test]
fn the_trigger_tabs_set_the_trigger() {
    use controls::TriggerTab;
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.s.settings.trigger.external = true;
    app.choose_trigger_tab(TriggerTab::Alternate);
    assert!(app.st().trigger.alternate && !app.st().trigger.external);
    let before = app.st().trigger;
    app.choose_trigger_tab(TriggerTab::Software);
    assert_eq!(app.trigger_tab(), TriggerTab::Software);
    assert_eq!(app.st().trigger, before);
    app.choose_trigger_tab(TriggerTab::Regular);
    assert!(!app.st().trigger.alternate);
    assert_eq!(app.trigger_tab(), TriggerTab::Regular);
    // Alternate set from outside (a setup, a remote command) shows its tab.
    app.s.settings.trigger.alternate = true;
    assert_eq!(app.trigger_tab(), TriggerTab::Alternate);
    app.close();
}

/// The window as a screen reader sees it, to click its controls by their words.
struct Clicker {
    ctx: egui::Context,
    /// The words of everything on screen and where it is.
    seen: Vec<(String, Rect)>,
}

impl Clicker {
    fn new(ctx: egui::Context) -> Self {
        ctx.enable_accesskit();
        Clicker { ctx, seen: Vec::new() }
    }

    fn frame(&mut self, app: &mut OscApp, events: Vec<egui::Event>) {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 1200.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let mut output = self.ctx.run_ui(input, |ui| app.draw(ui));
        output.textures_delta.clear();
        if let Some(tree) = output.platform_output.accesskit_update {
            self.seen = tree
                .nodes
                .iter()
                .filter_map(|(_, node)| {
                    let words = node.label().filter(|l| !l.is_empty()).or_else(|| node.value())?.to_string();
                    let b = node.bounds()?;
                    let rect = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
                    Some((words, rect))
                })
                .collect();
        }
    }

    fn at(&self, words: &str) -> Vec<Rect> {
        let mut found: Vec<Rect> = self.seen.iter().filter(|s| s.0 == words).map(|s| s.1).collect();
        found.sort_by(|a, b| (a.top(), a.left()).partial_cmp(&(b.top(), b.left())).unwrap());
        found
    }

    /// Click the `n`th thing from the top that says `words`.
    fn click_nth(&mut self, app: &mut OscApp, words: &str, n: usize) {
        let found = self.at(words);
        let Some(rect) = found.get(n) else {
            panic!("no {words:?} number {n} among {:?}", self.seen.iter().map(|s| &s.0).collect::<Vec<_>>())
        };
        self.click_at(app, rect.center());
    }

    fn click_at(&mut self, app: &mut OscApp, at: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.frame(app, vec![egui::Event::PointerMoved(at), button(true), button(false)]);
        for _ in 0..3 {
            self.frame(app, Vec::new());
        }
    }

    /// Click the lowest in the inspector that says `words`.
    fn click_lowest(&mut self, app: &mut OscApp, words: &str) {
        let n = self.at(words).iter().rposition(|r| r.center().x > 1000.0);
        self.click_nth(app, words, n.unwrap_or(0));
    }

    /// Click the one in the inspector, right of the screen.
    fn click(&mut self, app: &mut OscApp, words: &str) {
        let n = self.at(words).iter().position(|r| r.center().x > 1000.0);
        self.click_nth(app, words, n.unwrap_or(0));
    }
}

/// What a scope has not got is greyed, or not there at all; and one that is too slow
/// for it has auto range switched off.
#[test]
fn controls_go_by_what_the_scope_has() {
    use ownoscope_instruments::mock_scpi::server;
    let options = server::Options { delay: std::time::Duration::from_millis(80), ..Default::default() };
    let mock = server::MockScpiScope::start(options).unwrap();
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{}", mock.tcp)).unwrap();
    (s.parts.inspector, s.auto_range) = (true, [true, true, false, false]);
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let mut ui = Clicker::new(ctx.clone());
    for _ in 0..3 {
        ui.frame(&mut app, Vec::new());
    }
    // The mock has pulses, an external input called just that, and no more.
    for word in ["GND", "Slope", "Video", "Alternate", "Pulse", "Ext"] {
        ui.click_lowest(&mut app, word);
    }
    let st = *app.st();
    assert_eq!((st.ch[0].coupling, st.ch[1].coupling), (Coupling::DC, Coupling::DC));
    assert_eq!((st.trigger.kind, st.trigger.alternate, st.trigger.external), (TrigKind::Pulse, false, true));
    assert!(ui.at("Ext/Multi").is_empty());
    ui.click_nth(&mut app, "More settings", 2);
    assert!(!ui.at("Holdoff").is_empty() && ui.at("Multi port").is_empty());
    ui.click_nth(&mut app, "Timebase", 0);
    ui.click_nth(&mut app, "Tools\u{e136}", 0);
    assert!(!ui.at("Self-test").is_empty() && ui.at("Calibration").is_empty());
    draw_until(&mut app, &ctx, "auto range off", |a| a.s.auto_range == [false; MAX_CHANNELS]);
    assert!(app.message.as_ref().is_some_and(|m| m.contains("captures a second")), "{:?}", app.message);
    app.close();
}

#[test]
fn the_windows_of_cursors_and_decoding_stay_open_until_closed() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    for _ in 0..4 {
        ui.frame(&mut app, Vec::new());
    }
    ui.click_nth(&mut app, "Math & cursors", 0);
    ui.click_nth(&mut app, "Serial decode", 0);
    assert!(app.open.math && app.open.decode);
    assert!(!ui.at("Math trace").is_empty() && !ui.at("Decode").is_empty());
    // A click on the graph away from them closes neither.
    ui.click_at(&mut app, pos2(900.0, 400.0));
    assert!(app.open.math && app.open.decode);
    ui.click_nth(&mut app, "Close", 0);
    ui.click_nth(&mut app, "Close", 0);
    assert!(!app.open.math && !app.open.decode);
    app.close();
}

/// With Decode switched off the button must still lead to the decoder's settings.
#[test]
fn decode_settings_opens_them_and_switches_decode_on() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.parts.inspector = true;
    let mut app = OscApp::build(&ctx, s, None);
    app.choose_trigger_tab(controls::TriggerTab::Software);
    app.soft.on = true;
    app.s.soft.kind = crate::softtrig::Kind::Protocol;
    let mut ui = Clicker::new(ctx);
    for _ in 0..4 {
        ui.frame(&mut app, Vec::new());
    }
    assert!(!app.s.decode_on && !app.open.decode);
    ui.click(&mut app, "Decode settings");
    assert!(app.s.decode_on && app.open.decode);
    assert!(!ui.at("Show logic trace").is_empty());
    app.close();
}

#[test]
fn the_arrow_on_its_edge_hides_and_shows_the_panel() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    for _ in 0..4 {
        ui.frame(&mut app, Vec::new());
    }
    ui.click_nth(&mut app, "Hide the settings panel", 0);
    assert!(!app.s.parts.inspector);
    assert!(ui.at("Timebase").is_empty());
    ui.click_nth(&mut app, "Show the settings panel", 0);
    assert!(app.s.parts.inspector);
    assert!(!ui.at("Timebase").is_empty());
    app.close();
}

#[test]
fn the_screens_settings_open_from_its_corner() {
    let ctx = egui::Context::default();
    let mut s = Saved { cursor_mode: CursorMode::Time, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    for _ in 0..4 {
        ui.frame(&mut app, Vec::new());
    }
    assert!(ui.at("Persistence").is_empty());
    let button = ui.at("Screen settings")[0];
    // A drag from the button takes hold of nothing on the screen.
    let before = (app.s.settings.hpos, app.s.zoom, app.s.cursor_t);
    let held = |at: Pos2, pressed| {
        let button = egui::PointerButton::Primary;
        vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() },
        ]
    };
    let to = button.center() + vec2(300.0, 200.0);
    ui.frame(&mut app, held(button.center(), true));
    ui.frame(&mut app, vec![egui::Event::PointerMoved(button.center() + vec2(100.0, 60.0))]);
    ui.frame(&mut app, vec![egui::Event::PointerMoved(to)]);
    assert!(app.drag.is_none());
    ui.frame(&mut app, held(to, false));
    assert_eq!((app.s.settings.hpos, app.s.zoom, app.s.cursor_t), before);

    ui.click_at(&mut app, button.center());
    assert!(!ui.at("Persistence").is_empty());
    // Four choices no longer fit side by side: the list opens first.
    ui.click_nth(&mut app, "Sin(x)/x", 0);
    ui.click_nth(&mut app, "Dots", 0);
    assert_eq!(app.s.traces, display::TraceStyle::Dots);
    // Settings alone has the switch for a dark screen in a light window.
    assert!(ui.at("Keep the scope screen dark when light").is_empty());
    // The button closes it again.
    ui.click_at(&mut app, button.center());
    assert!(ui.at("Persistence").is_empty());
    app.close();
}

/// The scrollback is set from its corner icon, also while there is no strip: with
/// nothing kept, and from the Tools menu while it is hidden.
#[test]
fn the_scrollbacks_settings_open_from_the_strip_and_the_tools_menu() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.keep_captures = false;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    let settle = |ui: &mut Clicker, app: &mut OscApp| {
        for _ in 0..4 {
            ui.frame(app, Vec::new());
        }
    };
    settle(&mut ui, &mut app);
    assert!(!ui.at("Scrollback off").is_empty());
    let icon = ui.at("Scrollback settings")[0].center();
    ui.click_at(&mut app, icon);
    ui.click_nth(&mut app, "Captures only", 0);
    assert!(app.s.keep_captures && !app.s.scrollback);
    ui.click_at(&mut app, icon);
    app.s.parts.strip = false;
    settle(&mut ui, &mut app);
    assert!(ui.at("Scrollback settings").is_empty());
    // The menu's button has an arrow after its name.
    let tools = ui.seen.iter().find(|s| s.0.starts_with("Tools")).map(|s| s.1).unwrap();
    ui.click_at(&mut app, tools.center());
    ui.click_nth(&mut app, "Scrollback settings", 0);
    settle(&mut ui, &mut app);
    assert!(app.s.parts.strip);
    assert!(!ui.at("Everything").is_empty(), "its popup is open");
    app.close();
}

/// One look for the panels under the top bar: the graphs and the scrollback's strip
/// have the same left and right edges, and all but the scope's screen close with
/// an × in their corner.
#[test]
fn the_panels_line_up_and_close_from_their_corners() {
    let ctx = egui::Context::default();
    let mut s = Saved { fft: true, zoom: true, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
    settle(&mut ui, &mut app);

    // The icon of each graph is as far from the left as the others.
    let icons = ["Screen settings", "Zoom settings", "Spectrum settings"].map(|w| ui.at(w)[0]);
    assert!(icons.iter().all(|i| (i.left() - icons[0].left()).abs() < 0.1), "{icons:?}");
    // Every × is in one column on the graphs, and one on the cards.
    let at = |ui: &Clicker, name: &str| ui.at(&format!("Close the {name}"))[0];
    let graphs = [at(&ui, "zoom window"), at(&ui, "spectrum")];
    assert!((graphs[0].right() - graphs[1].right()).abs() < 0.1, "{graphs:?}");

    for name in ["zoom window", "spectrum", "measurements", "scrollback"] {
        let close = at(&ui, name);
        ui.click_at(&mut app, close.center());
        settle(&mut ui, &mut app);
    }
    assert!(!app.s.zoom && !app.s.fft && !app.s.parts.measurements && !app.s.parts.strip);
    assert!(ui.at("Scrollback settings").is_empty() && ui.at("Measurement settings").is_empty());
    app.close();
}

/// The readout at the pointer is switched in the screen's popup, not in the
/// settings.
#[test]
fn the_pointer_readout_is_switched_in_the_screens_popup() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    (app.open.settings, app.prefs.section) = (true, theme::Section::Appearance);
    settle(&mut ui, &mut app);
    assert!(!ui.at("Tool icons").is_empty() && ui.at("Readout at the pointer").is_empty());
    app.open.settings = false;
    app.open_popup = Some(corner::Corner::Screen);
    settle(&mut ui, &mut app);
    ui.click_nth(&mut app, "Readout at the pointer", 0);
    assert!(!app.s.parts.pointer);
    app.close();
}

/// The settings' tab of the rail: entries come off it, go back on it, move with
/// the arrows and by dragging, and the first rail comes back.
#[test]
fn the_rail_is_put_together_in_the_settings() {
    let ctx = egui::Context::default();
    let mut s = Saved { rail: ["spectrum", "xy", "zoom"].map(String::from).to_vec(), ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    (app.open.settings, app.prefs.appearance_tab) = (true, theme::AppearanceTab::Rail);
    settle(&mut ui, &mut app);
    ui.click_nth(&mut app, "Remove", 0);
    assert_eq!(app.s.rail, ["xy", "zoom"]);
    ui.click_nth(&mut app, "Add Separator", 0);
    ui.click_nth(&mut app, "Add Spectrum (FFT)", 0);
    assert_eq!(app.s.rail, ["xy", "zoom", "-", "spectrum"]);
    ui.click_nth(&mut app, "Move up", 3);
    assert_eq!(app.s.rail, ["xy", "zoom", "spectrum", "-"]);
    // The rows of the list, not the rail's own tiles, are right of the rail.
    let row = |ui: &Clicker, words: &str| ui.at(words).into_iter().find(|r| r.center().x > 100.0).unwrap();
    let (from, to) = (row(&ui, "XY plot").center(), row(&ui, "Separator").center() + vec2(0.0, 6.0));
    drag_over(&mut ui, &mut app, from, to);
    settle(&mut ui, &mut app);
    assert_eq!(app.s.rail, ["zoom", "spectrum", "-", "xy"]);
    ui.click_nth(&mut app, "Standard rail", 0);
    assert_eq!(app.s.rail, shortcuts::standard_rail());
    app.close();
}

/// A button held down at one place, moved over the others and let go.
fn drag_over(ui: &mut Clicker, app: &mut OscApp, from: Pos2, to: Pos2) {
    let held = |at: Pos2, pressed| {
        let button = egui::PointerButton::Primary;
        vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() },
        ]
    };
    ui.frame(app, held(from, true));
    ui.frame(app, vec![egui::Event::PointerMoved(from.lerp(to, 0.4))]);
    ui.frame(app, vec![egui::Event::PointerMoved(to)]);
    assert!(app.drag.is_none() || app.drag == Some(Drag::Spectrum(0.0)) && from != to);
    ui.frame(app, held(to, false));
}

fn settle(ui: &mut Clicker, app: &mut OscApp) {
    for _ in 0..4 {
        ui.frame(app, Vec::new());
    }
}

/// A box of text is dragged elsewhere without moving the cursor under it, and a
/// double click puts it back; the scope screen's cursors also move in the zoom
/// window.
#[test]
fn boxes_of_text_move_and_cursors_move_in_the_zoom_window_too() {
    let ctx = egui::Context::default();
    let mut s = Saved { zoom: true, cursor_mode: CursorMode::Time, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
    settle(&mut ui, &mut app);
    let find = |ui: &Clicker, start: &str| ui.seen.iter().find(|s| s.0.starts_with(start)).map(|s| s.1).unwrap();

    // A time cursor under the box of the cursors' figures.
    let home = find(&ui, "ΔT ");
    let st = *app.st();
    app.s.cursor_t = [st.t_left(), st.t_right()];
    let cursors = app.s.cursor_t;
    let to = home.center() - vec2(200.0, 100.0);
    drag_over(&mut ui, &mut app, home.center(), to);
    settle(&mut ui, &mut app);
    assert!(app.s.text_at.get("screen/cursor-t").is_some());
    assert_eq!((app.s.cursor_t, app.s.zoom), (cursors, true));
    let moved = find(&ui, "ΔT ");
    assert!((moved.center() - to).length() < 2.0, "{moved:?} {to:?}");

    // Far enough apart in time not to be a third click.
    for _ in 0..40 {
        ui.frame(&mut app, Vec::new());
    }
    ui.click_at(&mut app, moved.center());
    ui.click_at(&mut app, moved.center());
    settle(&mut ui, &mut app);
    assert_eq!(app.s.text_at.get("screen/cursor-t"), None);
    assert_eq!(find(&ui, "ΔT "), home);

    // The first cursor, taken in the zoom window.
    let (from, until) = app.zoom_range();
    app.s.cursor_t = [(from + until) / 2.0, until + 1.0];
    settle(&mut ui, &mut app);
    let title = find(&ui, "ZOOM ");
    let icon = find(&ui, "Zoom settings");
    // The grid starts left of the icon and ends right of the ×.
    let close = find(&ui, "Close the zoom window");
    let middle = (icon.left() - 28.0 + close.right() + 8.0) / 2.0;
    let at = pos2(middle, title.bottom() + 60.0);
    let to = at + vec2(100.0, 0.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    ui.frame(&mut app, vec![egui::Event::PointerMoved(at), button(at, true)]);
    ui.frame(&mut app, vec![egui::Event::PointerMoved(to)]);
    assert_eq!(app.drag, Some(Drag::CursorT(0)));
    ui.frame(&mut app, vec![button(to, false)]);
    assert_eq!(app.drag, None);
    assert!(app.s.cursor_t[0] > (from + until) / 2.0, "{:?}", app.s.cursor_t);
    assert_eq!(app.zoom_range(), (from, until), "the window was not moved along");
    app.close();
}

/// The wheel over the spectrum narrows and widens the span about the pointer, and a drag
/// moves it, on the linear and the logarithmic axis; the popup shows the span.
#[test]
fn the_wheel_zooms_the_spectrum_and_a_drag_moves_it() {
    let ctx = egui::Context::default();
    let mut s = Saved { fft: true, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
    settle(&mut ui, &mut app);
    let icon = ui.at("Spectrum settings")[0].center();
    // The icon is at the plot's top left corner.
    let over = icon + vec2(400.0, 150.0);
    let wheel = |away: bool| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, if away { 2.0 } else { -2.0 }),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    };
    for log in [false, true] {
        (app.s.fft_log, app.s.fft_from, app.s.fft_width) = (log, 0.0, 0.0);
        ui.frame(&mut app, vec![egui::Event::PointerMoved(over)]);
        ui.frame(&mut app, vec![wheel(true)]);
        let (from, width) = (app.s.fft_from, app.s.fft_width);
        assert!(width > 0.0 && from + width <= app.spectrum().unwrap().0.max_hz() + 1.0, "log {log}: {from} {width}");
        // The bar came with the first turn: a frame for the pointer to find the new layout.
        ui.frame(&mut app, vec![egui::Event::PointerMoved(over)]);
        ui.frame(&mut app, vec![wheel(true)]);
        assert!(app.s.fft_width < width, "log {log}: closer still");
        // The other way, far enough to show it all again.
        for _ in 0..12 {
            ui.frame(&mut app, vec![wheel(false)]);
        }
        let all = app.spectrum().unwrap().0.max_hz();
        assert!((app.s.fft_from, app.s.fft_width) == (0.0, all), "log {log}: {} {}", app.s.fft_from, app.s.fft_width);
        // Zoomed in, a drag to the right moves the view towards lower frequencies.
        for _ in 0..4 {
            ui.frame(&mut app, vec![wheel(true)]);
        }
        // The bar under it takes the view along the band: a click at its end goes there.
        ui.frame(&mut app, Vec::new());
        let bar = ui.at("Part of the band shown")[0];
        let end = pos2(bar.right() - 2.0, bar.center().y);
        let press = |pressed| egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        ui.frame(&mut app, vec![egui::Event::PointerMoved(end), press(true)]);
        ui.frame(&mut app, vec![press(false)]);
        let all = app.spectrum().unwrap().0.max_hz();
        assert!(app.s.fft_from + app.s.fft_width > 0.8 * all, "log {log}: bar {} {}", app.s.fft_from, app.s.fft_width);
        ui.frame(&mut app, vec![egui::Event::PointerMoved(over)]);
        let moved = (app.s.fft_from, app.s.fft_width);
        let button = |pressed| egui::Event::PointerButton {
            pos: over,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        ui.frame(&mut app, vec![button(true)]);
        ui.frame(&mut app, vec![egui::Event::PointerMoved(over + vec2(20.0, 0.0))]);
        ui.frame(&mut app, vec![egui::Event::PointerMoved(over + vec2(40.0, 0.0))]);
        ui.frame(&mut app, vec![button(false)]);
        assert!(app.s.fft_from < moved.0 || moved.0 == 0.0, "log {log}: {moved:?} to {} ", app.s.fft_from);
    }
    app.close();
}

#[test]
fn the_spectrum_and_the_zoom_window_are_set_from_their_corners() {
    let ctx = egui::Context::default();
    let mut s = Saved { fft: true, zoom: true, fft_span: 3, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
    settle(&mut ui, &mut app);

    // A click or a drag on an icon leaves what is under it alone.
    let spectrum = ui.at("Spectrum settings")[0].center();
    let zoom = ui.at("Zoom settings")[0].center();
    app.s.fft_from = 1000.0;
    let before = (app.s.fft_from, app.s.fft_marker, app.zoomed());
    for icon in [spectrum, zoom] {
        drag_over(&mut ui, &mut app, icon, icon + vec2(200.0, 0.0));
    }
    assert_eq!((app.s.fft_from, app.s.fft_marker, app.zoomed()), before);

    assert!(ui.at("Linear").is_empty());
    ui.click_at(&mut app, spectrum);
    assert_eq!(app.s.fft_marker, None);
    ui.click_nth(&mut app, "Linear", 0);
    assert!(app.s.fft_linear);
    ui.click_nth(&mut app, "CH2", ui.at("CH2").iter().position(|r| r.center().x < 600.0).unwrap_or(0));
    ui.click_nth(&mut app, "Peak", 0);
    assert!(app.s.fft_marker.is_some(), "the marker");
    ui.click_nth(&mut app, "Δ", 0);
    assert_eq!(app.s.fft_reference, app.s.fft_marker);
    ui.click_nth(&mut app, "Δ", 0);
    assert_eq!(app.s.fft_reference, None);
    // The held spectrum starts again with another channel, wherever it is chosen.
    app.s.fft_mode = spectrum::TraceMode::PeakHold;
    draw_until(&mut app, &ui.ctx.clone(), "some held", |a| a.spectrum_state.hold.count >= 3);
    app.s.settings.running = false;
    settle(&mut ui, &mut app);
    app.s.fft_source = 1 - app.s.fft_source;
    settle(&mut ui, &mut app);
    assert!(app.spectrum_state.hold.count <= 1, "{}", app.spectrum_state.hold.count);
    app.s.settings.running = true;
    ui.click_nth(&mut app, "Phase of each frequency", 0);
    assert!(app.s.fft_phase);
    // The view closing takes the popup with it.
    app.s.fft = false;
    settle(&mut ui, &mut app);
    app.s.fft = true;
    settle(&mut ui, &mut app);
    assert!(ui.at("Linear").is_empty());

    let zoom = ui.at("Zoom settings")[0].center();
    (app.s.zoom_height, app.s.zoom_middle) = (4.0, 1.0);
    ui.click_at(&mut app, zoom);
    ui.click_nth(&mut app, "Whole height", 0);
    assert_eq!((app.s.zoom_height, app.s.zoom_middle), (1.0, 0.0));
    ui.click_at(&mut app, zoom);
    assert!(ui.at("Whole height").is_empty());
    app.close();
}

#[test]
fn the_xy_view_and_the_references_are_set_from_their_corners() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
    settle(&mut ui, &mut app);

    let icon = ui.at("Reference traces")[0].center();
    drag_over(&mut ui, &mut app, icon, icon + vec2(300.0, 200.0));
    assert!(!app.s.zoom);
    ui.click_at(&mut app, icon);
    ui.click_nth(&mut app, "Keep screen", 0);
    assert_eq!(app.references.len(), 1);
    // Typing a name leaves the popup open.
    ui.click_nth(&mut app, "Ref 1", 0);
    ui.frame(&mut app, vec![egui::Event::Text(" old".into())]);
    settle(&mut ui, &mut app);
    assert!(app.references[0].name.contains("old"), "{}", app.references[0].name);
    assert!(!ui.at("Keep screen").is_empty());
    ui.click_at(&mut app, icon);
    assert!(ui.at("Keep screen").is_empty());

    app.s.xy = true;
    settle(&mut ui, &mut app);
    let icon = ui.at("XY settings")[0].center();
    ui.click_at(&mut app, icon);
    ui.click_nth(&mut app, "Phosphor screen", 0);
    assert!(app.s.xy_phosphor);
    assert!(!ui.at("Afterglow").is_empty());
    // Its traces are its own: the screen's stay.
    ui.click_nth(&mut app, "Dots", 0);
    assert!(app.xy_look().samples_only);
    assert_eq!(app.s.traces, display::TraceStyle::Sinc);
    app.close();
}

/// No popup of settings is wider than it is meant to be, in any language.
#[test]
fn nothing_widens_the_popups() {
    use crate::lang::Language;
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let frame = app.frame.clone().unwrap();
    for _ in 0..references::MAX {
        app.add_reference(Some("a rather long name of a reference".into()), frame.clone());
    }
    // Everything that can be filled out.
    (app.s.fft_span, app.s.fft_ref, app.s.fft_marker) = (3, Some(-123.0), Some(12_345.0));
    (app.s.fft_mode, app.s.fft_channel.on, app.s.fft_cursors) = (spectrum::TraceMode::PeakHold, true, true);
    (app.s.zoom_height, app.s.persist) = (12.5, crate::persistence::Persist::Infinite);
    (app.s.cursor_mode, app.s.math) = (CursorMode::Volts, MathOp::Formula(app.s.formula));
    app.s.decode_on = true;
    for language in Language::ALL {
        app.s.language = language;
        crate::lang::choose(language);
        for protocol in Protocol::ALL {
            app.s.protocol = protocol;
            let mut width = 0.0;
            for _ in 0..3 {
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 2000.0));
                let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(corner::WIDTH);
                        app.corner_body(ui, corner::Corner::Decode);
                        width = ui.min_rect().width();
                    });
                });
                output.textures_delta.clear();
            }
            assert!(width <= corner::WIDTH + 0.5, "{language:?} {protocol:?}: {width} points wide");
        }
        for which in corner::Corner::ALL {
            for on in [false, true] {
                (app.s.dpo, app.s.xy_phosphor, app.s.fft_linear) = (on, on, on);
                app.spectrogram.within = on;
                // Bode's popup with the most rows: a sweep, a second level among them.
                app.s.bode.source = if on { bode_window::Source::Sweep } else { bode_window::Source::Captures };
                app.s.bode.sine = on;
                app.s.bode.bands = vec![crate::stimulus::Band { from: 1000.0, level: 1.0 }];
                let mut width = 0.0;
                for _ in 0..3 {
                    let screen = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 2000.0));
                    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                    let mut output = ctx.run_ui(input, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(corner::WIDTH);
                            app.corner_body(ui, which);
                            width = ui.min_rect().width();
                        });
                    });
                    output.textures_delta.clear();
                }
                assert!(width <= corner::WIDTH + 0.5, "{language:?} {which:?} {on}: {width} points wide");
            }
        }
    }
    crate::lang::choose(Language::English);
    app.close();
}

/// Every source, type, mode and edge of the Trigger card by clicking them, its
/// three tabs, and the menus with their drop-downs.
#[test]
fn the_trigger_card_and_the_menus_work_by_clicking() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut ui = Clicker::new(ctx);
    for _ in 0..4 {
        ui.frame(&mut app, Vec::new());
    }
    let sources = ["CH1", "CH2", "Ext/Multi"];
    let modes = [("Auto", TrigMode::Auto), ("Normal", TrigMode::Normal), ("Single", TrigMode::Single)];
    let edges = [("↑ Rising", Slope::Rising), ("↓ Falling", Slope::Falling)];
    for (i, source) in sources.iter().enumerate() {
        // The cards' titles say CH1 too: the segment is the lowest.
        ui.click_lowest(&mut app, source);
        let t = app.st().trigger;
        assert_eq!((t.external, t.source), (i == 2, if i == 2 { t.source } else { Chan::of(i) }), "{source}");
        for (word, mode) in modes {
            // "Auto" is also on the channel cards; "Single" in the top bar.
            ui.click_lowest(&mut app, word);
            assert_eq!(app.st().trigger.mode, mode, "{source} {word}");
            for (word, edge) in edges {
                ui.click(&mut app, word);
                assert_eq!(app.st().trigger.slope, edge, "{source} {mode:?} {word}");
            }
        }
    }
    ui.click_lowest(&mut app, "CH1");
    // The types are in the pane, over the edges.
    for (word, kind) in
        [("Pulse", TrigKind::Pulse), ("Slope", TrigKind::Slope), ("Video", TrigKind::Video), ("Edge", TrigKind::Edge)]
    {
        ui.click_lowest(&mut app, word);
        assert_eq!(app.st().trigger.kind, kind, "{word}");
    }
    // Behind the dots, the lowest of the three: the rest. A click beside it closes it.
    ui.click_nth(&mut app, "More settings", 2);
    assert!(!ui.at("Keep on the signal").is_empty());
    ui.click_nth(&mut app, "Timebase", 0);
    assert!(ui.at("Keep on the signal").is_empty());

    ui.click(&mut app, "Alternate");
    assert!(app.st().trigger.alternate);
    // Two columns: CH1's choices left of CH2's. The type is a drop-down.
    let side_by_side = |ui: &Clicker, word: &str, c: usize| {
        let mut found = ui.at(word);
        found.retain(|r| r.center().x > 1000.0);
        found.sort_by(|a, b| a.left().total_cmp(&b.left()));
        found[c * found.len() / 2].center()
    };
    for c in 0..2 {
        for (word, kind) in [("Pulse", TrigKind::Pulse), ("Slope", TrigKind::Slope), ("Edge", TrigKind::Edge)] {
            let now = app.st().triggering_on(c).trigger.kind;
            let shown = match now {
                TrigKind::Pulse => "Pulse",
                TrigKind::Slope => "Slope",
                _ => "Edge",
            };
            // The drop-down is the first of its word in its column.
            let mut found = ui.at(shown);
            found.retain(|r| r.center().x > 1000.0);
            found.sort_by(|a, b| (a.top(), a.left()).partial_cmp(&(b.top(), b.left())).unwrap());
            let middle = side_by_side(&ui, "Holdoff", 1).x - 20.0;
            found.retain(|r| (r.center().x > middle) == (c == 1));
            let before = ui.at(word);
            ui.click_at(&mut app, found[0].center());
            // The entry of the open list: the word that was not there before.
            let entry = ui.at(word).into_iter().find(|r| !before.contains(r)).expect("the list is open");
            ui.click_at(&mut app, entry.center());
            assert_eq!(app.st().triggering_on(c).trigger.kind, kind, "CH{} {word}", c + 1);
        }
        for (word, edge) in [("↓ Falling", Slope::Falling), ("↑ Rising", Slope::Rising)] {
            let at = side_by_side(&ui, word, c);
            ui.click_at(&mut app, at);
            assert_eq!(app.st().triggering_on(c).trigger.slope, edge, "CH{} {word}", c + 1);
        }
    }
    ui.click(&mut app, "Software");
    assert!(app.st().trigger.alternate, "the scope's trigger is left as it was");
    assert!(!ui.at("Look for").is_empty());
    ui.click(&mut app, "Regular");
    assert!(!app.st().trigger.alternate);

    // A channel's menu holds the rare settings; the filter is on the card.
    let filters = ui.at("Filter").len();
    assert!(filters >= 2);
    assert!(ui.at("Correction").is_empty());
    ui.click_nth(&mut app, "More settings", 0);
    assert!(!ui.at("Correction").is_empty());
    assert_eq!(ui.at("Filter").len(), filters, "the menu has no filter of its own");
    app.close();
}

#[test]
fn the_software_trigger_keeps_only_what_matches() {
    use crate::softtrig::Kind;
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    app.soft.tab = true;
    // The demo signal has no runt between these: nothing is kept.
    (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Runt, 50.0, 60.0);
    app.soft.on = true;
    draw_until(&mut app, &ctx, "captures looked at", |a| a.core().soft_trigger().read().looked > 5);
    assert_eq!(app.core().soft_trigger().read().kept, 0);
    let shown = app.frame.as_ref().unwrap().seq;
    // Its edges pass through a band around 1.5 V: every capture is kept.
    (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Window, 1.0, 2.0);
    draw_until(&mut app, &ctx, "captures kept", |a| a.frame.as_ref().is_some_and(|f| f.seq > shown + 20));
    assert!(!app.soft_spans().is_empty());
    // Every kind draws.
    for kind in Kind::ALL {
        app.s.soft.kind = kind;
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    }
    (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Window, 1.0, 2.0);
    // The demo signal's serial line says "O" now and then.
    (app.s.soft.kind, app.s.soft.value) = (Kind::Protocol, 0x1FF);
    for protocol in Protocol::ALL {
        app.s.protocol = protocol;
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    }
    app.s.protocol = Protocol::Uart;
    // A zone drawn above the signal: staying clear of it keeps everything.
    app.s.soft.kind = Kind::Zone;
    app.soft.zone_pass = false;
    app.add_trigger_zone([1e-3, 0.0], [60.0, 50.0]);
    assert_eq!(app.s.soft.zones[0].area.time, [0.0, 1e-3]);
    let shown = app.frame.as_ref().unwrap().seq;
    draw_until(&mut app, &ctx, "captures clear of the zone", |a| a.frame.as_ref().is_some_and(|f| f.seq > shown + 20));
    (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Window, 1.0, 2.0);
    // Single stops on a match.
    app.single();
    draw_until(&mut app, &ctx, "the single shot", |a| !a.st().running);
    assert!(!app.soft_spans().is_empty());
    app.soft.on = false;
    app.toggle_run();
    draw_until(&mut app, &ctx, "the trigger off", |a| a.core().soft_trigger().read().condition.is_none());
    app.close();
}

#[test]
fn ranges_and_level_follow_the_running_signal() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    // CH1 far too coarse, and the level above the signal.
    s.settings.ch[0].volts_per_div = 5.0;
    s.settings.trigger.level = 20.0;
    (s.auto_range, s.auto_level) = ([true, false, false, false], true);
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a finer range and a level on the signal", |a| {
        a.st().ch[0].volts_per_div < 5.0 && a.st().trigger.level < 5.0
    });
    assert_eq!(app.st().range(1), Settings::default().range(1));
    app.close();
}

/// What was set for one scope becomes the nearest another has, without that counting
/// as a change by hand, and a file's view stays what the file says.
#[test]
fn another_scope_brings_its_own_lists() {
    use ownoscope_instruments::mock_scpi::{self, server};
    let mock = server::MockScpiScope::start(server::Options::default()).unwrap();
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{}", mock.tcp)).unwrap();
    s.settings.time_per_div = 5.0;
    (s.settings.ch[0].volts_per_div, s.settings.ch[0].coupling) = (0.005, Coupling::GND);
    (s.settings.trigger.kind, s.settings.acquire) = (TrigKind::Slope, Acquire::Peak);
    s.auto_range = [true, false, false, false];
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let st = *app.st();
    assert_eq!(st.limits.volts(), mock_scpi::capabilities().volts_per_div);
    assert_eq!((st.time_per_div, st.ch[0].coupling), (0.1, Coupling::DC));
    assert_eq!((st.trigger.kind, st.acquire), (TrigKind::Edge, Acquire::Sample));
    assert_eq!(app.core().settings().tdiv(), 0.1);
    assert!(app.s.auto_range[0]);
    // A capture of another scope, at what this one has not got.
    let mut f = (**app.frame.as_ref().unwrap()).clone();
    f.settings = Settings { time_per_div: 20.0, ..f.settings };
    let capture = export::from_csv(&export::to_csv(&f, &f.settings), st).unwrap();
    app.show_capture(capture, std::path::Path::new("other.csv"));
    for _ in 0..3 {
        ctx.run_ui(Default::default(), |ui| app.draw(ui)).textures_delta.clear();
    }
    assert_eq!((app.st().tdiv(), app.core().settings().tdiv()), (20.0, 20.0));
    app.toggle_run();
    assert_eq!(app.st().tdiv(), 0.1);
    app.close();
}

#[test]
fn a_range_or_level_set_by_hand_stops_following_it() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    (s.auto_range, s.auto_level) = ([true, true, false, false], true);
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    app.s.settings.step_volts(0, 1);
    app.give_way();
    assert_eq!((app.s.auto_range, app.s.auto_level), ([false, true, false, false], true));
    app.s.settings.ch[1].offset_div += 0.5;
    app.s.settings.trigger.level += 0.3;
    app.give_way();
    assert_eq!((app.s.auto_range, app.s.auto_level), ([false, false, false, false], false));
    // Auto set takes all of them over.
    (app.s.auto_range, app.s.auto_level) = ([true, true, false, false], true);
    app.auto_set();
    assert_eq!((app.s.auto_range, app.s.auto_level), ([false, false, false, false], false));
    app.close();
}

#[test]
fn remote_control_sets_the_window_and_a_setup_cannot_open_it() {
    use std::io::{BufRead, Write};
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    // A port nothing else has.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    s.remote = remote::RemoteSetup { on: true, network: false, port: free };
    let text = serde_json::to_string(&s).unwrap();
    let mut app = OscApp::build(&ctx, s, None);
    app.open.settings = true;
    draw_until(&mut app, &ctx, "the port open", |a| matches!(a.server, Some((_, Ok(_)))));
    let mut client = std::net::TcpStream::connect(("127.0.0.1", free)).unwrap();
    client.write_all(b":TIM:SCAL 2ms;:SINGle\n").unwrap();
    draw_until(&mut app, &ctx, "the single shot", |a| !a.st().running && a.st().tdiv() == 2e-3);
    client.write_all(b":RUN;:TRIG:MODE AUTO;:TIM:SCAL?\n").unwrap();
    let mut answer = String::new();
    std::io::BufReader::new(&client).read_line(&mut answer).unwrap();
    assert_eq!(answer, "2e-3\n");
    draw_until(&mut app, &ctx, "running again", |a| a.st().running);
    app.s.remote.on = false;
    draw_until(&mut app, &ctx, "the port closed", |a| a.server.is_none());
    app.close();
    let path = std::env::temp_dir().join(format!("ownoscope-remote-{}.json", std::process::id()));
    std::fs::write(&path, text).unwrap();
    assert!(!Saved::read(&path).unwrap().remote.on);
    let _ = std::fs::remove_file(path);
}

#[test]
fn the_self_test_window_runs_reports_and_cancels() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let before = *app.st();
    app.selftest.open = true;
    app.start_selftest();
    draw_until(&mut app, &ctx, "the second range", |a| a.st().ch[0].volts_per_div == 0.01);
    app.selftest.open = false;
    draw_until(&mut app, &ctx, "cancelled", |a| a.selftest.running.is_none());
    assert_eq!(*app.st(), before);
    app.selftest.open = true;
    app.start_selftest();
    draw_until(&mut app, &ctx, "a report", |a| a.selftest.report.is_some());
    assert_eq!(*app.st(), before);
    // Drawn with the report.
    draw_until(&mut app, &ctx, "drawn", |_| true);
    app.close();
}

#[test]
fn the_spectrum_holds_marks_and_rates_the_signal() {
    use spectrum::TraceMode;
    let s = Saved {
        fft: true,
        fft_mode: TraceMode::PeakHold,
        fft_quality: true,
        fft_span: 3,
        // 2 ms/div, for several periods in the record.
        settings: Settings { time_per_div: 2e-3, ..Settings::default() },
        ..Saved::default()
    };
    let mut app = draw(s, [1360.0, 820.0]);
    assert!(app.spectrum_state.hold.count >= 2, "{}", app.spectrum_state.hold.count);
    app.move_marker(0);
    let first = app.s.fft_marker.unwrap();
    assert!((first - 1000.0).abs() < 20.0, "{first}");
    // A square wave: the next peak up is the third harmonic.
    app.move_marker(1);
    assert!((app.s.fft_marker.unwrap() - 3000.0).abs() < 30.0);
    app.move_marker(-1);
    assert!((app.s.fft_marker.unwrap() - first).abs() < 1.0);
    app.s.fft_reference = Some(first);
    app.move_marker(1);
    // Stepping goes past the peaks the list holds.
    app.s.settings.running = false;
    for _ in 0..30 {
        app.move_marker(1);
    }
    let far = app.s.fft_marker.unwrap();
    assert!(far > 55_000.0, "{far}");
    // Without a marker, every button starts at the strongest.
    for to in [-1, 0, 1] {
        app.s.fft_marker = None;
        app.move_marker(to);
        assert!((app.s.fft_marker.unwrap() - first).abs() < 20.0);
    }
    let text = app.quality_text().unwrap();
    assert!(text.contains("THD") && text.contains("8-bit"), "{text}");
    let ctx = egui::Context::default();
    for (linear, from, size) in [(false, 2000.0, [1360.0, 820.0]), (true, 1e12, [900.0, 560.0])] {
        (app.s.fft_linear, app.s.fft_from, app.open.components) = (linear, from, true);
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
        }
    }
    // A marker out of view brings the view with it.
    app.s.fft_from = 0.0;
    app.s.fft_marker = None;
    app.s.fft_span = views::SPANS.len() - 1;
    app.move_marker(0);
    app.close();
}

#[test]
fn the_spectrum_tunes_the_generator_and_tracks() {
    use spectrum::TraceMode;
    let s = Saved {
        fft: true,
        fft_mode: TraceMode::Live,
        fft_span: 3,
        settings: Settings { time_per_div: 2e-3, ..Settings::default() },
        ..Saved::default()
    };
    let mut app = draw(s, [1360.0, 820.0]);
    // Tuned to the marker: the card follows and switches on.
    app.s.fft_marker = Some(2500.0);
    app.tune_generator();
    assert_eq!(app.s.generator.signal.hz, 2500.0);
    assert!(app.generator.on);
    // The span on screen goes to Bode.
    app.span_to_bode();
    assert!(app.open.bode && app.s.bode.source == bode_window::Source::Sweep);
    let (from, until) = app.spectrum_edges(app.spectrum().unwrap().0.max_hz());
    assert_eq!((app.s.bode.from, app.s.bode.to), (from.max(crate::sweep::LOWEST_HZ), until));
    // Tracking steps the card's frequency, holds peaks, and gives the card back.
    app.s.settings.running = true;
    app.track.steps = 3;
    app.track.captures = 1;
    app.start_tracking();
    assert!(app.track.running.is_some(), "{}", app.track.note);
    assert_eq!(app.s.fft_mode, TraceMode::PeakHold);
    let first = app.s.generator.signal.hz;
    assert!((from.max(1.0)..=until).contains(&first), "{first}");
    app.stop_tracking("stopped".into());
    assert_eq!(app.s.generator.signal.hz, 2500.0);
    assert!(app.track.running.is_none());
    app.close();
}

#[test]
fn channel_names_show_and_are_saved_with_captures() {
    let mut app = draw(Saved { statistics: true, ..Saved::default() }, [1360.0, 820.0]);
    let before = app.stats.n;
    app.s.settings.running = false;
    app.s.settings.ch[0].name = Name::new("Clock");
    app.rescale_frame();
    // The capture on screen takes the name, and keeps its statistics.
    assert_eq!(app.stats.n, before);
    let f = app.frame.clone().unwrap();
    assert!(
        app.pointer_lines(3e-4, 1.5, &panes::Pane::whole(Rect::NOTHING))
            .iter()
            .any(|l| l.0.starts_with("CH1 Clock here"))
    );
    let text = export::to_csv(&f, app.st());
    // The column names stay as they are, for other programs.
    assert!(text.lines().nth(1).unwrap().starts_with("time_s,ch1_V"));
    let back = export::from_csv(&text, Settings::default()).unwrap();
    assert_eq!(back.view.ch[0].name.as_str(), "Clock");
    app.close();
}

#[test]
fn messages_are_drawn_listed_and_replace_nothing() {
    for read_as in crate::decode::stack::ReadAs::ALL {
        let mut setup = Saved { decode_on: true, ..Default::default() };
        setup.uart.read_as(read_as);
        for list_bytes in [false, true] {
            let mut app = draw(Saved { list_bytes, ..setup.clone() }, [1360.0, 820.0]);
            app.open.decoded = true;
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            app.close();
        }
    }
    let mut uart = UartSettings::default();
    uart.read_as(crate::decode::stack::ReadAs::Midi);
    assert_eq!((uart.baud, uart.character_bits()), (31_250, 10));
}

#[test]
fn an_encoder_gives_its_count_in_the_status_line() {
    let mut setup = Saved { decode_on: true, protocol: Protocol::Quadrature, ..Saved::default() };
    setup.quadrature.per_turn = 100;
    let app = draw(setup, [1360.0, 820.0]);
    // The demo's two square waves are no encoder, but they have edges.
    let texts = app.decoded_text();
    assert!(texts.iter().any(|t| t.contains("forward") || t.contains("reverse") || t.contains("missed")), "{texts:?}");
}

#[test]
fn packet_protocols_draw_list_and_say_why_nothing_was_read() {
    let mut s = Saved { decode_on: true, ..Saved::default() };
    // 2 ms/div: several periods of the demo's square wave.
    s.settings.time_per_div = 2e-3;
    for protocol in Protocol::ALL.into_iter().skip(3) {
        s.protocol = protocol;
        let mut app = draw(s.clone(), [900.0, 560.0]);
        app.open.decoded = true;
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        app.close();
    }
}

#[test]
fn the_pointer_reads_levels_and_distances() {
    let s = Saved {
        math: MathOp::Add(Default::default()),
        cursor_mode: CursorMode::Time,
        cursor_t: [1e-4, 5e-4],
        ..Saved::default()
    };
    let mut app = draw(s, [1360.0, 820.0]);
    // The numbers are padded to hold their width: compared without that.
    let text = |app: &OscApp| {
        let words = |l: String| l.split_whitespace().collect::<Vec<_>>().join(" ");
        app.pointer_lines(3e-4, 1.5, &panes::Pane::whole(Rect::NOTHING))
            .into_iter()
            .map(|l| words(l.0))
            .collect::<Vec<_>>()
    };
    let widths = |t: f64, div: f64| -> Vec<usize> {
        app.pointer_lines(t, div, &panes::Pane::whole(Rect::NOTHING)).iter().map(|l| l.0.chars().count()).collect()
    };
    assert_eq!(widths(3e-4, 1.5), widths(-9e-4, -0.5000001));
    assert_eq!(widths(3e-4, 1.5), widths(0.0, 0.0));
    let lines = text(&app);
    assert_eq!(lines[0], "t 300.0 µs");
    assert_eq!(lines[1], "from T1 +200.0 µs T2 -200.0 µs");
    // CH1 has its zero half a division up, at 1 V/div; the demo is at 5 V here or at 0 V.
    assert!(lines[2].starts_with("CH1 here 1.000 V signal "), "{}", lines[2]);
    assert!(lines[3].starts_with("CH2 here 5.000 V signal "), "{}", lines[3]);
    assert!(lines[4].starts_with("Math here 1.500 V signal "), "{}", lines[4]);
    app.s.cursor_mode = CursorMode::Volts;
    app.s.cursor_v = [0.0, 3.0];
    app.s.settings.ch[1].on = false;
    let lines = text(&app);
    assert_eq!(lines.last().unwrap(), "from V1 +1.000 V V2 -2.000 V");
    assert!(!lines.iter().any(|l| l.starts_with("CH2")));
}

#[test]
fn the_side_panel_border_is_found() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let size = vec2(1200.0, 700.0);
    let mut icon = egui::CursorIcon::Default;
    let found = (0..250).any(|step| {
        let at = pos2(size.x - 280.0 - step as f32 * 2.0, 350.0);
        let mut hovered = false;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events: vec![egui::Event::PointerMoved(at)],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
            icon = output.platform_output.cursor_icon;
            let id = ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique("side handle")));
            hovered = id.and_then(|id| ctx.read_response(id)).is_some_and(|r| r.hovered());
        }
        hovered
    });
    assert!(found, "no handle at the side panel's border, pointer {icon:?}");
    app.close();
}

#[test]
fn the_borders_between_the_graphs_drag() {
    let ctx = egui::Context::default();
    let mut s = Saved { zoom: true, fft: true, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    app.s.settings.running = false;
    let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: true, icon: Default::default() };
    mouse.move_to(&mut app, pos2(500.0, 100.0));
    // Down the middle until the pointer says it has hold of a border.
    let mut borders: Vec<f32> = Vec::new();
    let mut y = 100.0;
    while y < Mouse::SIZE.y {
        mouse.move_to(&mut app, pos2(500.0, y));
        mouse.pass(&mut app, Vec::new());
        if mouse.icon == egui::CursorIcon::ResizeVertical && borders.last().is_none_or(|last| y - last > 20.0) {
            borders.push(y);
        }
        y += 2.0;
    }
    assert_eq!(borders.len(), 2, "{borders:?}");
    // The upper one dragged up: a lower screen and a higher zoom window.
    let drag = |app: &mut OscApp, mouse: &mut Mouse, from: f32, by: f32| {
        mouse.move_to(app, pos2(500.0, from + 2.0));
        mouse.button(app, true);
        for step in 1..=4 {
            mouse.move_to(app, pos2(500.0, from + 2.0 + by * step as f32 / 4.0));
        }
        mouse.button(app, false);
    };
    let cursors = (app.s.cursor_t, app.s.settings.trigger.level);
    drag(&mut app, &mut mouse, borders[0], -40.0);
    let w = app.s.graph_heights.expect("heights of the user's own");
    assert!(w[0] < w[1] * 0.46 / 0.27, "{w:?}");
    // The lower one: the spectrum gives way to the zoom window.
    drag(&mut app, &mut mouse, borders[1], 20.0);
    let lower = app.s.graph_heights.unwrap();
    assert!(lower[1] > w[1] && lower[2] < w[2] && lower[0] == w[0], "{w:?} {lower:?}");
    assert_eq!((app.s.cursor_t, app.s.settings.trigger.level), cursors);
    // A double click brings the usual heights back.
    let at = pos2(500.0, borders[1] + 22.0);
    mouse.move_to(&mut app, at);
    for _ in 0..2 {
        mouse.button(&mut app, true);
        mouse.button(&mut app, false);
    }
    assert_eq!(app.s.graph_heights, None);
    app.close();
}

/// Pointer input on the main screen alone.
struct Mouse {
    ctx: egui::Context,
    time: f64,
    at: Pos2,
    /// With the views below the screen.
    views: bool,
    /// The pointer's shape after the last pass.
    icon: egui::CursorIcon,
}

impl Mouse {
    const SIZE: egui::Vec2 = vec2(1002.0, 402.0);

    fn pass(&mut self, app: &mut OscApp, events: Vec<egui::Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Self::SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let views = self.views;
        let mut output = self.ctx.run_ui(input, |ui| if views { app.central(ui) } else { app.scope(ui) });
        output.textures_delta.clear();
        self.icon = output.platform_output.cursor_icon;
    }

    fn move_to(&mut self, app: &mut OscApp, at: Pos2) {
        self.at = at;
        self.pass(app, vec![egui::Event::PointerMoved(at)]);
    }

    fn button(&mut self, app: &mut OscApp, pressed: bool) {
        let (pos, button, modifiers) = (self.at, egui::PointerButton::Primary, egui::Modifiers::NONE);
        self.pass(app, vec![egui::Event::PointerButton { pos, button, pressed, modifiers }]);
    }

    fn drag(&mut self, app: &mut OscApp, from: Pos2, to: Pos2) {
        // Long enough since the last release not to count as a double click.
        self.time += 1.0;
        self.move_to(app, from);
        self.button(app, true);
        self.move_to(app, from + (to - from) * 0.5);
        self.move_to(app, to);
        self.button(app, false);
    }

    fn click(&mut self, app: &mut OscApp, at: Pos2) {
        self.time += 1.0;
        self.move_to(app, at);
        self.button(app, true);
        self.button(app, false);
    }

    fn double_click(&mut self, app: &mut OscApp, at: Pos2) {
        self.time += 1.0;
        self.move_to(app, at);
        for pressed in [true, false, true, false] {
            self.button(app, pressed);
        }
    }
}

#[test]
fn a_split_screen_draws_with_everything_on_it() {
    use panes::{MathPane, Split};
    for (split, math_pane, math) in [
        (Split::Stacked, MathPane::Own, MathOp::Add(Default::default())),
        (Split::SideBySide, MathPane::Ch2, MathOp::Sub(Default::default())),
        (Split::Stacked, MathPane::Ch1, MathOp::Off),
    ] {
        for dpo in [false, true] {
            let mut s = Saved {
                split,
                math_pane,
                math,
                dpo,
                persist: Persist::Recent,
                graded: true,
                zoom: true,
                decode_on: true,
                cursor_mode: CursorMode::Volts,
                cursor_ch: 1,
                ..Saved::default()
            };
            s.settings.ch[0].offset_div = 0.0;
            let mut app = draw(s, [1360.0, 820.0]);
            let panes = app.panes(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 400.0)));
            assert_eq!(panes.len(), 2 + usize::from(math != MathOp::Off && math_pane == MathPane::Own));
            app.close();
        }
    }
}

#[test]
fn markers_of_a_split_screen_are_dragged_in_their_own_pane() {
    let ctx = egui::Context::default();
    let mut s = Saved { split: panes::Split::Stacked, cursor_mode: CursorMode::Volts, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    (s.cursor_ch, s.cursor_v) = (1, [1.0, -1.0]);
    for c in &mut s.settings.ch {
        c.offset_div = 0.0;
    }
    let mut app = OscApp::build(&ctx, s, None);
    let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: false, icon: Default::default() };
    mouse.pass(&mut app, Vec::new());
    // Two panes of 198 points, 4 apart; 24.75 points a division.
    let div = 198.0 / 8.0;
    let (upper, lower) = (1.0 + 99.0, 1.0 + 202.0 + 99.0);

    // CH2's zero marker, two divisions up within its pane.
    mouse.drag(&mut app, pos2(6.0, lower), pos2(6.0, lower - 2.0 * div));
    assert!((app.st().ch[1].offset_div - 2.0).abs() < 0.05, "{}", app.st().ch[1].offset_div);
    assert_eq!(app.st().ch[0].offset_div, 0.0);

    // The trigger level of CH1 is at the right of the upper pane only.
    let cs = app.st().ch[0];
    let at = |volts: f64| upper - (volts / cs.vdiv()) as f32 * div;
    let level = app.st().trigger.level;
    mouse.drag(&mut app, pos2(1000.0, at(level)), pos2(1000.0, at(level) - div));
    assert!((app.st().trigger.level - level - cs.vdiv()).abs() < 0.05 * cs.vdiv());

    // A voltage cursor of CH2 is in the lower pane, measured on its scale.
    let cs = app.st().ch[1];
    let at = |volts: f64| lower - (volts / cs.vdiv() + cs.offset_div) as f32 * div;
    let to = at(1.0) + div;
    mouse.drag(&mut app, pos2(500.0, at(1.0)), pos2(500.0, to));
    assert!((app.s.cursor_v[0] - (1.0 - cs.vdiv())).abs() < 0.05 * cs.vdiv(), "{:?}", app.s.cursor_v);

    // An area in one pane zooms to the divisions of that pane.
    mouse.drag(&mut app, pos2(600.0, lower), pos2(800.0, lower + 2.0 * div));
    assert!(app.s.zoom);
    assert!((app.s.zoom_height - 4.0).abs() < 0.1 && (app.s.zoom_middle + 1.0).abs() < 0.1);
    app.close();
}

#[test]
fn dragging_over_an_area_zooms_into_it_and_a_double_click_goes_back() {
    let ctx = egui::Context::default();
    let mut s = Saved { cursor_mode: CursorMode::Time, cursor_t: [0.0, 1e-3], ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: false, icon: Default::default() };
    mouse.pass(&mut app, Vec::new());
    // The plot is 1000 by 400 points: 100 per time division, 50 per volts division.
    let at = |x: f32, y: f32| pos2(1.0 + x, 1.0 + y);
    // 200 us/div with the trigger 15 % in.
    let t = |x: f64| -3e-4 + x * 2e-6;
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;

    // Too small to mean anything.
    mouse.drag(&mut app, at(600.0, 100.0), at(607.0, 200.0));
    assert!(!app.s.zoom);

    mouse.drag(&mut app, at(600.0, 100.0), at(800.0, 200.0));
    assert!(app.s.zoom);
    let (a, b) = app.zoom_range();
    assert!(near(a, t(600.0)) && near(b, t(800.0)), "{a} {b}");
    // Two of the eight divisions, from 2 above the centre to the centre.
    assert!((app.s.zoom_height - 4.0).abs() < 0.05 && (app.s.zoom_middle - 1.0).abs() < 0.05);
    let first = app.zoomed();

    // Inside the shaded part the zoom window moves; its size stays.
    mouse.drag(&mut app, at(700.0, 150.0), at(650.0, 200.0));
    let (a, b) = app.zoom_range();
    assert!(near(a, t(550.0)) && near(b, t(750.0)), "{a} {b}");
    assert!(app.s.zoom_height == first.height && app.s.zoom_middle.abs() < 0.05);
    assert_eq!(app.zoom_back.len(), 1);

    // A flat drag elsewhere zooms in time only.
    mouse.drag(&mut app, at(300.0, 300.0), at(200.0, 310.0));
    let (a, b) = app.zoom_range();
    assert!(near(a, t(200.0)) && near(b, t(300.0)), "{a} {b}");
    assert_eq!((app.s.zoom_height, app.s.zoom_middle), (1.0, 0.0));

    // Cursors and markers drag as before. T2 is at 1 ms.
    let before = app.zoomed();
    mouse.drag(&mut app, at(650.0, 350.0), at(900.0, 250.0));
    assert!((app.s.cursor_t[1] - t(900.0)).abs() < 3e-6, "{:?}", app.s.cursor_t);
    let level = app.st().trigger.level;
    mouse.drag(&mut app, at(999.0, 100.0), at(999.0, 60.0));
    assert!(app.st().trigger.level != level);
    assert_eq!(app.zoomed(), before);
    // Dragged past the bottom it stops five divisions below the centre. CH1's
    // zero is half a division up, at 1 V/div.
    mouse.drag(&mut app, at(999.0, 60.0), at(999.0, 700.0));
    assert!((app.st().trigger.level - -5.5).abs() < 0.03, "{}", app.st().trigger.level);

    mouse.double_click(&mut app, at(500.0, 200.0));
    assert!(app.s.zoom && app.s.zoom_height == first.height);
    mouse.double_click(&mut app, at(500.0, 200.0));
    assert!(!app.s.zoom);
    // Nothing left to go back from.
    mouse.double_click(&mut app, at(500.0, 200.0));
    assert!(!app.s.zoom && app.zoom_back.is_empty());
    app.close();
}

#[test]
fn every_view_closes_with_its_own_button() {
    let ctx = egui::Context::default();
    let mut s = Saved { zoom: true, fft: true, ..Saved::default() };
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: true, icon: Default::default() };
    mouse.pass(&mut app, Vec::new());
    // In a window 402 points high the screen takes 184 and each view 104, with 5
    // between them. With one view left the screen takes 233.
    let corner = |top: f32| pos2(Mouse::SIZE.x - 18.0, top + 24.0);
    mouse.click(&mut app, corner(189.0));
    assert!(!app.s.zoom && app.s.fft);
    mouse.click(&mut app, corner(238.0));
    assert!(!app.s.fft);
    app.s.xy = true;
    mouse.pass(&mut app, Vec::new());
    mouse.click(&mut app, corner(0.0));
    assert!(!app.s.xy);
    app.close();
}

#[test]
fn the_zoom_window_stays_within_its_limits() {
    let mut s: Saved = serde_json::from_str(r#"{"zoom_factor": 0.0, "zoom_height": 1e9}"#).unwrap();
    s.tidy();
    assert_eq!((s.zoom_factor, s.zoom_height), (1.0, views::MAX_HEIGHT));
}

#[test]
fn partial_setup_files_get_defaults() {
    let s: Saved = serde_json::from_str(r#"{"settings": {"tdiv_idx": 3, "ch": [{"vdiv_idx": 2}, {}]}}"#).unwrap();
    // An old file's place in the shorter list, converted.
    let mut s = s;
    s.tidy();
    assert_eq!(s.settings.tdiv(), 200e-9);
    assert_eq!(s.settings.ch[0].volts_per_div, 0.02);
    assert_eq!(s.metrics, Metric::defaults());
}

/// The settings kept between runs are stored in another format than setup files.
#[test]
fn kept_settings_come_back() {
    let mut store = Store::default();
    let s = Saved {
        persist: Persist::Seconds(2.0),
        decode_on: true,
        settings: Settings { time_per_div: 10e-9, ..Settings::default() },
        ..Saved::default()
    };
    eframe::set_value(&mut store, "k", &s);
    let mut back: Saved = eframe::get_value(&store, "k").unwrap();
    back.tidy();
    assert!(back.settings == s.settings && back.persist == s.persist && back.decode_on);
    // A typed ratio, and a whole number as earlier versions stored it.
    let whole = store.0["k"].replace("probe:1.0,", "probe:20,");
    assert!(whole.contains("probe:20,"), "{whole}");
    store.0.insert("k".into(), whole);
    assert_eq!(eframe::get_value::<Saved>(&store, "k").unwrap().settings.ch[1].probe, 20.0);
    eframe::set_value(&mut store, "k", &s);
    // As the version before stored them.
    let old = store.0["k"].replace("tdiv:1e-8,", "tdiv_idx:12,").replace("volts_per_div:1.0,", "vdiv_idx:8,");
    assert!(old.contains("tdiv_idx:12") && old.contains("vdiv_idx:8"), "{old}");
    store.0.insert("k".into(), old);
    let mut back: Saved = eframe::get_value(&store, "k").unwrap();
    back.tidy();
    assert_eq!((back.settings.tdiv(), back.settings.ch[0].volts_per_div), (200e-6, 2.0));
}

#[test]
fn setups_survive_a_round_trip() {
    let s = Saved { statistics: true, math: MathOp::Sub(Default::default()), ..Saved::default() };
    let back: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert!(back.statistics && back.math == MathOp::Sub(Default::default()) && back.settings == s.settings);
}

#[test]
fn out_of_range_values_are_pulled_back() {
    let mut s = Settings { time_per_div: f64::NAN, hpos: 7.0, ..Settings::default() };
    s.ch[0].probe = f64::NAN;
    s.ch[0].volts_per_amp = 0.0;
    s.ch[0].on = false;
    s.sanitize();
    assert_eq!((s.tdiv(), s.hpos, s.ch[0].probe), (200e-6, 1.0, 1.0));
    assert_eq!(s.trigger.source, Chan::CH2);
    assert!(s.ch[0].volts_per_amp > 0.0);
}

/// Four inputs, and what only this scope has in the window.
#[test]
fn an_sds1104xe_in_the_window() {
    use ownoscope_instruments::clock::System;
    let fake = ownoscope_instruments::sds1104xe::fake::FakeScope::new(std::sync::Arc::new(System));
    let port = fake.serve("127.0.0.1", 0).unwrap();
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{port}")).unwrap();
    s.fetch_pause = 0.1;
    let mut app = OscApp::build(&ctx, s, None);
    draw_within(&mut app, &ctx, 180, "a capture", |a| a.frame.is_some());
    assert_eq!((app.st().channels(), app.st().ch[0].probe), (4, 10.0));
    assert!(app.st().limits.bandwidth_limit.is_some() && app.st().limits.fetch_pause);
    assert_eq!(app.core().fetch_pause(), std::time::Duration::from_millis(100));
    // Long records unless the short ones are chosen, also while captures come.
    for record in [70_000, 7000] {
        app.s.record_length = record;
        draw_within(&mut app, &ctx, 180, "records of that length", |a| {
            a.st().limits.records() == [7000, 70_000]
                && a.frame.as_ref().is_some_and(|f| f.ch[0].as_ref().is_some_and(|c| c.len() == record))
        });
    }
    app.s.settings.ch[1].on = true;
    app.s.settings.ch[0].bandwidth_limit = true;
    draw_within(&mut app, &ctx, 180, "both set", |_| fake.with(|s| s.inputs[1].on && s.inputs[0].limited));
    // CH3 and CH4 as the trigger's channel, also where no edge is found (the level is
    // far off, as `Auto` allows), with the pointer at the level's flag.
    for (source, level, found) in [(2, 0.5, true), (3, 900.0, false)] {
        let set = &mut app.s.settings;
        set.ch[source].on = true;
        set.ch[source].volts_per_div = 0.1;
        (set.trigger.source, set.trigger.level, set.trigger.mode) = (Chan::of(source), level, TrigMode::Auto);
        draw_within(&mut app, &ctx, 180, "a capture by that channel", |a| {
            a.frame.as_ref().is_some_and(|f| {
                f.settings.trigger.source.index() == source && f.ch[source].is_some() && f.triggered == found
            })
        });
        for y in 0..80 {
            let at = egui::Event::PointerMoved(egui::pos2(1010.0, 10.0 * y as f32));
            let input = egui::RawInput { events: vec![at], ..Default::default() };
            ctx.run_ui(input, |ui| app.draw(ui)).textures_delta.clear();
        }
    }
    app.close();
}

/// Auto set is the program's own, with nothing but captures and settings: it has to find
/// its way with this scope's ranges and rates too.
#[test]
fn auto_set_on_an_sds1104xe() {
    use ownoscope_instruments::clock::System;
    let fake = ownoscope_instruments::sds1104xe::fake::FakeScope::new(std::sync::Arc::new(System));
    let port = fake.serve("127.0.0.1", 0).unwrap();
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{port}")).unwrap();
    s.settings.time_per_div = 0.02;
    s.settings.ch[1].on = false;
    s.fetch_pause = 0.0;
    let mut app = OscApp::build(&ctx, s, None);
    draw_within(&mut app, &ctx, 180, "a capture", |a| a.frame.is_some());
    app.auto_set();
    draw_within(&mut app, &ctx, 180, "auto set's end", |a| a.auto.is_none());
    // 3.1 V of a 1 kHz square.
    let st = *app.st();
    assert!((0.3..=1.0).contains(&st.ch[0].vdiv()), "{} V/div", st.ch[0].vdiv());
    assert!((1e-4..=1e-3).contains(&st.tdiv()), "{} s/div", st.tdiv());
    assert!((0.5..2.6).contains(&st.trigger.level), "{} V", st.trigger.level);
    draw_within(&mut app, &ctx, 180, "a triggered capture", |a| a.frame.as_ref().is_some_and(|f| f.triggered));
    app.close();
}

/// A model of the series with two channels: two cards.
#[test]
fn a_two_channel_siglent_gets_two_cards() {
    use ownoscope_instruments::clock::System;
    let fake = ownoscope_instruments::sds1104xe::fake::FakeScope::model(std::sync::Arc::new(System), "SDS1202X-E");
    let port = fake.serve("127.0.0.1", 0).unwrap();
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{port}")).unwrap();
    s.settings.ch[1].on = true;
    s.fetch_pause = 0.0;
    let mut app = OscApp::build(&ctx, s, None);
    draw_within(&mut app, &ctx, 180, "a capture", |a| a.frame.is_some());
    assert_eq!(app.st().channels(), 2);
    draw_within(&mut app, &ctx, 180, "both channels", |a| a.frame.as_ref().is_some_and(|f| f.ch[1].is_some()));
    assert!(app.frame.as_ref().unwrap().ch[2..].iter().all(Option::is_none));
    app.close();
}

/// The window on the real scope, with the test generator on CH1 and CH2.
fn on_the_scope() -> (egui::Context, OscApp) {
    ownoscope_core::data_folder::set(eframe::storage_dir("OWNOScope"));
    let ctx = egui::Context::default();
    let mut app = OscApp::build(&ctx, Saved::default(), None);
    draw_within(&mut app, &ctx, 40, "no captures from the scope", |a| {
        matches!(a.core().status(), Status::Connected(_)) && a.frame.is_some()
    });
    (ctx, app)
}

#[test]
#[ignore = "needs the scope and the test generator (tools/siggen)"]
fn a_bode_sweep_of_the_window_on_the_test_generator() {
    let (ctx, mut app) = on_the_scope();
    app.open.bode = true;
    app.s.bode.source = super::bode_window::Source::Sweep;
    (app.s.bode.from, app.s.bode.to, app.s.bode.per_decade, app.s.bode.both) = (1e3, 10e3, 4, true);
    app.start_sweep(&ctx);
    draw_within(&mut app, &ctx, 90, "the sweep did not end", |a| a.bode.running.is_none());
    let points = app.bode_points();
    assert!(points.len() >= 4, "{points:?}, {}", app.bode.note);
    for p in points {
        assert!(p.gain_db.abs() < 1.0 && p.phase_deg.abs() < 5.0, "{p:?}");
    }
    app.close();
}

/// Tracking on the real scope with the test generator's CH1 wired to the scope.
#[test]
#[ignore = "needs the scope and the test generator (tools/siggen)"]
fn tracking_the_spectrum_on_the_test_generator() {
    use spectrum::TraceMode;
    fn pump(app: &mut OscApp, ctx: &egui::Context) {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
    }
    let (ctx, mut app) = on_the_scope();
    app.s.fft = true;
    (app.s.fft_from, app.s.fft_width) = (0.0, 6000.0);
    app.s.settings.time_per_div = 1e-3;
    app.s.panel.generator_open = true;
    app.s.generator.port = "/dev/cu.usbserial-0001".into();
    app.s.generator.signal.shape = ownoscope_instruments::generators::Shape::Sine;
    app.s.generator.signal.hz = 1000.0;
    draw_within(&mut app, &ctx, 40, "captures at 1 ms/div", |a| {
        a.frame.as_ref().is_some_and(|f| f.settings.time_per_div == 1e-3)
    });
    app.track.steps = 5;
    app.track.captures = 3;
    app.start_tracking();
    assert!(app.track.running.is_some(), "{}", app.track.note);
    let mut asked = Vec::new();
    for _ in 0..4000 {
        if app.track.running.is_none() {
            break;
        }
        if asked.last() != Some(&app.s.generator.signal.hz) {
            asked.push(app.s.generator.signal.hz);
        }
        pump(&mut app, &ctx);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    eprintln!("asked {asked:?}; note: {}", app.track.note);
    assert!(app.track.running.is_none(), "still tracking: {}", app.track.note);
    assert!(app.track.note.starts_with("Tracking done"), "{}", app.track.note);
    assert_eq!(app.s.fft_mode, TraceMode::PeakHold);
    let (spec, _) = app.spectrum().unwrap();
    let found = spec.markable(usize::MAX, app.s.fft_excursion);
    let peaks: Vec<f64> = found.iter().map(|c| c.hz).collect();
    eprintln!("peaks {peaks:?}");
    let near = |hz: f64| peaks.iter().any(|p| (p - hz).abs() < 100.0);
    let seen = asked.iter().filter(|&&hz| near(hz)).count();
    assert!(seen >= 3, "only {seen} of {asked:?} left a peak: {peaks:?}");
    app.close();
}

/// The card's output is one user of its device, the Bode sweep the other.
#[test]
fn the_generator_card_and_the_sweep_take_turns() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.generator.port = "/nonexistent/port".into();
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    app.s.panel.generator_open = true;
    // The switch of the card, and the source that is not there.
    app.generator_on();
    draw_until(&mut app, &ctx, "the card gave up", |a| !a.generator.on && !a.generator.note.is_empty());
    assert!(app.generator.note.contains("could not open"), "{}", app.generator.note);

    app.generator_on();
    app.check_generator(&ctx);
    app.s.bode.source = super::bode_window::Source::Sweep;
    app.start_sweep(&ctx);
    assert!(!app.generator.on && app.generator.note.contains("Bode"), "{}", app.generator.note);

    app.stop_sweep(String::new());
    app.start_sweep(&ctx);
    app.generator_on();
    app.check_generator(&ctx);
    assert!(app.bode.running.is_none() && app.bode.note.contains("card"), "{}", app.bode.note);

    // Hidden with the panel, it goes off. The missing port may have switched it off
    // already, as late as a slow machine likes: switch it on and hide the panel at once.
    if !app.generator.on {
        app.generator_on();
    }
    assert!(app.generator.on, "{}", app.generator.note);
    app.s.parts.inspector = false;
    app.check_generator(&ctx);
    assert!(!app.generator.on && app.generator.note.contains("hidden"), "{}", app.generator.note);
    app.close();
}

#[test]
fn a_preset_keeps_the_signal_under_its_name() {
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&egui::Context::default(), s, None);
    app.save_preset("one".into());
    app.s.generator.signal.hz = 440.0;
    app.save_preset("two".into());
    app.save_preset("one".into());
    let kept: Vec<_> = app.s.generator_presets.iter().map(|p| (p.name.as_str(), p.signal.hz)).collect();
    assert_eq!(kept, [("one", 440.0), ("two", 440.0)]);
    let text = serde_json::to_string(&app.s).unwrap();
    let back: Saved = serde_json::from_str(&text).unwrap();
    assert_eq!((back.generator, back.generator_presets), (app.s.generator.clone(), app.s.generator_presets.clone()));
    app.close();
}

/// The Calibrate button's source is one device with one user, and a source that is not
/// there ends the calibration, saying so.
#[test]
fn calibrating_a_source_takes_the_device_and_gives_up_when_it_is_not_there() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.generator.port = "/nonexistent/port".into();
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let before = app.s.settings;

    // Switched on and not yet opened: the missing port must not switch it off first,
    // as it does at its own time on a slow machine.
    app.generator_on();
    app.start_calibration(&ctx);
    assert!(app.source_cal.running() && !app.generator.on && app.generator.note.contains("calibration"));
    assert_ne!(app.s.settings, before);

    // The sweep takes the device from it.
    app.s.bode.source = super::bode_window::Source::Sweep;
    app.start_sweep(&ctx);
    assert!(!app.source_cal.running() && app.source_cal.note.contains("Bode"), "{}", app.source_cal.note);
    app.stop_sweep(String::new());

    // And the source is not there.
    app.start_calibration(&ctx);
    draw_until(&mut app, &ctx, "the calibration gave up", |a| !a.source_cal.running());
    assert!(app.source_cal.note.contains("could not open"), "{}", app.source_cal.note);
    assert_eq!(app.s.settings, before);
    app.close();
}

#[test]
fn a_calibration_is_described_by_its_age() {
    use super::source_calibration::describe;
    let mut cal = crate::source_cal::SourceCal::new("x", 1_000_000, &[(1e3, 1e3)]).unwrap();
    let day = 86400;
    assert_eq!(describe(None, 0), "Not calibrated");
    assert!(describe(Some(&cal), 1_000_000 + 100).starts_with("Calibrated today"));
    assert!(describe(Some(&cal), 1_000_000 + 3 * day).starts_with("Calibrated 3 days ago"));
    assert!(describe(Some(&cal), 1_000_000 + 40 * day).starts_with("Stale, 40 days old"));
    cal.lost = true;
    assert!(describe(Some(&cal), 1_000_000 + 100).starts_with("Stale, the connection was lost"));
}

/// The Audio tests window's sweep and the Bode plot's share one machine: the Bode plot's
/// points wait while the other sweeps and are back after, and what the sweep read stays
/// with the window that asked for it. The source is not there, so the sweep ends at once.
#[test]
fn the_audio_window_borrows_the_sweep_and_gives_the_bode_plot_its_points_back() {
    use super::audio_window::Slot;
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    s.audio.sweep.port = "/nonexistent/port".into();
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    let kept = vec![crate::bode::Point { hz: 1e3, gain_db: -3.0, phase_deg: -45.0, coherence: None }];
    app.bode.swept = kept.clone();
    app.open.audio = true;
    app.audio_demo();
    let free = app.audio_points(Slot::Free).len();
    assert!(free > 10);

    app.start_sweep_as(&ctx, super::bode_window::Owner::Audio);
    assert!(app.bode.running.is_some() && app.bode.swept.is_empty(), "the Bode points wait aside");
    app.stop_sweep(String::new());
    assert!(app.bode.running.is_none());
    assert_eq!(app.bode.swept, kept, "back in the Bode plot");
    // The sweep that ended was asked for the loaded slot or the free one: it holds only its own.
    assert_eq!(app.audio_points(Slot::Loaded).len(), free, "the other measurement is left alone");
    // Drawn with its window open, both tabs and the results.
    draw_until(&mut app, &ctx, "the window drawn", |a| a.frame.is_some());
    app.close();
}

/// The Sweep tab shows a result in each of its three views, and a sweep that cannot get
/// its source ends with a reason and the scope's settings back.
#[test]
fn the_sweep_tab_shows_its_result_and_a_sweep_without_a_source_ends_with_a_reason() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    (s.generator.source, s.generator.port) = (crate::stimulus::Kind::Sound, "/nonexistent/sound output".into());
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    app.ess_demo();
    let result = app.ess.result.clone().expect("the demo sweep reads");
    assert!(result.response.len() > 100 && result.harmonics.len() == 4 && !result.thd.is_empty());
    for view in [super::ess_tab::View::Response, super::ess_tab::View::Distortion, super::ess_tab::View::Impulse] {
        app.ess.view = view;
        for _ in 0..3 {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
    }
    let before = app.s.settings;
    app.start_ess(&ctx);
    assert!(app.ess_busy(), "{}", app.ess.note);
    assert_ne!(app.s.settings, before, "the scope is set up to record one channel");
    draw_until(&mut app, &ctx, "the sweep ends", |a| !a.ess_busy());
    assert!(app.ess.note.contains("Sweep stopped"), "{}", app.ess.note);
    assert_eq!(app.s.settings.ch, before.ch, "the scope's settings are back");
    assert!(app.ess.result.is_some(), "the result of before is kept");
    app.close();
}

/// The Multitone tab shows a result in both views, and a test that cannot get its source
/// ends with a reason and the scope's settings back.
#[test]
fn the_multitone_tab_shows_its_result_and_a_test_without_a_source_ends_with_a_reason() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    (s.generator.source, s.generator.port) = (crate::stimulus::Kind::Sound, "/nonexistent/sound output".into());
    let mut app = OscApp::build(&ctx, s, None);
    draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
    app.tones_demo();
    let result = app.tones.result.clone().expect("the demo test reads");
    assert!(!result.spectrum.is_empty() && !result.products.is_empty());
    for kind in crate::tones::Kind::ALL {
        app.s.audio.tones.kind = kind;
        for view in [super::tones_tab::View::Spectrum, super::tones_tab::View::Detail] {
            app.tones.view = view;
            for _ in 0..2 {
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
            }
        }
    }
    app.s.audio.tones.kind = crate::tones::Kind::Smpte;
    let before = app.s.settings;
    app.start_tones(&ctx);
    assert!(app.tones_busy(), "{}", app.tones.note);
    assert_ne!(app.s.settings, before, "the scope is set up to record one channel");
    draw_until(&mut app, &ctx, "the test ends", |a| !a.tones_busy());
    assert!(app.tones.note.contains("Test stopped"), "{}", app.tones.note);
    assert_eq!(app.s.settings.ch, before.ch, "the scope's settings are back");
    assert!(app.tones.result.is_some(), "the result of before is kept");
    app.close();
}

/// The Signal generator card owns the choice of generator: the Bode window, the Impedance
/// and Multitone tabs follow it, and levels set in another unit go back to the usual.
#[test]
fn every_window_follows_the_one_generator() {
    use crate::stimulus::Kind;
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.s.generator.source = Kind::Sound;
    app.s.bode.level = 42.0;
    app.s.audio.tones.level = 42.0;
    app.follow_generator();
    assert_eq!(
        (app.s.bode.generator, app.s.audio.sweep.generator, app.s.audio.tones.source),
        (Kind::Sound, Kind::Sound, Kind::Sound)
    );
    // The sound output's own level is kept while the choice stays.
    assert_eq!((app.s.audio.tones.level, app.s.audio.sweep.level_for), (42.0, Kind::Sound));
    // Another generator, another unit.
    (app.s.generator.source, app.s.generator.port, app.s.generator.rate) =
        (Kind::Jds6600, "/nonexistent/port".into(), 48_000);
    app.follow_generator();
    assert_eq!(app.s.bode.port, "/nonexistent/port");
    assert_eq!(app.s.audio.tones.level, Kind::Jds6600.default_level());
    assert_eq!(app.s.bode.level, Kind::Jds6600.default_level());
    // A window changing it changes the card's, and the card's level goes back to usual.
    let mut chosen = app.s.generator.chosen();
    chosen.kind = Kind::Sound;
    app.s.generator.choose(chosen);
    assert_eq!(app.s.generator.signal.level, Kind::Sound.default_level());
    // The sweep tab refuses a source that is not the sound output, saying why.
    app.s.generator.source = Kind::Jds6600;
    app.start_ess(&ctx);
    assert!(!app.ess_busy() && app.ess.note.contains("sound output"), "{}", app.ess.note);
}

/// The audio window's input card draws for both inputs, and the core is told which sound
/// input to listen to, once for each change.
#[test]
fn the_sound_card_is_chosen_in_the_audio_window() {
    let ctx = egui::Context::default();
    let mut s = Saved::default();
    s.settings.source = SourcePref::Demo;
    let mut app = OscApp::build(&ctx, s, None);
    app.open.audio = true;
    for tab in [audio_window::Tab::Impedance, audio_window::Tab::Sweep, audio_window::Tab::Multitone] {
        app.s.audio.tab = tab;
        for source in [SourcePref::Demo, SourcePref::Sound] {
            app.s.settings.source = source;
            for _ in 0..2 {
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
            }
        }
    }
    assert_eq!(app.audio.sent_input, Some(crate::sound::Choice::default()));
    app.s.sound_input.rate = 96_000;
    app.follow_sound_input();
    assert_eq!(app.audio.sent_input.as_ref().map(|c| c.rate), Some(96_000));
    // A rate no sound system has is pulled in.
    app.s.sound_input.rate = 1;
    app.follow_sound_input();
    assert_eq!(app.s.sound_input.rate, 8_000);
    app.close();
}

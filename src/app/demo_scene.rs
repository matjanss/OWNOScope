//! Without a scope, a window that the standard demo signal says little to gets one of
//! its own, with a timebase that shows it. Closing the window puts both back.

use super::*;
use crate::demo::Scene;
use crate::lang::tr;

/// The settings a scene changes.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Setup {
    tdiv_idx: usize,
    vdiv_idx: [usize; 2],
    offset_div: [f64; 2],
    current: bool,
    spectrogram_span: usize,
}

impl Setup {
    fn of(s: &Saved) -> Self {
        let ch = &s.settings.ch;
        Setup {
            tdiv_idx: s.settings.tdiv_idx,
            vdiv_idx: [ch[0].vdiv_idx, ch[1].vdiv_idx],
            offset_div: [ch[0].offset_div, ch[1].offset_div],
            current: ch[1].current,
            spectrogram_span: s.spectrogram_span,
        }
    }

    /// What a scene wants, starting from what there is.
    fn wanted(scene: Scene, now: Setup) -> Setup {
        let tdiv = match scene {
            Scene::Standard => return now,
            Scene::Spectrogram => 2e-3,
            Scene::Eye | Scene::Jitter => 20e-6,
            Scene::Power => 20e-3,
            Scene::Counter | Scene::I2c | Scene::Spi => 50e-6,
            Scene::Uart => 1e-3,
            Scene::Bode | Scene::Probe | Scene::Mask | Scene::Search | Scene::Drift => 200e-6,
        };
        let mut want = Setup { tdiv_idx: nearest_tdiv(tdiv), ..now };
        match scene {
            // Up to 12.5 kHz across the picture, where the tones are.
            Scene::Spectrogram => want.spectrogram_span = 3,
            // The mains swings both ways, and CH2 is a current.
            Scene::Power => {
                let volt = VDIV.iter().position(|&v| v == 1.0).unwrap_or(now.vdiv_idx[0]);
                (want.vdiv_idx, want.offset_div, want.current) = ([volt; 2], [2.0, -2.0], true);
            }
            _ => {}
        }
        want
    }

    /// Change what is still as `from` has it into what `to` has: what the user has
    /// changed since is left alone.
    fn change(s: &mut Saved, from: Setup, to: Setup) {
        let now = Setup::of(s);
        if now.tdiv_idx == from.tdiv_idx {
            s.settings.tdiv_idx = to.tdiv_idx;
        }
        for c in 0..2 {
            if now.vdiv_idx[c] == from.vdiv_idx[c] {
                s.settings.ch[c].vdiv_idx = to.vdiv_idx[c];
            }
            if now.offset_div[c] == from.offset_div[c] {
                s.settings.ch[c].offset_div = to.offset_div[c];
            }
        }
        if now.current == from.current {
            s.settings.ch[1].current = to.current;
        }
        if now.spectrogram_span == from.spectrogram_span {
            s.spectrogram_span = to.spectrogram_span;
        }
    }
}

#[derive(Default)]
pub(super) struct Scenes {
    /// Off in tests that expect the standard signal.
    pub enabled: bool,
    /// The scenes of what is open, the one opened last at the end.
    open: Vec<Scene>,
    shown: Scene,
    /// The settings before the scene's, and the scene's.
    changed: Option<(Setup, Setup)>,
}

impl Scenes {
    /// Take the scene's changes out of settings about to be saved.
    pub(super) fn undo_in(&self, s: &mut Saved) {
        if let Some((before, applied)) = self.changed {
            Setup::change(s, applied, before);
        }
    }
}

impl OscApp {
    /// The scenes that what is open asks for.
    fn scenes_wanted(&self) -> Vec<Scene> {
        let decoding = match self.s.protocol {
            _ if !self.s.decode_on => None,
            Protocol::Uart => Some(Scene::Uart),
            Protocol::I2c => Some(Scene::I2c),
            Protocol::Spi => Some(Scene::Spi),
            _ => None,
        };
        // A sweep sets a generator of its own: the demo has none.
        let bode = self.show_bode && self.s.bode.source != bode_window::Source::Sweep;
        [
            (self.show_spectrogram, Scene::Spectrogram),
            (self.show_eye, Scene::Eye),
            (self.show_jitter, Scene::Jitter),
            (self.show_power, Scene::Power),
            (bode, Scene::Bode),
            (self.show_counter, Scene::Counter),
            (self.show_probe, Scene::Probe),
            (self.show_mask, Scene::Mask),
            (self.show_search, Scene::Search),
            (self.show_trend || self.show_logger, Scene::Drift),
        ]
        .into_iter()
        .filter_map(|(open, scene)| open.then_some(scene))
        .chain(decoding)
        .collect()
    }

    /// Choose the demo signal and its settings by what is open.
    pub(super) fn sync_demo_scene(&mut self) {
        if !self.scenes.enabled || self.auto.is_some() || self.selftest.running.is_some() {
            return;
        }
        // Only the demo signal: nothing is touched for a scope, a sound input or a file.
        let demo = self.opened.is_none() && self.frame.as_ref().is_some_and(|f| f.source == SourceKind::Demo);
        let wanted = if demo { self.scenes_wanted() } else { Vec::new() };
        // A file on screen has settings of its own, and a stopped screen is being looked
        // at: wait until the signal runs again.
        if self.opened.is_some() || !self.s.settings.running {
            return;
        }
        self.scenes.open.retain(|s| wanted.contains(s));
        for scene in wanted {
            if !self.scenes.open.contains(&scene) {
                self.scenes.open.push(scene);
            }
        }
        let scene = self.scenes.open.last().copied().unwrap_or_default();
        if scene == self.scenes.shown {
            return;
        }
        if let Some((before, applied)) = self.scenes.changed.take() {
            Setup::change(&mut self.s, applied, before);
        }
        if scene != Scene::Standard {
            let before = Setup::of(&self.s);
            let wanted = Setup::wanted(scene, before);
            Setup::change(&mut self.s, before, wanted);
            self.scenes.changed = Some((before, wanted));
            self.message = Some(tr("Demo signal and settings for this window; closing it puts them back.").into());
        } else {
            self.message = None;
        }
        self.scenes.shown = scene;
        *self.shared.demo_scene.lock().unwrap() = scene;
        self.reset_statistics();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> (egui::Context, OscApp) {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.scenes.enabled = true;
        (ctx, app)
    }

    fn until(app: &mut OscApp, ctx: &egui::Context, what: &str, holds: impl Fn(&OscApp) -> bool) {
        let started = Instant::now();
        while !holds(app) {
            assert!(started.elapsed().as_secs() < 20, "{what}");
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn each_window_gets_a_signal_it_can_read() {
        let (ctx, mut app) = app();
        app.show_counter = true;
        until(&mut app, &ctx, "the counter", |a| {
            a.counter.counter.total().is_some_and(|t| (t.hz - 12_500.0).abs() < 5.0)
        });
        app.show_counter = false;
        app.show_eye = true;
        until(&mut app, &ctx, "the eye", |a| a.eye.captures() > 3);
        app.show_eye = false;
        app.show_jitter = true;
        until(&mut app, &ctx, "jitter", |a| a.jitter.captures() > 3);
        app.show_jitter = false;
        app.show_power = true;
        until(&mut app, &ctx, "the mains", |a| {
            let found = a.frame.as_ref().and_then(|f| f.on_screen(0).map(|d| (d.1, f.dt)));
            found.and_then(|(d, dt)| crate::power::mains_frequency(d, dt)).is_some_and(|hz| (hz - 50.0).abs() < 1.0)
        });
        assert!(app.st().ch[1].current);
        app.show_power = false;
        app.close();
    }

    #[test]
    fn the_mask_test_fails_now_and_then_and_the_search_finds_glitches() {
        use crate::search::What;
        let (ctx, mut app) = app();
        app.show_mask = true;
        until(&mut app, &ctx, "the scene", |a| a.scenes.shown == Scene::Mask && a.stats.n > 3);
        app.make_mask();
        {
            let mut test = app.shared.mask.lock().unwrap();
            test.reset_counts();
            test.running = true;
        }
        until(&mut app, &ctx, "passes and a failure", |a| {
            let test = a.shared.mask.lock().unwrap();
            test.passed > 10 && test.failed > 0
        });
        app.shared.mask.lock().unwrap().running = false;
        app.show_mask = false;
        app.show_search = true;
        until(&mut app, &ctx, "the search scene", |a| a.scenes.shown == Scene::Search);
        // The mask's captures have the same settings and would stay: no runts in them.
        app.shared.timeline.lock().unwrap().clear();
        until(&mut app, &ctx, "the captures", |a| a.shared.timeline.lock().unwrap().marks().len() > 100);
        app.s.search.what = What::Runt;
        app.run_search();
        until(&mut app, &ctx, "the search", |a| !a.searching());
        assert!(!app.found.hits.is_empty(), "no runt found");
        app.close();
    }

    #[test]
    fn a_stopped_screen_is_left_alone() {
        let (ctx, mut app) = app();
        until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let before = Setup::of(&app.s);
        app.s.settings.running = false;
        app.show_power = true;
        let mut passes = 0;
        while passes < 5 {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            passes += 1;
        }
        assert_eq!(Setup::of(&app.s), before);
        app.s.settings.running = true;
        until(&mut app, &ctx, "the scene once it runs", |a| a.scenes.shown == Scene::Power);
        app.close();
    }

    #[test]
    fn the_decoders_read_the_demo_buses() {
        let (ctx, mut app) = app();
        app.s.decode_on = true;
        for (protocol, found) in [(Protocol::Uart, "Hello!"), (Protocol::I2c, "A5"), (Protocol::Spi, "A5 3C 0F")] {
            app.s.protocol = protocol;
            until(&mut app, &ctx, found, |a| a.decoded_text().iter().any(|t| t.contains(found)));
        }
        app.close();
    }

    /// The window's settings come back when it is closed, and are not saved.
    #[test]
    fn closing_the_window_puts_the_settings_back() {
        let (ctx, mut app) = app();
        until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let before = Setup::of(&app.s);
        app.show_power = true;
        until(&mut app, &ctx, "the scene", |a| Setup::of(&a.s) != before);
        let mut saved = app.s.clone();
        app.scenes.undo_in(&mut saved);
        assert_eq!(Setup::of(&saved), before);
        // What the user changes stays.
        app.s.settings.ch[0].offset_div = 1.0;
        app.show_power = false;
        until(&mut app, &ctx, "back", |a| a.st().tdiv_idx == before.tdiv_idx);
        assert_eq!(app.st().ch[0].offset_div, 1.0);
        assert!(!app.st().ch[1].current);
        app.close();
    }
}

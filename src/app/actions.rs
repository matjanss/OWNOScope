//! Auto set, file export, device log and screenshot mode.

use super::*;

impl OscApp {
    pub(super) fn auto_set(&mut self) {
        let meas = self.analysis.meas;
        let st = &mut self.s.settings;
        let mut lanes = Vec::new();
        for c in 0..2 {
            if st.ch[c].on {
                lanes.push(c);
            }
        }
        let n = lanes.len().max(1) as f64;
        for (k, &c) in lanes.iter().enumerate() {
            let Some(m) = meas[c] else { continue };
            let probe = st.ch[c].probe as f64;
            // Each visible channel gets its own band of the screen.
            let band = VDIVS / n * 0.75;
            let mut idx = VDIV.len() - 1;
            for (i, v) in VDIV.iter().enumerate() {
                if m.vpp / (v * probe) <= band {
                    idx = i;
                    break;
                }
            }
            st.ch[c].vdiv_idx = idx;
            let vd = VDIV[idx] * probe;
            let centre = VDIVS / 2.0 - (k as f64 + 0.5) * VDIVS / n;
            st.ch[c].offset_div = (centre - (m.vmax + m.vmin) / 2.0 / vd).clamp(-4.0, 4.0);
        }
        let src = st.trigger.source;
        if let Some(m) = meas[src].or(meas[0]).or(meas[1]) {
            st.trigger.level = (m.vmax + m.vmin) / 2.0;
            if let Some(p) = m.period {
                // About three periods across the screen.
                let want = 3.0 * p / HDIVS;
                let mut idx = TDIV.len() - 1;
                for (i, t) in TDIV.iter().enumerate() {
                    if *t >= want {
                        idx = i;
                        break;
                    }
                }
                st.tdiv_idx = idx;
            }
        }
        st.trigger.mode = TrigMode::Auto;
        st.running = true;
        self.reset_statistics();
    }

    pub(super) fn save_csv(&mut self) {
        let Some(f) = self.frame.clone() else {
            self.message = Some("Nothing captured yet.".into());
            return;
        };
        let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name("capture.csv").save_file()
        else {
            return;
        };
        let csv = export::to_csv(&f, self.st().t_left(), self.st().t_right());
        self.report_saved(&path, std::fs::write(&path, csv));
    }

    pub(super) fn load_reference(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).pick_file() else {
            return;
        };
        let loaded = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| export::from_csv(&text, *self.st()));
        match loaded {
            Ok(f) => {
                self.reference = Some(Arc::new(f));
                self.s.show_reference = true;
                self.message = Some(format!("Reference loaded from {}", path.display()));
            }
            Err(e) => self.message = Some(format!("Could not load {}: {e}", path.display())),
        }
    }

    pub(super) fn save_setup(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Setup", &["json"]).set_file_name("setup.json").save_file()
        else {
            return;
        };
        // The firmware file belongs to this computer, not to the measurement setup.
        let setup = Saved { firmware_override: None, ..self.s.clone() };
        let result =
            serde_json::to_string_pretty(&setup).map_err(std::io::Error::from).and_then(|t| std::fs::write(&path, t));
        self.report_saved(&path, result);
    }

    pub(super) fn load_setup(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Setup", &["json"]).pick_file() else {
            return;
        };
        match Saved::read(&path) {
            Ok(mut setup) => {
                setup.firmware_override = self.s.firmware_override.clone();
                setup.settings.running = true;
                self.s = setup;
                self.reset_statistics();
                self.message = Some(format!("Setup loaded from {}", path.display()));
            }
            Err(e) => self.message = Some(format!("Could not load {}: {e}", path.display())),
        }
    }

    pub(super) fn save_image(&mut self) {
        if let Some(path) =
            rfd::FileDialog::new().add_filter("PNG image", &["png"]).set_file_name("scope.png").save_file()
        {
            self.image_request = Some(path);
        }
    }

    pub(super) fn handle_image_request(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.image_request.take() {
            self.message = Some(format!("Saving {}", path.display()));
            request_image(ctx, path, None);
        }
    }

    fn report_saved(&mut self, path: &std::path::Path, result: std::io::Result<()>) {
        self.message = Some(match result {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save {}: {e}", path.display()),
        });
    }

    pub(super) fn log_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_log;
        egui::Window::new("Device log").open(&mut open).default_size([640.0, 360.0]).show(ctx, |ui| {
            let lines: Vec<String> = self.shared.log.lock().unwrap().iter().cloned().collect();
            ui.horizontal(|ui| {
                if ui.button("Copy all").clicked() {
                    ui.ctx().copy_text(lines.join("\n"));
                }
                if ui.button("Clear").clicked() {
                    self.shared.log.lock().unwrap().clear();
                }
                ui.label(
                    RichText::new("Send this text along when something with the scope doesn't work.").weak().small(),
                );
            });
            ui.separator();
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                for l in &lines {
                    ui.label(RichText::new(l).monospace().small());
                }
            });
        });
        self.show_log = open;
    }

    pub(super) fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.screenshot else { return };
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        if job.done.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        job.frames += 1;
        if job.frames >= 120 && !job.requested {
            job.requested = true;
            request_image(ctx, job.path.clone(), Some(job.done.clone()));
        }
    }
}

/// Write the next frame of the window to a PNG file.
fn request_image(ctx: &egui::Context, path: PathBuf, done: Option<Arc<std::sync::atomic::AtomicBool>>) {
    let ctx2 = ctx.clone();
    ctx.request_screenshot(move |img| {
        let [w, h] = img.size;
        let mut rgba = Vec::with_capacity(w * h * 4);
        for p in &img.pixels {
            rgba.extend_from_slice(&p.to_array());
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
            Ok(()) => eprintln!("screenshot saved to {}", path.display()),
            Err(e) => eprintln!("could not save screenshot: {e}"),
        }
        if let Some(done) = &done {
            done.store(true, Ordering::Relaxed);
        }
        ctx2.request_repaint();
    });
}

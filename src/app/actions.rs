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
        self.stats = Stats::default();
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
        let st = *self.st();
        let len = f.ch.iter().flatten().map(|d| d.len()).max().unwrap_or(0);
        let r = f.range(st.t_left(), st.t_right(), len);
        let mut out = String::from("time_s");
        for c in 0..2 {
            if f.ch[c].is_some() {
                out.push_str(&format!(",ch{}_V", c + 1));
            }
        }
        out.push('\n');
        for i in r {
            out.push_str(&format!("{:.9e}", f.t0 + i as f64 * f.dt));
            for c in 0..2 {
                if let Some(d) = &f.ch[c] {
                    out.push_str(&format!(",{:.5}", d.get(i).copied().unwrap_or(f32::NAN)));
                }
            }
            out.push('\n');
        }
        self.message = Some(match std::fs::write(&path, out) {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save: {e}"),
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
            let path = job.path.clone();
            let done = job.done.clone();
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
                done.store(true, Ordering::Relaxed);
                ctx2.request_repaint();
            });
        }
    }
}

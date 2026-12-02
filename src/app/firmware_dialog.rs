//! Asking for, and downloading, the FPGA firmware.

use super::ui_kit;
use super::*;
use crate::lang::tr;

impl OscApp {
    pub(super) fn pick_firmware(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("FPGA bitstream", &["bin"]).pick_file() {
            self.s.firmware_override = Some(p);
            *self.shared.firmware.lock().unwrap() = self.s.firmware_override.clone();
        }
    }

    pub(super) fn start_download(&mut self, generation: u32, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.shared.log(format!("downloading the firmware for board generation {generation}"));
        std::thread::spawn(move || {
            let _ = tx.send(firmware::download(generation));
            ctx.request_repaint();
        });
        self.download = Some(rx);
        self.download_error = None;
    }

    pub(super) fn poll_download(&mut self) {
        let Some(rx) = &self.download else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(tr("the download stopped unexpectedly").into()),
        };
        self.download = None;
        match result {
            // The acquisition thread notices the file and connects by itself.
            Ok(path) => self.shared.log(format!("firmware saved to {}", path.display())),
            Err(e) => {
                self.shared.log(e.clone());
                self.download_error = Some(e);
            }
        }
    }

    /// Ask before downloading anything.
    pub(super) fn firmware_dialog(&mut self, ctx: &egui::Context) {
        self.poll_download();
        let Status::NeedFirmware(generation) = *self.shared.status.lock().unwrap() else {
            self.firmware_dismissed = false;
            self.download_error = None;
            return;
        };
        if self.firmware_dismissed {
            return;
        }
        let Some(img) = firmware::image(generation) else { return };
        let busy = self.download.is_some();
        let (mut download, mut choose, mut cancel) = (false, false, false);
        let pal = self.ui_pal();
        let modal =
            ui_kit::dialog(ctx, egui::Id::unique("firmware"), 520.0, tr("Download the scope's firmware?"), |ui| {
                ui.label(tr("The scope needs an FPGA firmware image each time it is powered on. The image is \
                 OWON's and is not included in OWNO Scope. It can be downloaded once from \
                 FlorentBR's OWON-VDS1022 repository on GitHub and is then kept on this computer."));
                ui.add_space(6.0);
                ui_kit::group(ui, pal, |ui| {
                    ui_kit::form(ui, "fwinfo", |ui| {
                        ui_kit::name(ui, pal, tr("File"));
                        ui.label(format!("{} ({} kB)", img.name, img.size.div_ceil(1000)));
                        ui.end_row();
                        ui_kit::name(ui, pal, tr("From"));
                        ui.hyperlink_to("github.com/florentbr/OWON-VDS1022", img.url()).on_hover_text(img.url());
                        ui.end_row();
                        if let Some(dir) = firmware::cache_dir() {
                            ui_kit::name(ui, pal, tr("Saved in"));
                            ui.add(
                                egui::Label::new(RichText::new(dir.display().to_string()).monospace().small()).wrap(),
                            );
                            ui.end_row();
                        }
                    });
                });
                if let Some(e) = &self.download_error {
                    ui.add_space(6.0);
                    ui.colored_label(self.ui_pal().error, e);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if busy {
                        ui.spinner();
                        ui.label(tr("Downloading…"));
                    } else {
                        let label = if self.download_error.is_some() { tr("Try again") } else { tr("Download") };
                        download = ui.button(RichText::new(label).semibold()).clicked();
                        choose =
                            ui.button(tr("Choose file…")).on_hover_text(tr("Use an image you already have")).clicked();
                    }
                    cancel = ui.button(if busy { tr("Hide") } else { tr("Cancel") }).clicked();
                });
            });
        if download {
            self.start_download(generation, ctx);
        }
        if choose {
            self.pick_firmware();
        }
        if cancel || modal.should_close() {
            self.firmware_dismissed = true;
        }
    }
}

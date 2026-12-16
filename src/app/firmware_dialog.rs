//! Asking for, and downloading, the FPGA firmware.

use super::ui_kit;
use super::*;
use crate::lang::tr;

/// Fetching the firmware.
#[derive(Default)]
pub(super) struct State {
    pub(super) download: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    pub(super) error: Option<String>,
}

impl OscApp {
    pub(super) fn pick_firmware(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("FPGA bitstream", &["bin"]).pick_file() {
            self.s.firmware_override = Some(p);
            self.core().send(Command::Firmware(self.s.firmware_override.clone()));
        }
    }

    pub(super) fn start_download(&mut self, request: firmware::Request, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.core().log(format!("downloading {} from {}", request.name, request.url));
        std::thread::spawn(move || {
            let _ = tx.send(firmware::download(&request));
            ctx.request_repaint();
        });
        self.fetch.download = Some(rx);
        self.fetch.error = None;
    }

    pub(super) fn poll_download(&mut self) {
        let Some(rx) = &self.fetch.download else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(tr("the download stopped unexpectedly").into()),
        };
        self.fetch.download = None;
        match result {
            // The acquisition thread notices the file and connects by itself.
            Ok(path) => self.core().log(format!("firmware saved to {}", path.display())),
            Err(e) => {
                self.core().log(e.clone());
                self.fetch.error = Some(e);
            }
        }
    }

    /// Ask before downloading anything.
    pub(super) fn firmware_dialog(&mut self, ctx: &egui::Context) {
        self.poll_download();
        let Status::NeedFirmware(request) = self.status() else {
            self.firmware_dismissed = false;
            self.fetch.error = None;
            return;
        };
        if self.firmware_dismissed {
            return;
        }
        let busy = self.fetch.download.is_some();
        let (mut download, mut choose, mut cancel) = (false, false, false);
        let pal = self.ui_pal();
        let modal =
            ui_kit::dialog(ctx, egui::Id::unique("firmware"), 520.0, tr("Download the scope's firmware?"), |ui| {
                ui.label(tr("The scope needs a firmware file that is not included in OWNO Scope: it belongs to \
                 the scope's maker. It can be downloaded once from the address below and is then kept on \
                 this computer."));
                ui.add_space(6.0);
                ui_kit::group(ui, pal, |ui| {
                    ui_kit::form(ui, "fwinfo", |ui| {
                        ui_kit::name(ui, pal, tr("File"));
                        ui.label(format!("{} ({} kB)", request.name, request.size.div_ceil(1000)));
                        ui.end_row();
                        ui_kit::name(ui, pal, tr("From"));
                        ui.hyperlink_to(short_address(&request.url), &request.url).on_hover_text(&request.url);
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
                if let Some(e) = &self.fetch.error {
                    ui.add_space(6.0);
                    ui.colored_label(self.ui_pal().error, e);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if busy {
                        ui.spinner();
                        ui.label(tr("Downloading…"));
                    } else {
                        let label = if self.fetch.error.is_some() { tr("Try again") } else { tr("Download") };
                        download = ui.button(RichText::new(label).semibold()).clicked();
                        choose =
                            ui.button(tr("Choose file…")).on_hover_text(tr("Use an image you already have")).clicked();
                    }
                    cancel = ui.button(if busy { tr("Hide") } else { tr("Cancel") }).clicked();
                });
            });
        if download {
            self.start_download(request, ctx);
        }
        if choose {
            self.pick_firmware();
        }
        if cancel || modal.should_close() {
            self.firmware_dismissed = true;
        }
    }
}

/// The start of an address, as far as it says whose it is:
/// `raw.githubusercontent.com/florentbr/OWON-VDS1022` for a file deep in that repository.
fn short_address(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split('/').take(3).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_are_shortened_to_whose_they_are() {
        assert_eq!(
            super::short_address("https://raw.githubusercontent.com/florentbr/OWON-VDS1022/a21cee/fwr/V5.bin"),
            "raw.githubusercontent.com/florentbr/OWON-VDS1022"
        );
        assert_eq!(super::short_address("https://example.com/x.bin"), "example.com/x.bin");
    }
}

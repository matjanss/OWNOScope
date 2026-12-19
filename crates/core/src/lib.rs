//! OWNO Scope without a window: the session and engine that capture, the stores, the
//! procedures (auto set, self test, sweep), the settings, the virtual devices (demo
//! signal, sound input) and the signal toolkit. Front ends (the window, the SCPI
//! server, MCP, the command line) reach it through `acquisition::Core`
//! (ARCHITECTURE.md); nothing here draws or knows egui.

pub mod acquisition;
pub mod analysis;
pub mod autorange;
pub mod autoset;
pub mod beep;
pub mod bode;
pub mod calibration;
pub mod charge;
pub mod convert;
pub mod correction;
pub mod counter;
pub mod data_folder;
pub mod declog;
pub mod decode;
pub mod demo;
pub mod devices;
pub mod edit;
pub mod ess;
pub mod ess_run;
pub mod export;
pub mod eye;
pub mod firmware;
pub mod formula;
pub mod hunt;
pub mod identify;
pub mod impedance;
pub mod jitter;
pub mod levels;
pub mod limits;
pub mod logger;
pub mod mask;
pub mod measure;
pub mod persistence;
pub mod phosphor;
pub mod picture;
pub mod power;
pub mod probecomp;
pub mod processing;
pub mod recent;
pub mod report;
pub mod search;
pub mod selftest;
pub mod settings;
pub mod setup;
pub mod signal_files;
pub mod softtrig;
pub mod sound;
pub mod source_cal;
pub mod spectrogram;
pub mod spectrum;
pub mod stimulus;
pub mod stream;
pub mod surface;
pub mod sweep;
#[cfg(any(test, feature = "testing"))]
pub mod testutil;
pub mod timeline;
pub mod timeline_search;
pub mod tones;
pub mod tracking;
pub mod ts_params;
pub mod vds1022;
pub mod vendor;

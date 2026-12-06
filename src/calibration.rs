//! Calibration, kept in the user's folder per scope; the scope's own flash is only read.
//! The procedures and the values they find are the driver's
//! (`ownoscope_instruments::owon_vds::calibration`); where they are kept is here.

use std::path::{Path, PathBuf};

use serde::Serialize;

pub use ownoscope_instruments::owon_vds::calibration::*;

/// The file with the amplification values of the scope with this serial number.
pub fn gain_path(serial: &str) -> Option<PathBuf> {
    path(serial).map(|p| p.with_file_name(format!("gain-{}", p.file_name().unwrap_or_default().to_string_lossy())))
}

/// `Ok(None)` when there is no file: the factory values are in use.
pub fn load_gains(file: &Path) -> Result<Option<Gains>, String> {
    read_json(file)
}

pub fn save_gains(file: &Path, gains: &Gains) -> Result<(), String> {
    write_json(file, gains)
}

/// The file that holds the calibration of the scope with this serial number.
pub fn path(serial: &str) -> Option<PathBuf> {
    eframe::storage_dir("OWNOScope").map(|d| d.join(file_name(serial)))
}

fn file_name(serial: &str) -> String {
    let safe: String = serial.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    format!("calibration-{safe}.json")
}

/// `Ok(None)` when there is no file: the factory values are in use.
pub fn load(file: &Path) -> Result<Option<Zeros>, String> {
    read_json(file)
}

fn read_json<T: serde::de::DeserializeOwned>(file: &Path) -> Result<Option<T>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {}: {e}", file.display())),
    };
    serde_json::from_str(&text).map(Some).map_err(|e| format!("could not read {}: {e}", file.display()))
}

pub fn save(file: &Path, zeros: &Zeros) -> Result<(), String> {
    write_json(file, zeros)
}

fn write_json<T: Serialize>(file: &Path, values: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(values).map_err(|e| e.to_string())?;
    let part = file.with_extension("part");
    file.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&part, text))
        .and_then(|_| std::fs::rename(&part, file))
        .map_err(|e| format!("could not save {}: {e}", file.display()))
}

/// Forget the calibration. Nothing to forget is fine.
pub fn remove(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("could not delete {}: {e}", file.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gains_are_kept_beside_the_zero_values() {
        let file = gain_path("VDS1022I1").unwrap();
        assert_eq!(file.file_name().unwrap(), "gain-calibration-VDS1022I1.json");
        let dir = std::env::temp_dir().join(format!("ownoscope-gain-{}", std::process::id()));
        let file = dir.join("gain.json");
        let mut gains: Gains = Default::default();
        gains[1][7] = Some(840);
        save_gains(&file, &gains).unwrap();
        assert_eq!(load_gains(&file), Ok(Some(gains)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn kept_per_scope_in_a_file() {
        assert_eq!(file_name("VDS1022I 18/09:215"), "calibration-VDS1022I1809215.json");
        let dir = std::env::temp_dir().join(format!("ownoscope-cal-{}", std::process::id()));
        let file = dir.join(file_name("test"));
        assert_eq!(load(&file), Ok(None));
        let mut zeros = Zeros { comp: [[2000; 10]; 2], ampl: [[150; 10]; 2] };
        zeros.comp[1][3] = 1980;
        save(&file, &zeros).unwrap();
        assert_eq!(load(&file), Ok(Some(zeros)));
        std::fs::write(&file, "{}").unwrap();
        assert!(load(&file).is_err());
        remove(&file).unwrap();
        remove(&file).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}

//! Calibration, kept in the user's folder per scope; the scope's own flash is only read.
//! The procedures, the values they find and the names of their files are the driver's
//! (`ownoscope_instruments::owon_vds::calibration`); the folder they are kept in is
//! here, and the session hands it to the driver as its device store.

use std::path::PathBuf;

pub use ownoscope_instruments::owon_vds::calibration::*;

/// Where the calibration files are kept: the device store of the VDS1022.
pub fn folder() -> Option<PathBuf> {
    eframe::storage_dir("OWNOScope")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ownoscope_instruments::driver::{DeviceStore, FolderStore};

    #[test]
    fn kept_per_scope_under_the_names_they_have_always_had() {
        assert_eq!(zeros_file("VDS1022I 18/09:215"), "calibration-VDS1022I1809215.json");
        assert_eq!(gains_file("VDS1022I1"), "gain-calibration-VDS1022I1.json");
        // A file written before the driver kept them is read as it is.
        let folder = std::env::temp_dir().join(format!("ownoscope-cal-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let zeros = Zeros { comp: [[2000; 10]; 2], ampl: [[150; 10]; 2] };
        std::fs::write(folder.join(zeros_file("test")), serde_json::to_string_pretty(&zeros).unwrap()).unwrap();
        let store = FolderStore { folder: folder.clone() };
        let data = store.read(&zeros_file("test")).unwrap().unwrap();
        assert_eq!(serde_json::from_slice::<Zeros>(&data).unwrap(), zeros);
        std::fs::remove_dir_all(folder).unwrap();
    }
}

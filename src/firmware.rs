//! The scope's FPGA images. They are OWON's, so they are not part of OWNO Scope:
//! when the user agrees, one is downloaded from FlorentBR's repository, checked
//! against a known SHA-256 and kept in the user's data folder. Which images there are
//! is the driver's (`ownoscope_instruments::owon_vds::firmware`).

use std::path::{Path, PathBuf};
use std::time::Duration;

pub use ownoscope_instruments::owon_vds::firmware::{Bitstream, Image, image};

/// Folder the downloaded images are kept in.
pub fn cache_dir() -> Option<PathBuf> {
    eframe::storage_dir("OWNOScope").map(|d| d.join("firmware"))
}

/// The image to upload: the user's own file if one is chosen, else the downloaded
/// one. `Ok(None)` means it still has to be downloaded.
pub fn load(generation: u32, override_file: Option<&Path>) -> Result<Option<Bitstream>, String> {
    if let Some(p) = override_file {
        let data = std::fs::read(p).map_err(|e| format!("could not read {}: {e}", p.display()))?;
        return Ok(Some(Bitstream { name: p.display().to_string(), data }));
    }
    let img = image(generation).ok_or_else(|| format!("no FPGA firmware known for board generation {generation}"))?;
    Ok(cache_dir().and_then(|d| cached(img, &d)))
}

/// A damaged or unreadable cache file counts as absent, so it is fetched again.
fn cached(img: &Image, dir: &Path) -> Option<Bitstream> {
    let data = std::fs::read(dir.join(img.name)).ok()?;
    img.verify(&data).ok()?;
    Some(Bitstream { name: img.name.to_string(), data })
}

/// Download one image, verify it and store it. Blocks until done.
pub fn download(generation: u32) -> Result<PathBuf, String> {
    let img = image(generation).ok_or_else(|| format!("no FPGA firmware known for board generation {generation}"))?;
    let dir = cache_dir().ok_or("no folder to store the firmware in")?;
    let data = fetch(img)?;
    store(img, &dir, &data)
}

fn fetch(img: &Image) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(60))).build().into();
    let data = agent
        .get(img.url())
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(img.size as u64 + 1).read_to_vec())
        .map_err(|e| format!("download failed: {e}"))?;
    img.verify(&data)?;
    Ok(data)
}

fn store(img: &Image, dir: &Path, data: &[u8]) -> Result<PathBuf, String> {
    let path = dir.join(img.name);
    let part = path.with_extension("part");
    std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(&part, data))
        .and_then(|_| std::fs::rename(&part, &path))
        .map_err(|e| format!("could not save {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ownoscope_instruments::owon_vds::firmware::images;

    #[test]
    fn a_damaged_file_is_fetched_again() {
        let img = image(1).unwrap();
        let dir = std::env::temp_dir().join(format!("ownoscope-test-{}", std::process::id()));
        store(img, &dir, &vec![0; img.size]).unwrap();
        assert!(cached(img, &dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Needs the network: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn all_images_download_and_verify() {
        for img in images() {
            fetch(img).unwrap();
        }
    }
}

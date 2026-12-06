//! Firmware a device asks for (`driver::Request`): its maker's, so not part of OWNO
//! Scope. When the user agrees, it is downloaded from where the driver says, checked
//! against the SHA-256 the driver gives and kept in the user's data folder under its
//! own name. Which files exist is the driver's (for the VDS1022:
//! `ownoscope_instruments::owon_vds::firmware`).

use std::path::{Path, PathBuf};
use std::time::Duration;

pub use ownoscope_instruments::driver::Request;

/// Folder the downloaded images are kept in.
pub fn cache_dir() -> Option<PathBuf> {
    eframe::storage_dir("OWNOScope").map(|d| d.join("firmware"))
}

/// The file to upload: the user's own if one is chosen, else the downloaded one.
/// `Ok(None)` means it still has to be downloaded.
pub fn load(request: &Request, override_file: Option<&Path>) -> Result<Option<Vec<u8>>, String> {
    if let Some(p) = override_file {
        return std::fs::read(p).map(Some).map_err(|e| format!("could not read {}: {e}", p.display()));
    }
    Ok(cache_dir().and_then(|d| cached(request, &d)))
}

/// A damaged or unreadable cache file counts as absent, so it is fetched again.
fn cached(request: &Request, dir: &Path) -> Option<Vec<u8>> {
    let data = std::fs::read(dir.join(file_name(request).ok()?)).ok()?;
    request.verify(&data).ok()?;
    Some(data)
}

/// The name it is kept under: the driver's, as long as it is a plain one.
fn file_name(request: &Request) -> Result<&str, String> {
    let name = request.name.as_str();
    match !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\']) {
        true => Ok(name),
        false => Err(format!("not a plain file name: {name:?}")),
    }
}

/// Download the file, check it and keep it. Blocks until done.
pub fn download(request: &Request) -> Result<PathBuf, String> {
    let dir = cache_dir().ok_or("no folder to store the firmware in")?;
    let data = fetch(request)?;
    store(request, &dir, &data)
}

fn fetch(request: &Request) -> Result<Vec<u8>, String> {
    if !request.url.starts_with("https://") {
        return Err(format!("not downloaded: {} is not an https address", request.url));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(60))).build().into();
    let data = agent
        .get(&request.url)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(request.size as u64 + 1).read_to_vec())
        .map_err(|e| format!("download failed: {e}"))?;
    request.verify(&data)?;
    Ok(data)
}

fn store(request: &Request, dir: &Path, data: &[u8]) -> Result<PathBuf, String> {
    let path = dir.join(file_name(request)?);
    let part = path.with_extension("part");
    std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(&part, data))
        .and_then(|_| std::fs::rename(&part, &path))
        .map_err(|e| format!("could not save {}: {e}", path.display()))?;
    Ok(path)
}

/// The request for one of the VDS1022's images, as its driver makes it.
#[cfg(test)]
pub fn vds_request(img: &ownoscope_instruments::owon_vds::firmware::Image) -> Request {
    Request { name: img.name.into(), size: img.size, sha256: img.sha256().into(), url: img.url(), why: String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ownoscope_instruments::owon_vds::firmware::images;

    #[test]
    fn a_damaged_file_is_fetched_again() {
        let request = vds_request(&images()[0]);
        let dir = std::env::temp_dir().join(format!("ownoscope-test-{}", std::process::id()));
        store(&request, &dir, &vec![0; request.size]).unwrap();
        assert!(cached(&request, &dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
        for bad in ["", "../x", "a/b", ".hidden"] {
            assert!(file_name(&Request { name: bad.into(), ..request.clone() }).is_err(), "{bad}");
        }
    }

    /// Needs the network: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn all_images_download_and_verify() {
        for img in images() {
            fetch(&vds_request(img)).unwrap();
        }
    }
}

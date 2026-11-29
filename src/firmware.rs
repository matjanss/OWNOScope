//! The scope's FPGA images. They are OWON's, so they are not part of OWNO Scope:
//! when the user agrees, one is downloaded from FlorentBR's repository, checked
//! against a known SHA-256 and kept in the user's data folder.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// The commit the images are fetched from, so they cannot change under us.
const BASE_URL: &str =
    "https://raw.githubusercontent.com/florentbr/OWON-VDS1022/a21cee14fc0807ce804657a26772784c4e47b5ef/fwr";

pub struct Image {
    /// Board generation the image belongs to.
    pub generation: u32,
    pub name: &'static str,
    pub size: usize,
    sha256: &'static str,
}

#[rustfmt::skip]
const IMAGES: [Image; 5] = [
    Image { generation: 1, name: "VDS1022_FPGAV1_V3.9.bin", size: 149_554,
        sha256: "9898834c365f25a6640ea477d1720a184ee47438507804108ea82dbcbaede73d" },
    Image { generation: 2, name: "VDS1022_FPGAV2_V4.1.bin", size: 169_216,
        sha256: "a23a936b31f261475f2fcb0a0c9d2f282ed77173c8e8ca7526bfc2d750f3a9ad" },
    Image { generation: 3, name: "VDS1022_FPGAV3_gaoyun.bin", size: 221_368,
        sha256: "80de68eee9f2ef9528e1546f9eb97af6e133a4b7b15f116a7b3d31748fd7b5e3" },
    Image { generation: 4, name: "VDS1022_FPGAV4_gaoyun.bin", size: 221_368,
        sha256: "bdc3afda92035466d94f4cde4b5f19312519e26589845a91a0c6e31cb3835f7b" },
    Image { generation: 5, name: "VDS1022_FPGAV5_gaoyun.bin", size: 221_368,
        sha256: "fee10ba8066487b4cbeb7cf7973969033af85d63c755b65298809fa1412a34e1" },
];

impl Image {
    pub fn url(&self) -> String {
        format!("{BASE_URL}/{}", self.name)
    }

    fn verify(&self, data: &[u8]) -> Result<(), String> {
        let hash: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        if data.len() == self.size && hash == self.sha256 {
            Ok(())
        } else {
            Err(format!("{} does not match the expected file ({} bytes, SHA-256 {hash})", self.name, data.len()))
        }
    }
}

pub fn image(generation: u32) -> Option<&'static Image> {
    IMAGES.iter().find(|i| i.generation == generation)
}

/// Folder the downloaded images are kept in.
pub fn cache_dir() -> Option<PathBuf> {
    eframe::storage_dir("OWNOScope").map(|d| d.join("firmware"))
}

/// A bitstream ready to upload.
pub struct Bitstream {
    pub name: String,
    pub data: Vec<u8>,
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

    #[test]
    fn every_generation_has_an_image() {
        for g in 1..=5 {
            assert_eq!(image(g).unwrap().generation, g);
        }
        assert!(image(6).is_none());
    }

    #[test]
    fn wrong_data_is_rejected() {
        let img = image(1).unwrap();
        assert!(img.verify(&[]).is_err());
        assert!(img.verify(&vec![0; img.size]).is_err());
        let dir = std::env::temp_dir().join(format!("ownoscope-test-{}", std::process::id()));
        store(img, &dir, &vec![0; img.size]).unwrap();
        assert!(cached(img, &dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Needs the network: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn all_images_download_and_verify() {
        for img in &IMAGES {
            fetch(img).unwrap();
        }
    }
}

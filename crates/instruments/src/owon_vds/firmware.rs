//! The scope's FPGA images: which one each board generation takes, where it can be
//! fetched and its SHA-256. They are OWON's, so they are not part of OWNO Scope: the
//! program downloads one when the user agrees, and keeps it.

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
    /// Its SHA-256, in lower-case hexadecimal.
    pub fn sha256(&self) -> &'static str {
        self.sha256
    }

    pub fn url(&self) -> String {
        format!("{BASE_URL}/{}", self.name)
    }

    /// Whether `data` is this image.
    pub fn verify(&self, data: &[u8]) -> Result<(), String> {
        let hash: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        if data.len() == self.size && hash == self.sha256 {
            Ok(())
        } else {
            Err(format!("{} does not match the expected file ({} bytes, SHA-256 {hash})", self.name, data.len()))
        }
    }
}

/// Every image known.
pub fn images() -> &'static [Image] {
    &IMAGES
}

pub fn image(generation: u32) -> Option<&'static Image> {
    IMAGES.iter().find(|i| i.generation == generation)
}

/// A bitstream ready to upload.
pub struct Bitstream {
    pub name: String,
    pub data: Vec<u8>,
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
    }
}

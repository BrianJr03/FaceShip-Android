//! The HD texture pack: how a game texture is named in it, and the files it is stored as.
//!
//! The pack holds an upscaled copy of textures from the player's own game files, built by
//! `sb4 hd-pack`. Each copy is found by a key computed from the original texture exactly as the
//! console's GPU reads it (format, size and the bytes of its largest level), so the game and the
//! launcher find it wherever the texture sits in memory or on disc.
//!
//! Each texture is one DDS file named `<key as 16 hex digits>.dds`, holding BC7 blocks (or plain
//! RGBA8) with a full chain of mip levels.

pub mod community;
pub mod dds;
pub mod dolphin;
pub mod dump;

use std::path::{Path, PathBuf};

/// The pack's own layout version; a pack built with a different one is rebuilt.
/// 2: mip chains no longer than the texture's size allows.
/// 3: copies kept true to the originals' colours and grain; the original's own levels from its
///    size down; copies the network redrew left out.
pub const PACK_VERSION: u32 = 3;

/// Each side of a texture is this many times larger in the pack.
pub const SCALE: u32 = 4;

/// Levels of detail the larger copy adds at the top of the mip chain (log2 of [`SCALE`]).
pub const EXTRA_LEVELS: u32 = 2;

/// How many mip levels a texture of this size can have, down to 1x1.
pub fn mip_chain_length(width: u32, height: u32) -> u32 {
    32 - width.max(height).max(1).leading_zeros()
}

/// The key a texture is stored under: a 64-bit XXH3 hash of its format, size, the bytes of its
/// largest level and, for paletted formats, the palette's format and entries.
pub fn texture_key(format: u32, width: u32, height: u32, base_level: &[u8], palette: Option<(u32, &[u8])>) -> u64 {
    let mut h = xxhash_rust::xxh3::Xxh3::new();
    h.update(b"sb4-hd-texture");
    h.update(&format.to_le_bytes());
    h.update(&width.to_le_bytes());
    h.update(&height.to_le_bytes());
    if let Some((palette_format, entries)) = palette {
        h.update(&palette_format.to_le_bytes());
        h.update(&(entries.len() as u32).to_le_bytes());
        h.update(entries);
    }
    h.update(base_level);
    h.digest()
}

/// The file a texture's copy is stored in, inside the pack folder.
pub fn file_name(key: u64) -> String {
    format!("{key:016x}.dds")
}

/// The manifest file the pack builder writes last; a pack folder without it is incomplete.
pub const MANIFEST: &str = "pack.toml";

/// Where the pack lives for a checkout: `<checkout>/hd/pack`.
pub fn pack_dir_in_checkout(checkout: &Path) -> PathBuf {
    checkout.join("hd").join("pack")
}

/// What a finished pack says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub version: u32,
    /// The upscaling model it was built with.
    pub model: String,
    pub textures: usize,
}

impl Manifest {
    pub fn to_text(&self) -> String {
        format!(
            "# HD texture pack, built by sb4-hd-pack from the game's own textures.\nversion = {}\nmodel = \"{}\"\ntextures = {}\n",
            self.version, self.model, self.textures
        )
    }

    pub fn parse(text: &str) -> Option<Manifest> {
        let mut version = None;
        let mut model = None;
        let mut textures = None;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "version" => version = value.parse().ok(),
                "model" => model = Some(value.trim_matches('"').to_string()),
                "textures" => textures = value.parse().ok(),
                _ => {}
            }
        }
        Some(Manifest { version: version?, model: model?, textures: textures? })
    }
}

/// The manifest of a finished pack of this layout version; `None` when the folder holds no
/// finished pack, or one built for another version.
pub fn read_manifest(pack: &Path) -> Option<Manifest> {
    let manifest = Manifest::parse(&std::fs::read_to_string(pack.join(MANIFEST)).ok()?)?;
    (manifest.version == PACK_VERSION).then_some(manifest)
}

/// Whether a folder holds a finished pack of this layout version.
pub fn is_complete(pack: &Path) -> bool {
    read_manifest(pack).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_depends_on_every_part() {
        let base = [1u8, 2, 3, 4];
        let k = texture_key(14, 8, 8, &base, None);
        assert_eq!(k, texture_key(14, 8, 8, &base, None));
        assert_ne!(k, texture_key(1, 8, 8, &base, None));
        assert_ne!(k, texture_key(14, 16, 4, &base, None));
        assert_ne!(k, texture_key(14, 8, 8, &[1, 2, 3, 5], None));
        assert_ne!(k, texture_key(14, 8, 8, &base, Some((0, &[]))));
        assert_ne!(texture_key(9, 8, 8, &base, Some((0, &[0, 1]))), texture_key(9, 8, 8, &base, Some((1, &[0, 1]))));
    }

    #[test]
    fn manifest_round_trip() {
        let m = Manifest { version: PACK_VERSION, model: "pbrify-v4".into(), textures: 3400 };
        assert_eq!(Manifest::parse(&m.to_text()), Some(m));
        assert_eq!(Manifest::parse("version = 1\n"), None);
    }

    #[test]
    fn key_is_stable() {
        // The pack on disk is found by these values; changing the hash orphans every pack.
        assert_eq!(file_name(texture_key(0, 1, 1, &[0; 32], None)).len(), 20);
        assert_eq!(texture_key(0, 1, 1, &[0; 32], None), 0x9038_f1ed_c393_307a);
    }
}

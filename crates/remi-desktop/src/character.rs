//! A character mod is a local TOML manifest and a set of images in the same directory.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use remi_core::state::PetState;
use serde::{Deserialize, Serialize};
use tauri::image::Image;
use tauri::{State, ipc::Response};

use crate::config::Config;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    default: String,
    icon: Option<String>,
    #[serde(default)]
    color_when_offline: bool,
    #[serde(default)]
    poses: HashMap<PetState, String>,
}

pub struct Package {
    dir: PathBuf,
    manifest: Manifest,
}

type Selected = Option<Result<Package, String>>;

fn simple_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn valid_image_name(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| simple_name(stem) && matches!(ext, "png" | "gif" | "webp"))
}

// Resolve symlinks as well as literal path separators before reading any package file.
fn local_file(dir: &Path, name: &str, limit: u64) -> Result<Vec<u8>, String> {
    let path = dir
        .join(name)
        .canonicalize()
        .map_err(|e| format!("{name}: {e}"))?;
    if !path.starts_with(dir) || !path.is_file() {
        return Err(format!("{name} must be a file inside the character mod"));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("reading {name}: {e}"))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{name} exceeds the {limit}-byte limit"));
    }
    Ok(bytes)
}

impl Package {
    pub fn load(id: &str) -> Result<Self, String> {
        let mods = Config::path()
            .ok_or("no config directory")?
            .with_file_name("mods");
        Self::load_from(&mods, id)
    }

    fn load_from(mods: &Path, id: &str) -> Result<Self, String> {
        if !simple_name(id) {
            return Err(
                "character_mod must be a directory name using A-Z, a-z, 0-9, '-' or '_'".into(),
            );
        }
        let mods = mods
            .canonicalize()
            .map_err(|e| format!("{}: {e}", mods.display()))?;
        let dir = mods
            .join(id)
            .canonicalize()
            .map_err(|e| format!("character mod {id}: {e}"))?;
        if !dir.starts_with(&mods) || dir == mods {
            return Err("character mod must be inside the mods directory".into());
        }
        let bytes = local_file(&dir, "mod.toml", 16 * 1024)?;
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        let manifest: Manifest = toml::from_str(text).map_err(|e| format!("{id}/mod.toml: {e}"))?;
        for name in std::iter::once(&manifest.default).chain(manifest.poses.values()) {
            if !valid_image_name(name) {
                return Err(format!("invalid character image filename: {name}"));
            }
        }
        Ok(Self { dir, manifest })
    }

    fn image(&self, name: &str) -> Result<Vec<u8>, String> {
        if name != self.manifest.default && !self.manifest.poses.values().any(|pose| pose == name) {
            return Err("image is not declared by the character mod".into());
        }
        local_file(&self.dir, name, 8 * 1024 * 1024)
    }

    pub fn icon(&self) -> Result<Option<Image<'static>>, String> {
        let Some(name) = self.manifest.icon.as_deref() else {
            return Ok(None);
        };
        if !name.strip_suffix(".png").is_some_and(simple_name) {
            return Err(format!("invalid character icon filename: {name}"));
        }
        let bytes = local_file(&self.dir, name, 8 * 1024 * 1024)?;
        let mut reader =
            image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(2048);
        limits.max_image_height = Some(2048);
        reader.limits(limits);
        let icon = reader
            .decode()
            .map_err(|e| format!("decoding {name}: {e}"))?;
        // Native shells expect a square icon. Preserve a wide portrait's proportions and alpha.
        const EDGE: u32 = 64;
        let portrait = icon
            .resize(EDGE, EDGE, image::imageops::FilterType::Lanczos3)
            .into_rgba8();
        let mut square = image::RgbaImage::new(EDGE, EDGE);
        let x = (EDGE - portrait.width()) / 2;
        let y = (EDGE - portrait.height()) / 2;
        image::imageops::replace(&mut square, &portrait, x.into(), y.into());
        Ok(Some(Image::new_owned(square.into_raw(), EDGE, EDGE)))
    }
}

#[tauri::command]
pub fn character_manifest(selected: State<'_, Selected>) -> Result<Option<Manifest>, String> {
    selected
        .inner()
        .as_ref()
        .map(|p| p.as_ref().map(|p| p.manifest.clone()).map_err(Clone::clone))
        .transpose()
}

#[tauri::command(async)]
pub fn character_image(selected: State<'_, Selected>, name: String) -> Result<Response, String> {
    let package = selected
        .inner()
        .as_ref()
        .ok_or("no character mod selected")?
        .as_ref()
        .map_err(Clone::clone)?;
    package.image(&name).map(Response::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closure_preset_loads_the_default_pose_independently_of_the_tray_icon() {
        let mods = tempfile::tempdir().unwrap();
        let dir = mods.path().join("closure");
        std::fs::create_dir(&dir).unwrap();
        let preset = include_str!("../../../mods/closure/mod.toml");
        std::fs::write(dir.join("mod.toml"), preset).unwrap();
        let package = Package::load_from(mods.path(), "closure").unwrap();
        std::fs::write(dir.join("Idle.webp"), b"local animation").unwrap();
        assert_eq!(
            package.image(&package.manifest.default).unwrap(),
            b"local animation"
        );
        assert!(package.manifest.color_when_offline);
        assert!(package.icon().is_err());
        image::RgbaImage::from_pixel(8, 4, image::Rgba([100, 120, 140, 255]))
            .save(dir.join("img_char_spine_outer.png"))
            .unwrap();
        let icon = package.icon().unwrap().unwrap();
        assert_eq!(icon.width(), icon.height());
        let visible_rows = icon
            .rgba()
            .chunks_exact(icon.width() as usize * 4)
            .filter(|row| row[3] > 0)
            .count();
        assert_eq!(visible_rows, icon.height() as usize / 2);
        assert!(package.image("mod.toml").is_err());

        // A declared state must not grant access outside the installed package.
        std::fs::write(
            dir.join("mod.toml"),
            "default = 'Idle.webp'\n[poses]\nbackground = '../outside.png'",
        )
        .unwrap();
        assert!(Package::load_from(mods.path(), "closure").is_err());
        assert!(Package::load_from(mods.path(), "../other").is_err());
    }
}

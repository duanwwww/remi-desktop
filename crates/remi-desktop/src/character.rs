//! A character mod is a local TOML manifest and a set of images in the same directory.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use remi_core::state::PetState;
use serde::{Deserialize, Serialize};
use tauri::image::Image;
use tauri::{AppHandle, State, ipc::Response};

use crate::config::Config;
use crate::tray;

const MANIFEST_BYTE_LIMIT: u64 = 16 * 1024;
const IMAGE_BYTE_LIMIT: u64 = 8 * 1024 * 1024;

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
    icon: Option<Image<'static>>,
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
        let bytes = local_file(&dir, "mod.toml", MANIFEST_BYTE_LIMIT)?;
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        let manifest: Manifest = toml::from_str(text).map_err(|e| format!("{id}/mod.toml: {e}"))?;
        for name in std::iter::once(&manifest.default).chain(manifest.poses.values()) {
            if !valid_image_name(name) {
                return Err(format!("invalid character image filename: {name}"));
            }
        }
        let icon = manifest
            .icon
            .as_deref()
            .and_then(|name| match Self::read_icon(&dir, name) {
                Ok(icon) => Some(icon),
                Err(err) => {
                    tracing::warn!("loading character icon: {err}");
                    None
                }
            });
        Ok(Self {
            dir,
            manifest,
            icon,
        })
    }

    fn image(&self, name: &str) -> Result<Vec<u8>, String> {
        if name != self.manifest.default && !self.manifest.poses.values().any(|pose| pose == name) {
            return Err("image is not declared by the character mod".into());
        }
        local_file(&self.dir, name, IMAGE_BYTE_LIMIT)
    }

    fn read_icon(dir: &Path, name: &str) -> Result<Image<'static>, String> {
        if !name.strip_suffix(".png").is_some_and(simple_name) {
            return Err(format!("invalid character icon filename: {name}"));
        }
        let bytes = local_file(dir, name, IMAGE_BYTE_LIMIT)?;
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
        Ok(Image::new_owned(square.into_raw(), EDGE, EDGE))
    }
}

#[tauri::command]
pub fn character_manifest(selected: State<'_, Selected>) -> Result<Option<Manifest>, String> {
    match selected.inner() {
        Some(Ok(package)) => Ok(Some(package.manifest.clone())),
        Some(Err(err)) => Err(err.clone()),
        None => Ok(None),
    }
}

#[tauri::command(async)]
pub fn character_image(selected: State<'_, Selected>, name: String) -> Result<Response, String> {
    match selected.inner() {
        Some(Ok(package)) => package.image(&name).map(Response::new),
        Some(Err(err)) => Err(err.clone()),
        None => Err("no character mod selected".into()),
    }
}

/// Sent once per webview boot, after the renderer has mounted. A reload can fall back to Remi.
#[tauri::command]
pub fn set_character_active(app: AppHandle, selected: State<'_, Selected>, active: bool) {
    let Some(Ok(package)) = selected.inner() else {
        return;
    };
    let Some(icon) = &package.icon else { return };
    if active {
        match set_native_icons(&app, Some(icon)) {
            Ok(()) => return,
            Err(err) => tracing::warn!("applying character icons: {err}"),
        }
    }
    if let Err(err) = set_native_icons(&app, None) {
        tracing::warn!("restoring built-in icons: {err}");
    }
}

fn set_native_icons(app: &AppHandle, character_icon: Option<&Image<'_>>) -> tauri::Result<()> {
    // Apply both even if one native surface is unavailable.
    let tray_result = tray::set_icon(app, character_icon);
    #[cfg(not(target_os = "macos"))]
    if let Some(pet) = crate::window::pet(app)
        && let Some(icon) = character_icon.or_else(|| app.default_window_icon())
    {
        pet.set_icon(icon.clone())?;
    }
    tray_result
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
        assert!(package.icon.is_none());
        image::RgbaImage::from_pixel(8, 4, image::Rgba([100, 120, 140, 255]))
            .save(dir.join("img_char_spine_outer.png"))
            .unwrap();
        let icon = Package::load_from(mods.path(), "closure")
            .unwrap()
            .icon
            .unwrap();
        assert_eq!(icon.width(), icon.height());
        let visible_rows = icon
            .rgba()
            .chunks_exact(icon.width() as usize * 4)
            .filter(|row| row[3] > 0)
            .count();
        assert_eq!(visible_rows, icon.height() as usize / 2);
    }

    #[test]
    fn only_declared_images_inside_the_package_are_readable() {
        let mods = tempfile::tempdir().unwrap();
        let dir = mods.path().join("pack");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("mod.toml"), "default = 'face.png'").unwrap();
        std::fs::write(
            dir.join("undeclared.png"),
            include_bytes!("../icons/tray/tray-color-44.png"),
        )
        .unwrap();
        let package = Package::load_from(mods.path(), "pack").unwrap();
        assert!(package.image("undeclared.png").is_err());
        std::fs::write(
            dir.join("mod.toml"),
            "default = 'Idle.webp'\n[poses]\nbackground = '../outside.png'",
        )
        .unwrap();
        assert!(Package::load_from(mods.path(), "pack").is_err());
        assert!(Package::load_from(mods.path(), "../other").is_err());
    }
}

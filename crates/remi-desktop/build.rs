//! Tauri codegen, plus staging the art into `ui/assets/` for the webview to fetch.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

fn main() {
    stage_assets();
    tauri_build::build();
}

/// The repo's Spine files are named `Q蕾米.json` and `leimi.png`; the webview fetches them by
/// URL, and non-ASCII in a URL is an avoidable class of bug. Copy them into `ui/assets/` under
/// ASCII names the renderer can hardcode.
///
/// `ui/assets/` is gitignored: it is generated on every build and must never be edited by hand.
fn stage_assets() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = crate_dir
        .parent()
        .and_then(Path::parent)
        .expect("crate is at <repo>/crates/remi-desktop");
    let src = repo.join("assets");
    let out = crate_dir.join("ui").join("assets");

    // Restage when the Spine export or the generated asset directory changes.
    println!(
        "cargo:rerun-if-changed={}",
        src.join("spine-asset").display()
    );
    println!("cargo:rerun-if-changed={}", out.display());

    // Tauri embeds the whole UI directory, including assets staged by older builds.
    let legacy_gifs = out.join("gif");
    if let Err(err) = fs::remove_dir_all(&legacy_gifs)
        && err.kind() != ErrorKind::NotFound
    {
        panic!("removing {}: {err}", legacy_gifs.display());
    }

    fs::create_dir_all(&out).unwrap_or_else(|e| panic!("creating {}: {e}", out.display()));

    let spine = src.join("spine-asset");
    copy_if_stale(&spine.join("Q蕾米.json"), &out.join("remi.json"));
    copy_if_stale(&spine.join("leimi.png"), &out.join("remi.png"));
    stage_atlas(&spine.join("leimi.atlas"), &out.join("remi.atlas"));
}

/// An atlas names its page image on its own line, so renaming `leimi.png` means rewriting that
/// line — copying the file is not enough.
fn stage_atlas(src: &Path, dst: &Path) {
    const PAGE: &str = "leimi.png";
    const RENAMED: &str = "remi.png";

    let atlas =
        fs::read_to_string(src).unwrap_or_else(|e| panic!("reading {}: {e}", src.display()));
    if !atlas.lines().any(|line| line.trim() == PAGE) {
        panic!(
            "{}: expected a page-image line `{PAGE}` to rewrite, found none — \
             the atlas was re-exported under a different page name",
            src.display()
        );
    }

    let mut rewritten: String = atlas
        .lines()
        .map(|line| if line.trim() == PAGE { RENAMED } else { line })
        .collect::<Vec<_>>()
        .join("\n");
    rewritten.push('\n');
    write_if_changed(dst, rewritten.as_bytes());
}

/// `remi.png` is 700 KB and the atlas is copied on every `cargo build` that touches this crate;
/// skipping unchanged files keeps the incremental loop from rewriting a megabyte each time.
fn copy_if_stale(src: &Path, dst: &Path) {
    if let (Ok(s), Ok(d)) = (fs::metadata(src), fs::metadata(dst))
        && let (Ok(s), Ok(d)) = (s.modified(), d.modified())
        && d >= s
    {
        return;
    }
    fs::copy(src, dst)
        .unwrap_or_else(|e| panic!("staging {} -> {}: {e}", src.display(), dst.display()));
}

fn write_if_changed(dst: &Path, contents: &[u8]) {
    if fs::read(dst).is_ok_and(|existing| existing == contents) {
        return;
    }
    fs::write(dst, contents).unwrap_or_else(|e| panic!("writing {}: {e}", dst.display()));
}

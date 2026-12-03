# spine-viewer

Preview the animations in `assets/pets/remi/spine` with Spine 4.2.

Two independent viewers, so a disagreement tells you where the fault is:

| | what it is | trust |
|---|---|---|
| **Rust** (`src/main.rs`) | macroquad + `rusty_spine` (official Spine 4.2 C runtime) | ✅ confirmed working on macOS 2026-09-08 |
| **Web** (`web/index.html`) | the official `spine-player` widget, vendored | reference renderer |

If they ever disagree, the web one is right — it's Esoteric's own player, not my drawing code.

## Run the web one first (no build)

```sh
cd <repo root>
python3 -m http.server 8000
# open http://localhost:8000/tools/spine-viewer/web/
```

Pick an animation and a backdrop (checker, dark, light, or magenta). Serve the page over
HTTP so the runtime can fetch the atlas and textures.

## Run the Rust one

```sh
cd tools/spine-viewer
cargo run --release            # defaults to ../../assets/pets/remi/spine
cargo run --release -- /path/to/other/spine-export
```

`1`-`8` or arrows switch animation · `space` pause · `[` `]` speed · `L` loop ·
`R` restart · `B` backdrop · scroll zoom · drag pan · `H` hide help.

No `cmake` needed — `rusty_spine` builds spine-c through the `cc` crate. Verified.

## What's already established

Verified by loading the file with the real runtime, not by reading JSON:

- Parses clean on **Spine 4.2** (`rusty_spine` 0.8). The asset is `4.2.43`.
  A 4.1 runtime would reject it — physics constraints are a 4.2 feature.
- **257 bones, 199 slots, 222 attachments** (144 meshes), **80 physics constraints**,
  6 IK, 35 transform. Atlas is a single 2048×790 page, straight alpha (no `pma`).
- Exactly **one** slot uses additive blending (the `light` effect). The Rust viewer
  draws everything with normal alpha, so `light` will look slightly flat there.
  The web player handles it correctly.

### Animations

The fourth column gives each animation's use in the desktop pet.

| animation | duration | content | PetState |
|---|---|---|---|
| `a` | 4.00 s | read / idle | `Idle`, `Offline`, `Background` |
| `a_win` | 5.27 s | read / idle with a pen | `Viewing` |
| `b` | 5.33 s | thinking, with pen | `Thinking` |
| `c` | 2.00 s | pride | `Proud` |
| `d` | 2.13 s | writing, continuous | `Writing`, `Replying` |
| `d_win` | 1.07 s | writing intermittently | — |
| `e` | 5.33 s | **waiting for input**, with pen | `WaitingForInput` |
| `light` | 1.27 s | book glow | `Background` (layered over `a`) |
| `0` | 0 s | empty setup pose — never play it | — |

"""Export poses from a Spine 3.8 JSON skeleton and a single straight-alpha PNG atlas."""

from __future__ import annotations

import argparse
import base64
import io
import json
import re
import tempfile
from pathlib import Path, PureWindowsPath

from PIL import Image
from playwright.sync_api import Page, sync_playwright


MAX_IMAGE_BYTES = 8 * 1024 * 1024


def load_atlas_texture(atlas: str, folder: Path, offset: list[int] | None) -> str:
    pages = re.split(r"\n[ \t]*\n", atlas.strip())
    if len(pages) != 1:
        raise ValueError("Provide a single-page 3.8 texture atlas")
    lines = pages[0].splitlines()
    if len(lines) < 2:
        raise ValueError("The atlas must start with a PNG filename and page size")
    name = lines[0].strip()
    if PureWindowsPath(name).name != name or not name.lower().endswith(".png"):
        raise ValueError("The atlas page must name a PNG beside the atlas")
    header = re.fullmatch(r"size:\s*(\d+),\s*(\d+)", lines[1].strip())
    if not header:
        raise ValueError("The atlas must declare its page size")
    size = tuple(map(int, header.groups()))
    with Image.open(folder / name) as texture:
        image = texture.convert("RGBA")
        if offset is not None:
            x, y = offset
            if min(x, y) < 0 or x + texture.width > size[0] or y + texture.height > size[1]:
                raise ValueError("Texture and offset exceed the declared atlas size")
            page = Image.new("RGBA", size)
            page.paste(image, (x, y))
            image = page
        elif image.size != size:
            raise ValueError("Cropped texture: supply --texture-offset LEFT TOP in atlas pixels")

    buffer = io.BytesIO()
    image.save(buffer, "PNG")
    return base64.b64encode(buffer.getvalue()).decode("ascii")


def write_clip(page: Page, index: int, path: Path, frame_count: int, seconds: float) -> None:
    frames = []
    for frame in range(frame_count):
        png = page.evaluate("renderFrame", [index, frame])
        with Image.open(io.BytesIO(base64.b64decode(png))) as image:
            frames.append(image.convert("RGBA"))
    if not any(frame.getchannel("A").getbbox() for frame in frames):
        raise ValueError(f"{path.stem} rendered empty")

    # WebP stores whole milliseconds. Round frame boundaries to preserve the loop duration.
    duration_ms = max(1, round(seconds * 1000))
    boundaries = [round(duration_ms * i / frame_count) for i in range(frame_count + 1)]
    delays = [end - start for start, end in zip(boundaries, boundaries[1:])]
    frames[0].save(
        path, save_all=True, append_images=frames[1:], duration=delays,
        loop=0, quality=90, method=4,
    )
    file_size = path.stat().st_size
    if file_size > MAX_IMAGE_BYTES:
        raise ValueError(f"{path.stem} exceeds Remi's 8 MiB limit; reduce --size or --fps")
    print(f"{path.stem}: {frame_count} frames, {duration_ms} ms, {file_size:,} bytes", flush=True)


def export(args: argparse.Namespace) -> None:
    skeleton = json.loads(args.skeleton.read_text(encoding="utf-8-sig"))
    if not skeleton["skeleton"]["spine"].startswith("3.8."):
        raise ValueError("Provide a Spine 3.8 JSON skeleton")
    atlas = args.atlas.read_text(encoding="utf-8-sig")
    texture = load_atlas_texture(atlas, args.atlas.parent, args.texture_offset)
    args.output.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as playwright, tempfile.TemporaryDirectory(dir=args.output) as tmp:
        browser = playwright.chromium.launch(executable_path=args.browser_executable)
        page = browser.new_page()
        page.route("**/*", lambda route: route.abort())
        page.add_script_tag(path=args.runtime)
        page.add_script_tag(path=Path(__file__).with_suffix(".js"))
        clips = page.evaluate("prepare", {
            "skeleton": skeleton, "atlas": atlas, "texture": texture,
            "names": args.animations, "fps": args.fps, "size": args.size,
        })
        for index, clip in enumerate(clips):
            target = Path(tmp) / (clip["name"] + ".webp")
            write_clip(page, index, target, clip["frames"], clip["duration"])
        browser.close()
        for name in args.animations:
            (Path(tmp) / (name + ".webp")).replace(args.output / (name + ".webp"))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("skeleton", "atlas", "runtime", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--texture-offset", type=int, nargs=2, metavar=("LEFT", "TOP"))
    parser.add_argument("--browser-executable", help="Optional existing Chromium executable")
    parser.add_argument("--size", type=int, default=320, help="Square canvas edge (default 320)")
    parser.add_argument("--fps", type=int, default=20, help="Samples per second (default 20)")
    parser.add_argument("animations", nargs="+")
    args = parser.parse_args()
    if args.size <= 0 or not 1 <= args.fps <= 1000:
        parser.error("--size must be positive and --fps must be between 1 and 1000")
    filenames = {name.upper() for name in args.animations}
    if len(filenames) != len(args.animations):
        parser.error("Each animation needs a distinct filename on all platforms")
    for name in args.animations:
        if not re.fullmatch(r"[A-Za-z0-9_-]+", name):
            parser.error(f"Invalid pose filename: {name}")
        if re.fullmatch(r"CON|PRN|AUX|NUL|(?:COM|LPT)[1-9]", name.upper()):
            parser.error(f"{name} is a reserved filename on Windows")
    export(args)


if __name__ == "__main__":
    main()

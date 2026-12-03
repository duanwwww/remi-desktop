"""Export a single-page Spine 3.8 JSON skeleton to Remi's animated WebP poses."""

import argparse
import base64
import io
import json
import re
import tempfile
from pathlib import Path

from PIL import Image
from playwright.sync_api import sync_playwright


def texture_bytes(atlas, folder, offset):
    pages = atlas.strip().split("\n\n")
    if len(pages) != 1:
        raise ValueError("Provide a single-page 3.8 texture atlas")
    lines = pages[0].splitlines()
    name = lines[0].strip()
    if Path(name).name != name:
        raise ValueError("The atlas page must be a filename beside the atlas")
    header = re.fullmatch(r"size:\s*(\d+),\s*(\d+)", lines[1].strip())
    if not header:
        raise ValueError("The atlas must declare its page size")
    size = tuple(map(int, header.groups()))
    with Image.open(folder / name) as texture:
        if texture.size == size and offset is None:
            image = texture.convert("RGBA")
        else:
            if offset is None:
                raise ValueError("Cropped texture: supply --texture-offset LEFT TOP in atlas pixels")
            x, y = offset
            if min(x, y) < 0 or x + texture.width > size[0] or y + texture.height > size[1]:
                raise ValueError("Texture and offset exceed the declared atlas size")
            image = Image.new("RGBA", size)
            image.paste(texture.convert("RGBA"), (x, y))
        buffer = io.BytesIO()
        image.save(buffer, "PNG")
        return base64.b64encode(buffer.getvalue()).decode("ascii")


def export(args):
    skeleton = json.loads(args.skeleton.read_text(encoding="utf-8-sig"))
    if not skeleton["skeleton"]["spine"].startswith("3.8."):
        raise ValueError("Provide a Spine 3.8 JSON skeleton")
    atlas = args.atlas.read_text(encoding="utf-8-sig")
    texture = texture_bytes(atlas, args.atlas.parent, args.texture_offset)
    args.output.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as playwright, tempfile.TemporaryDirectory(dir=args.output) as tmp:
        browser = playwright.chromium.launch(executable_path=args.browser_executable)
        page = browser.new_page()
        page.route("**/*", lambda route: route.abort())
        page.add_script_tag(path=args.runtime)
        page.add_script_tag(path=Path(__file__).with_suffix(".js"))
        clips = page.evaluate("options => prepare(options)", {
            "skeleton": skeleton, "atlas": atlas, "texture": texture,
            "names": args.animations, "fps": args.fps, "size": args.size,
        })
        for index, clip in enumerate(clips):
            name, count = clip["name"], clip["frames"]
            frames = []
            for frame in range(count):
                png = page.evaluate("args => renderFrame(args)", [index, frame])
                with Image.open(io.BytesIO(base64.b64decode(png))) as image:
                    frames.append(image.convert("RGBA"))
            if not any(frame.getchannel("A").getbbox() for frame in frames):
                raise ValueError(f"{name} rendered empty")
            # Rounding frame boundaries rather than frame durations preserves loop length.
            ms = max(1, round(clip["duration"] * 1000))
            delays = [round(ms * (i + 1) / count) - round(ms * i / count) for i in range(count)]
            path = Path(tmp) / (name + ".webp")
            frames[0].save(path, save_all=True, append_images=frames[1:], duration=delays,
                           loop=0, quality=90, method=4)
            if path.stat().st_size > 8 * 1024 * 1024:
                raise ValueError(f"{name} exceeds Remi's 8 MiB limit; reduce --size or --fps")
            print(f"{name}: {count} frames, {ms} ms, {path.stat().st_size:,} bytes", flush=True)
        browser.close()
        for name in args.animations:
            (Path(tmp) / (name + ".webp")).replace(args.output / (name + ".webp"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("skeleton", "atlas", "runtime", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--texture-offset", type=int, nargs=2, metavar=("LEFT", "TOP"))
    parser.add_argument("--browser-executable", help="Optional existing Chromium executable")
    parser.add_argument("--size", type=int, default=320, help="Square canvas edge (default 320)")
    parser.add_argument("--fps", type=int, default=20, help="Samples per second (default 20)")
    parser.add_argument("animations", nargs="+")
    args = parser.parse_args()
    if min(args.fps, args.size) <= 0:
        parser.error("--fps and --size must be positive")
    if not all(re.fullmatch(r"[A-Za-z0-9_-]+", name) for name in args.animations):
        parser.error("Use animation names compatible with Remi's pose filenames")
    if len({name.lower() for name in args.animations}) != len(args.animations):
        parser.error("Each animation needs a distinct filename on all platforms")
    export(args)


if __name__ == "__main__":
    main()

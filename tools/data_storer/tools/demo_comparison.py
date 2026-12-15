"""Writes a sample image-comparison upload (PNG screens + data_storer.json) into the given directory, for `just demo`.

Arguments: OUT BEFORE_LABEL AFTER_LABEL [COMPARISON], COMPARISON is `versions` (default) or `peers`.
"""

import json
import struct
import sys
import zlib
from pathlib import Path

COMPARISON_ARG = 4

WIDTH, HEIGHT = 480, 600


def png(path: Path, rectangles: list[tuple[int, int, int, int, tuple[int, int, int]]], height: int = HEIGHT) -> None:
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(WIDTH):
            color = (24, 28, 38)
            for left, top, right, bottom, fill in rectangles:
                if left <= x < right and top <= y < bottom:
                    color = fill
            row += bytes(color)
        rows.append(bytes(row))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", WIDTH, height, 8, 2, 0, 0, 0)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(b"".join(rows)))
        + chunk(b"IEND", b"")
    )


def screen(accent: tuple[int, int, int], extra: list | None = None) -> list:
    return [
        (0, 0, WIDTH, 56, accent),
        (24, 90, WIDTH - 24, 150, (52, 58, 74)),
        (24, 170, WIDTH - 24, 230, (52, 58, 74)),
        (24, 250, 220, 520, (44, 50, 64)),
        (250, 250, WIDTH - 24, 520, (44, 50, 64)),
        (WIDTH - 160, 540, WIDTH - 24, 580, accent),
        *(extra or []),
    ]


def main() -> None:
    out = Path(sys.argv[1])
    before_label, after_label = sys.argv[2], sys.argv[3]
    comparison = sys.argv[COMPARISON_ARG] if len(sys.argv) > COMPARISON_ARG else "versions"
    blue, purple = (47, 111, 219), (138, 63, 252)
    screens = {
        "home__main__dark": (screen(blue), screen(blue)),
        "home__main__light": (screen(blue), screen(blue, [(24, 90, WIDTH - 24, 150, (60, 66, 84))])),
        "settings__network__dark": (screen(blue), screen(blue, [(250, 250, WIDTH - 24, 520, (90, 40, 40))])),
        "settings__display__dark": (
            screen(blue),
            screen(blue, [(30, 260, 60, 290, (240, 240, 240)), (400, 545, 440, 575, (240, 240, 240))]),
        ),
        "exam__perimetry__dark": (screen(purple), screen(purple, [(0, 0, WIDTH, 56, (200, 90, 30))])),
    }
    items: list[dict[str, object]] = []
    for name, (old, new) in screens.items():
        png(out / "before" / f"{name}.png", old)
        png(out / "after" / f"{name}.png", new)
        group = name.split("__")[0]
        items.append({"name": name, "group": group, "before": f"before/{name}.png", "after": f"after/{name}.png"})
    png(out / "after" / "exam__report__dark.png", screen(purple))
    items.append({"name": "exam__report__dark", "group": "exam", "after": "after/exam__report__dark.png"})
    png(out / "before" / "home__legacy__dark.png", screen(blue))
    items.append({"name": "home__legacy__dark", "group": "home", "before": "before/home__legacy__dark.png"})
    png(out / "before" / "settings__about__dark.png", screen(blue))
    png(out / "after" / "settings__about__dark.png", screen(blue), height=640)
    items.append(
        {
            "name": "settings__about__dark",
            "group": "settings",
            "before": "before/settings__about__dark.png",
            "after": "after/settings__about__dark.png",
        }
    )
    items.append(
        {
            "name": "exam__crash__dark",
            "group": "exam",
            "error": "render timed out after 15 s\nthread main panicked at src/exam.rs:42: no frame",
            "links": [{"label": "log", "href": "logs/exam__crash__dark.txt"}],
        }
    )
    (out / "logs").mkdir(parents=True, exist_ok=True)
    (out / "logs" / "exam__crash__dark.txt").write_text("starting exam__crash__dark\nno frame after 15 s\n")
    items[1]["tags"] = ["unstable"]
    items[1]["note"] = "differs between two renders of the same build"
    manifest = {
        "tags": ["app", "egui", "screens"],
        "template": {
            "name": "image-comparison",
            "version": 1,
            "before_label": before_label,
            "after_label": after_label,
            "comparison": comparison,
            "properties": [{"name": "renderer", "value": "demo"}, {"name": "screens", "value": str(len(items))}],
            "items": items,
        },
    }
    (out / "data_storer.json").write_text(json.dumps(manifest, indent=1))


if __name__ == "__main__":
    main()

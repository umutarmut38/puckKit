"""Stdlib-only pixel canvas, PNG encoder, glyphs, and pack writer for the puckKit starter packs."""

from __future__ import annotations

import json
import math
import struct
import zlib
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, Sequence

RGBA = tuple[int, int, int, int]
CLEAR: RGBA = (0, 0, 0, 0)
TILE = 64
ATLAS_COLS = 12


def rgba(value: str | RGBA, alpha: int | None = None) -> RGBA:
    """Converts `#rrggbb` (or an RGBA tuple) into an RGBA tuple, optionally replacing alpha."""
    if isinstance(value, tuple):
        return value if alpha is None else (value[0], value[1], value[2], alpha)
    code = value.lstrip("#")
    a = int(code[6:8], 16) if len(code) == 8 else 255
    return (int(code[0:2], 16), int(code[2:4], 16), int(code[4:6], 16), a if alpha is None else alpha)


def mix(a: str | RGBA, b: str | RGBA, t: float) -> RGBA:
    """Linearly blends two colors, `t = 0` giving `a` and `t = 1` giving `b`."""
    ca, cb = rgba(a), rgba(b)
    t = max(0.0, min(1.0, t))
    return (
        int(round(ca[0] + (cb[0] - ca[0]) * t)),
        int(round(ca[1] + (cb[1] - ca[1]) * t)),
        int(round(ca[2] + (cb[2] - ca[2]) * t)),
        int(round(ca[3] + (cb[3] - ca[3]) * t)),
    )


def shade(c: str | RGBA, factor: float) -> RGBA:
    """Scales the brightness of a color, keeping its alpha."""
    r, g, b, a = rgba(c)
    return (min(255, int(r * factor)), min(255, int(g * factor)), min(255, int(b * factor)), a)


def fade(c: str | RGBA, alpha: float) -> RGBA:
    """Multiplies the alpha of a color by `alpha` in 0..1."""
    r, g, b, a = rgba(c)
    return (r, g, b, max(0, min(255, int(a * alpha))))


def over(dst: RGBA, src: RGBA) -> RGBA:
    """Composites `src` over `dst` (straight alpha)."""
    sa = src[3]
    if sa == 0:
        return dst
    da = dst[3]
    if sa == 255 or da == 0:
        return src
    keep = da * (255 - sa) // 255
    out = sa + keep
    return (
        (src[0] * sa + dst[0] * keep) // out,
        (src[1] * sa + dst[1] * keep) // out,
        (src[2] * sa + dst[2] * keep) // out,
        out,
    )


def hash01(*keys: int) -> float:
    """Returns a stable pseudo-random number in 0..1 for the integer `keys`."""
    h = 0x811C9DC5
    for k in keys:
        h ^= k & 0xFFFFFFFF
        h = (h * 0x01000193) & 0xFFFFFFFF
        h ^= h >> 13
        h = (h * 0x5BD1E995) & 0xFFFFFFFF
        h ^= h >> 15
    return h / 0xFFFFFFFF


class Canvas:
    """A small RGBA pixel buffer with integer drawing primitives."""

    __slots__ = ("w", "h", "pixels")

    def __init__(self, w: int = TILE, h: int = TILE) -> None:
        self.w = w
        self.h = h
        self.pixels: list[RGBA] = [CLEAR] * (w * h)

    def copy(self) -> "Canvas":
        out = Canvas(self.w, self.h)
        out.pixels = self.pixels[:]
        return out

    def get(self, x: int, y: int) -> RGBA:
        if 0 <= x < self.w and 0 <= y < self.h:
            return self.pixels[y * self.w + x]
        return CLEAR

    def put(self, x: float, y: float, c: str | RGBA) -> None:
        ix, iy = int(math.floor(x + 0.5)), int(math.floor(y + 0.5))
        if 0 <= ix < self.w and 0 <= iy < self.h:
            i = iy * self.w + ix
            self.pixels[i] = over(self.pixels[i], rgba(c))

    def set(self, x: int, y: int, c: str | RGBA) -> None:
        if 0 <= x < self.w and 0 <= y < self.h:
            self.pixels[y * self.w + x] = rgba(c)

    def rect(self, x: float, y: float, w: int, h: int, c: str | RGBA) -> None:
        col = rgba(c)
        x0, y0 = int(round(x)), int(round(y))
        for yy in range(max(0, y0), min(self.h, y0 + int(h))):
            row = yy * self.w
            for xx in range(max(0, x0), min(self.w, x0 + int(w))):
                self.pixels[row + xx] = over(self.pixels[row + xx], col)

    def round_rect(self, x: float, y: float, w: int, h: int, r: int, c: str | RGBA) -> None:
        col = rgba(c)
        x0, y0 = int(round(x)), int(round(y))
        w, h = int(w), int(h)
        for yy in range(max(0, y0), min(self.h, y0 + h)):
            dy = max(0, y0 + r - yy, yy - (y0 + h - 1 - r))
            row = yy * self.w
            for xx in range(max(0, x0), min(self.w, x0 + w)):
                dx = max(0, x0 + r - xx, xx - (x0 + w - 1 - r))
                if dx * dx + dy * dy <= r * r + r * 0.6:
                    self.pixels[row + xx] = over(self.pixels[row + xx], col)

    def ellipse(self, cx: float, cy: float, rx: float, ry: float, c: str | RGBA) -> None:
        if rx <= 0 or ry <= 0:
            return
        col = rgba(c)
        for yy in range(max(0, int(cy - ry - 1)), min(self.h, int(cy + ry + 2))):
            ny = (yy - cy) / ry
            if ny * ny > 1.0:
                continue
            row = yy * self.w
            for xx in range(max(0, int(cx - rx - 1)), min(self.w, int(cx + rx + 2))):
                nx = (xx - cx) / rx
                if nx * nx + ny * ny <= 1.0:
                    self.pixels[row + xx] = over(self.pixels[row + xx], col)

    def disc(self, cx: float, cy: float, r: float, c: str | RGBA) -> None:
        self.ellipse(cx, cy, r, r, c)

    def ring(self, cx: float, cy: float, r: float, c: str | RGBA, width: float = 1.0) -> None:
        col = rgba(c)
        for yy in range(max(0, int(cy - r - 2)), min(self.h, int(cy + r + 3))):
            for xx in range(max(0, int(cx - r - 2)), min(self.w, int(cx + r + 3))):
                d = math.hypot(xx - cx, yy - cy)
                if r - width < d <= r:
                    i = yy * self.w + xx
                    self.pixels[i] = over(self.pixels[i], col)

    def line(self, x0: float, y0: float, x1: float, y1: float, c: str | RGBA, width: int = 1) -> None:
        steps = int(max(abs(x1 - x0), abs(y1 - y0))) + 1
        pts = [(x0 + (x1 - x0) * s / steps, y0 + (y1 - y0) * s / steps) for s in range(steps + 1)]
        self.stroke(pts, c, width)

    def stroke(self, pts: Sequence[tuple[float, float]], c: str | RGBA, width: int = 1) -> None:
        """Stamps a round brush of `width` pixels on every point, touching each pixel once."""
        col = rgba(c)
        reach = width // 2
        seen: set[tuple[int, int]] = set()
        for x, y in pts:
            cx, cy = int(math.floor(x + 0.5)), int(math.floor(y + 0.5))
            for oy in range(-reach, width - reach):
                for ox in range(-reach, width - reach):
                    if width > 2 and (ox * ox + oy * oy) > reach * reach + 0.5:
                        continue
                    key = (cx + ox, cy + oy)
                    if key not in seen:
                        seen.add(key)
                        self.put(key[0], key[1], col)

    def poly(self, pts: Sequence[tuple[float, float]], c: str | RGBA) -> None:
        col = rgba(c)
        ys = [p[1] for p in pts]
        n = len(pts)
        for yy in range(max(0, int(min(ys))), min(self.h, int(math.ceil(max(ys))) + 1)):
            py = yy + 0.5
            xs: list[float] = []
            for i in range(n):
                ax, ay = pts[i]
                bx, by = pts[(i + 1) % n]
                if (ay <= py < by) or (by <= py < ay):
                    xs.append(ax + (py - ay) * (bx - ax) / (by - ay))
            xs.sort()
            for k in range(0, len(xs) - 1, 2):
                left = max(0, int(math.ceil(xs[k] - 0.5)))
                right = min(self.w - 1, int(math.floor(xs[k + 1] - 0.5)))
                for xx in range(left, right + 1):
                    i = yy * self.w + xx
                    self.pixels[i] = over(self.pixels[i], col)

    def curve(
        self,
        p0: tuple[float, float],
        p1: tuple[float, float],
        p2: tuple[float, float],
        c: str | RGBA,
        width: int = 1,
    ) -> None:
        """Draws a quadratic Bezier curve from `p0` through control `p1` to `p2`."""
        length = math.dist(p0, p1) + math.dist(p1, p2)
        self.stroke(bezier(p0, p1, p2, int(length * 2) + 2), c, width)

    def sprite(self, rows: Sequence[str], palette: dict[str, str | RGBA], x: float, y: float) -> None:
        """Draws an ASCII sprite; `.` and spaces are transparent."""
        ox, oy = int(round(x)), int(round(y))
        for dy, row in enumerate(rows):
            for dx, ch in enumerate(row):
                if ch not in ". ":
                    self.put(ox + dx, oy + dy, palette[ch])

    def dither(self, x0: int, y0: int, x1: int, y1: int, c: str | RGBA, level: float = 0.5) -> None:
        """Ordered-dithers `c` over the opaque pixels of a box."""
        bayer = ((0.0, 0.5), (0.75, 0.25))
        col = rgba(c)
        for yy in range(max(0, int(y0)), min(self.h, int(y1))):
            for xx in range(max(0, int(x0)), min(self.w, int(x1))):
                i = yy * self.w + xx
                if self.pixels[i][3] > 200 and bayer[yy & 1][xx & 1] < level:
                    self.pixels[i] = over(self.pixels[i], col)

    def blit(self, other: "Canvas", dx: int = 0, dy: int = 0) -> None:
        for y in range(other.h):
            ty = y + dy
            if not 0 <= ty < self.h:
                continue
            for x in range(other.w):
                c = other.pixels[y * other.w + x]
                tx = x + dx
                if c[3] and 0 <= tx < self.w:
                    i = ty * self.w + tx
                    self.pixels[i] = over(self.pixels[i], c)

    def shifted(self, dx: int, dy: int) -> "Canvas":
        out = Canvas(self.w, self.h)
        out.blit(self, dx, dy)
        return out

    def outline(self, c: str | RGBA, cutoff: int = 140) -> None:
        """Adds a 1px outline around every pixel at least `cutoff` opaque."""
        col = rgba(c)
        w, h, src = self.w, self.h, self.pixels
        add = []
        for y in range(h):
            for x in range(w):
                i = y * w + x
                if src[i][3] >= cutoff:
                    continue
                if (
                    (x > 0 and src[i - 1][3] >= cutoff)
                    or (x < w - 1 and src[i + 1][3] >= cutoff)
                    or (y > 0 and src[i - w][3] >= cutoff)
                    or (y < h - 1 and src[i + w][3] >= cutoff)
                ):
                    add.append(i)
        for i in add:
            src[i] = col

    def glow(self, c: str | RGBA, alpha: int = 70, tolerance: int = 30, radius: int = 3) -> None:
        """Adds a soft halo of `c` on empty pixels within `radius` of pixels close to `c`.

        Only fully transparent pixels light up, so after `outline` the halo lands just outside the
        outline and fades with distance from the nearest glowing pixel.
        """
        r, g, b, _ = rgba(c)
        w, h, src = self.w, self.h, self.pixels
        reach = [
            (dx, dy, math.hypot(dx, dy))
            for dy in range(-radius, radius + 1)
            for dx in range(-radius, radius + 1)
            if 0 < math.hypot(dx, dy) <= radius + 0.5
        ]
        nearest: dict[int, float] = {}
        for i, p in enumerate(src):
            if p[3] > 200 and abs(p[0] - r) + abs(p[1] - g) + abs(p[2] - b) < tolerance:
                x, y = i % w, i // w
                for dx, dy, d in reach:
                    nx, ny = x + dx, y + dy
                    if 0 <= nx < w and 0 <= ny < h:
                        j = ny * w + nx
                        if src[j][3] == 0 and d < nearest.get(j, math.inf):
                            nearest[j] = d
        for j, d in nearest.items():
            strength = min(1.0, (radius + 1 - d) / (radius - 1))
            src[j] = (r, g, b, max(1, round(alpha * strength)))

    def mirrored(self) -> "Canvas":
        """Returns a horizontally flipped copy."""
        out = Canvas(self.w, self.h)
        for y in range(self.h):
            row = self.pixels[y * self.w : (y + 1) * self.w]
            out.pixels[y * self.w : (y + 1) * self.w] = row[::-1]
        return out

    def masked(self, keep) -> "Canvas":
        """Returns a copy that keeps only the pixels where `keep(x, y)` is true."""
        out = Canvas(self.w, self.h)
        for i, p in enumerate(self.pixels):
            if p[3] and keep(i % self.w, i // self.w):
                out.pixels[i] = p
        return out

    def recolor(self, fn) -> None:
        """Replaces every visible pixel `p` with `fn(p)`."""
        self.pixels = [fn(p) if p[3] else p for p in self.pixels]


def bezier(
    p0: tuple[float, float], p1: tuple[float, float], p2: tuple[float, float], steps: int
) -> list[tuple[float, float]]:
    """Samples `steps + 1` points along a quadratic Bezier curve."""
    pts = []
    for s in range(steps + 1):
        t = s / steps
        u = 1 - t
        pts.append(
            (
                u * u * p0[0] + 2 * u * t * p1[0] + t * t * p2[0],
                u * u * p0[1] + 2 * u * t * p1[1] + t * t * p2[1],
            )
        )
    return pts


GLYPHS: dict[str, tuple[str, ...]] = {
    "z3": ("###", ".#.", "###"),
    "z4": ("####", "..#.", ".#..", "####"),
    "z5": ("#####", "...#.", "..#..", ".#...", "#####"),
    "heart5": (".#.#.", "#####", "#####", ".###.", "..#.."),
    "heart7": (".##.##.", "#######", "#######", ".#####.", "..###..", "...#..."),
    "bang": ("##", "##", "##", "##", "..", "##"),
    "note": ("..##", "..#.", "..#.", "###.", "###."),
    "check": ("....#", "...##", "#.##.", "###..", ".#..."),
}


def glyph(c: Canvas, name: str, x: float, y: float, color: str | RGBA) -> None:
    """Draws a named one-color glyph with its top-left corner at `(x, y)`."""
    c.sprite(GLYPHS[name], {"#": color}, x, y)


def twinkle(c: Canvas, x: float, y: float, size: int, core: str | RGBA, arm: str | RGBA) -> None:
    """Draws a four-point twinkle of arm length `size` centered on `(x, y)`."""
    if size <= 0:
        return
    for k in range(1, size + 1):
        for dx, dy in ((k, 0), (-k, 0), (0, k), (0, -k)):
            c.put(x + dx, y + dy, arm if k < size else fade(arm, 0.6))
    c.put(x, y, core)


@dataclass
class Clip:
    """One named animation of a pack: rendered frames and whether it loops."""

    name: str
    frames: list[Canvas]
    looping: bool


def write_pack(out_dir: Path, meta: dict, clips: Iterable[Clip]) -> dict:
    """Packs clip frames into `atlas.png` and writes the matching `pack.json` into `out_dir`."""
    clips = list(clips)
    total = sum(len(clip.frames) for clip in clips)
    rows = (total + ATLAS_COLS - 1) // ATLAS_COLS
    width, height = ATLAS_COLS * TILE, rows * TILE
    atlas = bytearray(width * height * 4)
    table: dict[str, dict] = {}
    index = 0
    for clip in clips:
        table[clip.name] = {"start": index, "count": len(clip.frames), "looping": clip.looping}
        for frame in clip.frames:
            paste_tile(atlas, width, index, frame)
            index += 1
    manifest: dict = {
        "schema": 1,
        "id": meta["id"],
        "name": meta["name"],
        "description": meta["description"],
        "author": "puckKit",
        "license": "MIT OR Apache-2.0",
        "fps": 12,
        "tile_size": TILE,
        "cols": ATLAS_COLS,
        "rows": rows,
        "facing": "right",
        "idle_sleep_secs": meta.get("idle_sleep_secs", 30),
    }
    if meta.get("quirk_clip"):
        manifest["quirk_clip"] = meta["quirk_clip"]
        manifest["quirk_after_loops"] = meta.get("quirk_after_loops", 3)
    manifest["petted_clip"] = meta["petted_clip"]
    manifest["default_clip"] = "idle"
    manifest["clips"] = table
    manifest["aliases"] = meta.get("aliases", {})
    manifest["transitions"] = meta.get("transitions", [])
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "atlas.png").write_bytes(encode_png(width, height, bytes(atlas)))
    (out_dir / "pack.json").write_text(format_manifest(manifest), encoding="utf-8")
    return manifest


def format_manifest(manifest: dict) -> str:
    """Formats a manifest as JSON with one line per clip, alias, and transition rule."""
    lines = []
    for key, value in manifest.items():
        if isinstance(value, dict) and value and key in ("clips", "aliases"):
            items = [f"    {json.dumps(k)}: {compact(v)}" for k, v in value.items()]
            lines.append(f"  {json.dumps(key)}: {{\n" + ",\n".join(items) + "\n  }")
        elif isinstance(value, list) and value:
            items = [f"    {compact(v)}" for v in value]
            lines.append(f"  {json.dumps(key)}: [\n" + ",\n".join(items) + "\n  ]")
        else:
            lines.append(f"  {json.dumps(key)}: {compact(value)}")
    return "{\n" + ",\n".join(lines) + "\n}\n"


def compact(value) -> str:
    """Formats a JSON value on one line with spaces after separators."""
    return json.dumps(value, separators=(", ", ": "))


def paste_tile(atlas: bytearray, atlas_width: int, index: int, frame: Canvas) -> None:
    """Copies a frame into tile `index` of a row-major RGBA atlas buffer."""
    tx = (index % ATLAS_COLS) * TILE
    ty = (index // ATLAS_COLS) * TILE
    for y in range(TILE):
        row = bytearray()
        for p in frame.pixels[y * TILE : (y + 1) * TILE]:
            row.extend(p if p[3] else CLEAR)
        start = ((ty + y) * atlas_width + tx) * 4
        atlas[start : start + TILE * 4] = row


def encode_png(width: int, height: int, data: bytes) -> bytes:
    """Encodes 8-bit RGBA pixels as a PNG, picking the None or Up filter per row."""
    stride = width * 4
    raw = bytearray()
    prev = bytes(stride)
    for y in range(height):
        row = data[y * stride : (y + 1) * stride]
        if any(row) and any(prev):
            up = bytes((a - b) & 0xFF for a, b in zip(row, prev))
            if up.count(0) > row.count(0):
                raw.append(2)
                raw.extend(up)
                prev = row
                continue
        raw.append(0)
        raw.extend(row)
        prev = row

    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    body = zlib.compress(bytes(raw), 9)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", body) + chunk(b"IEND", b"")

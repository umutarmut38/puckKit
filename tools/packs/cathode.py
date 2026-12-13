"""CATHODE: a retro CRT buddy on stubby legs with a phosphor face screen and a plug tail."""

from __future__ import annotations

from dataclasses import replace

from motion import (
    FLAGSHIP_ALIASES,
    FLAGSHIP_TRANSITIONS,
    MOUTHS,
    Anchors,
    Pose,
    build_clips,
    draw_rows,
    eye_rows,
    flagship_looping,
    flagship_poses,
    keyed,
    osc,
    retag,
)
from pixel_kit import Canvas, fade, hash01, mix, shade

META = {
    "id": "cathode",
    "name": "CATHODE",
    "description": "CRT glitch buddy with a phosphor face screen and a plug tail",
    "quirk_clip": "quirk",
    "quirk_after_loops": 3,
    "petted_clip": "petted",
    "aliases": FLAGSHIP_ALIASES,
    "transitions": FLAGSHIP_TRANSITIONS,
}

CASE = "#5d6d8f"
CASE_HI = "#9fb1d3"
CASE_LO = "#3b4766"
SIDE = "#323d58"
SIDE_HI = "#56658a"
DARK = "#1a2133"
GROUND_Y = 58

SCREENS = {
    "idle": ("#042a33", "#2ee6ff", "#d2fcff"),
    "sleep": ("#03161d", "#1590a8", "#56c5d8"),
    "work": ("#03261c", "#3df29b", "#d0ffe8"),
    "think": ("#160f38", "#a98bff", "#ece4ff"),
    "happy": ("#05303a", "#5cf2ff", "#ffffff"),
    "sad": ("#0a1534", "#5aa2ff", "#d6e7ff"),
    "angry": ("#2e0b05", "#ff8a3d", "#ffe4c9"),
    "error": ("#2f0510", "#ff3d64", "#ffd6de"),
    "love": ("#2e0622", "#ff6bbf", "#ffdcf1"),
}
PARTY = ("#5cf2ff", "#ff6bbf", "#ffd43b", "#3df29b")
LEDS = {
    "idle": "#4ade80",
    "sleep": "#f59e0b",
    "work": "#fbbf24",
    "think": "#a78bfa",
    "happy": "#4ade80",
    "party": "#f472b6",
    "sad": "#60a5fa",
    "angry": "#ef4444",
    "error": "#ff3d64",
    "love": "#f472b6",
}
BARS = ("#f1f5f9", "#facc15", "#22d3ee", "#4ade80", "#e879f9", "#f43f5e", "#3b82f6")


def screen_colors(p: Pose) -> tuple[str, str, str]:
    """Returns the screen background, phosphor, and highlight colors for a pose."""
    if p.mood == "party":
        phos = PARTY[(p.beat // 2) % len(PARTY)]
        bg, hi = "#0b1a2e", "#ffffff"
    else:
        bg, phos, hi = SCREENS.get(p.mood, SCREENS["idle"])
    level = 0.0 if p.glow < 0.05 else 0.45 + 0.55 * min(1.0, p.glow)
    return bg, mix(bg, phos, level), mix(bg, hi, level)


def draw(c: Canvas, p: Pose) -> None:
    ox = round(p.sway)
    oy = round(p.bob) + round(max(0.0, p.squash) * 3)
    feet = min(0, round(p.bob))
    draw_cord(c, p, ox, oy)
    draw_legs(c, p, ox, oy, feet)
    draw_antennas(c, p, ox, oy)
    draw_case(c, p, ox, oy)
    draw_screen(c, p, ox + 26, oy + 24)
    draw_panel(c, p, ox, oy)


def draw_cord(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    sx, sy = 16 + ox, 42 + oy
    lift = p.flare * 6 - p.droop * 1
    wag = osc(p.t, 2 if p.flare > 0.5 else 1) * (1.5 + p.flare * 2)
    ex = 5 + wag * 0.5
    ey = 53 - lift + (wag if p.flare > 0.5 else 0)
    ctrl = (6 + wag, 58 - p.droop)
    c.curve((sx, sy), ctrl, (ex + 3, ey), "#262f45", 3)
    c.curve((sx, sy - 1), ctrl, (ex + 3, ey - 1), "#56658a", 1)
    c.round_rect(ex - 1, ey - 2, 6, 5, 1, "#4a5878")
    c.rect(ex, ey - 2, 4, 1, "#a5b4d0")
    c.rect(ex - 1, ey + 2, 6, 1, "#2b3550")
    c.rect(ex - 4, ey - 1, 3, 1, "#c9d2e3")
    c.rect(ex - 4, ey + 1, 3, 1, "#c9d2e3")
    if p.mood in ("angry", "error") and p.beat % 3 != 2:
        c.put(ex - 5, ey, "#fde047")
        c.put(ex - 6, ey - 1 + p.beat % 2, "#ffffff")


def draw_legs(c: Canvas, p: Pose, ox: int, oy: int, feet: int) -> None:
    lift_back = 2 if p.arm == "type_a" else 0
    lift_front = 2 if p.arm == "type_b" else 0
    for x, lift, foot, hi in ((27, lift_back, "#4c5a7a", "#8796b6"), (41, lift_front, "#5d6d8f", "#a5b6d6")):
        top = 47 + oy
        fy = GROUND_Y - 2 + feet - lift
        c.rect(x + ox + 2, top, 3, max(1, fy - top), "#3a4664")
        c.rect(x + ox + 3, top, 1, max(1, fy - top), "#7a89a8")
        c.round_rect(x + ox, fy, 9, 3, 1, foot)
        c.rect(x + ox + 1, fy, 7, 1, hi)
        c.rect(x + ox, fy + 2, 9, 1, "#283149")


def draw_antennas(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    _, phos, hi = screen_colors(p)
    sway = osc(p.t, 1) * 1.2
    for side, base_x in ((-1, 33), (1, 39)):
        rest = (25, 9) if side < 0 else (48, 10)
        drooped = (18, 17) if side < 0 else (54, 18)
        perked = (29, 6) if side < 0 else (44, 6)
        x = rest[0] + (drooped[0] - rest[0]) * p.droop + (perked[0] - rest[0]) * p.flare
        y = rest[1] + (drooped[1] - rest[1]) * p.droop + (perked[1] - rest[1]) * p.flare
        x += sway * (1 if side < 0 else -1) * (1 - p.droop)
        if p.mood == "angry" or p.glitch > 0.5:
            x += (p.beat % 2) * side
        base = (base_x + ox, 18 + oy)
        tip = (x + ox, y + oy)
        bend = (base[0] + (tip[0] - base[0]) * 0.45, min(base[1], tip[1]) - 1 - 4 * p.droop)
        c.curve(base, bend, tip, "#6c7a98", 2)
        c.curve(base, bend, tip, "#c3cde0", 1)
        c.disc(tip[0], tip[1], 2.3, shade(phos, 0.7))
        c.disc(tip[0], tip[1], 1.6, phos)
        c.put(tip[0] - 1, tip[1] - 1, hi)
    c.round_rect(30 + ox, 16 + oy, 13, 5, 2, "#56658a")
    c.rect(32 + ox, 16 + oy, 9, 1, "#a5b4d0")
    c.rect(34 + ox, 18 + oy, 5, 1, phos)


def draw_case(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    c.poly([(14 + ox, 24 + oy), (23 + ox, 19 + oy), (23 + ox, 48 + oy), (14 + ox, 44 + oy)], SIDE)
    c.line(14 + ox, 24 + oy, 22 + ox, 19 + oy, SIDE_HI)
    c.line(14 + ox, 25 + oy, 14 + ox, 43 + oy, "#2a3349")
    for k in range(4):
        y = 28 + k * 4 + oy
        c.line(16 + ox, y + 1, 20 + ox, y - 1, "#1c2436")
        c.line(16 + ox, y + 2, 20 + ox, y, "#4a5878")
    c.round_rect(21 + ox, 19 + oy, 32, 30, 4, CASE)
    c.rect(24 + ox, 19 + oy, 26, 1, CASE_HI)
    c.rect(21 + ox, 22 + oy, 1, 23, "#7d8fb2")
    c.rect(52 + ox, 22 + oy, 1, 24, CASE_LO)
    c.rect(24 + ox, 48 + oy, 26, 1, "#2e3853")
    c.round_rect(24 + ox, 22 + oy, 26, 21, 3, DARK)
    c.rect(25 + ox, 42 + oy, 24, 1, "#7d8fb2")


def draw_screen(c: Canvas, p: Pose, sx: int, sy: int) -> None:
    w, h = 22, 17
    bg, phos, hi = screen_colors(p)
    mode = p.extra.get("screen", "face")
    c.round_rect(sx, sy, w, h, 2, bg)
    if mode == "bars":
        for k, col in enumerate(BARS):
            c.rect(sx + 1 + k * 3, sy + 1, 3, h - 5, col)
        for k in range(7):
            c.rect(sx + 1 + k * 3, sy + h - 4, 3, 3, shade(BARS[6 - k], 0.6))
    elif mode == "line":
        half = p.extra.get("width", 1.0) * (w / 2 - 1)
        c.rect(sx + w / 2 - half, sy + h // 2, max(1, round(half * 2)), 1, "#ffffff")
        c.rect(sx + w / 2 - half, sy + h // 2 - 1, max(1, round(half * 2)), 1, fade(phos, 0.6))
    elif mode == "dot":
        c.disc(sx + w / 2, sy + h / 2, 1.2, "#ffffff")
    else:
        draw_static(c, p, sx, sy, w, h, 1.0 if mode == "static" else p.static)
        if mode != "static":
            draw_face(c, p, sx, sy, phos, hi, bg)
        if mode == "code":
            draw_code(c, p, sx, sy, phos)
    for y in range(sy + 1, sy + h - 1, 2):
        c.rect(sx + 1, y, w - 2, 1, (0, 0, 0, 46))
    sweep = sy + 1 + (p.beat * 3) % (h - 2)
    c.rect(sx + 1, sweep, w - 2, 1, fade(hi, 0.12 * p.glow))
    c.line(sx + 2, sy + 4, sx + 4, sy + 2, fade("#ffffff", 0.35))
    c.put(sx + 2, sy + 2, fade("#ffffff", 0.5))


def draw_static(c: Canvas, p: Pose, sx: int, sy: int, w: int, h: int, amount: float) -> None:
    if amount <= 0:
        return
    for y in range(sy + 1, sy + h - 1):
        for x in range(sx + 1, sx + w - 1):
            if hash01(x, y, p.beat, 5) < amount * 0.55:
                c.put(x, y, mix("#0b1220", "#c9d3e3", hash01(x, y, p.beat, 9)))


def draw_face(c: Canvas, p: Pose, sx: int, sy: int, phos, hi, bg) -> None:
    lx, ly = p.look
    eye_y = sy + 4 + ly
    mouth_y = sy + 11
    mode = p.extra.get("screen", "face")
    left, right = p.eyes, p.eyes
    if p.eyes == "wink":
        left, right = "open", "happy"
    if p.eyes != "none":
        draw_rows(c, eye_rows(left, False), sx + 4 + lx, eye_y, phos, hi, bg)
        draw_rows(c, eye_rows(right, True), sx + 13 + lx, eye_y, phos, hi, bg)
    if mode == "code":
        return
    rows = MOUTHS.get(p.mouth, MOUTHS["smile"])
    if rows:
        width = len(rows[0])
        draw_rows(c, rows, sx + 11 + lx - width // 2, mouth_y, phos, hi, shade(phos, 0.35))
    if p.blush > 0:
        for bx in (sx + 2, sx + 18):
            c.rect(bx + lx, mouth_y - 1, 3, 1, fade("#ff7aa8", p.blush * p.glow))


def draw_code(c: Canvas, p: Pose, sx: int, sy: int, phos) -> None:
    for row in range(3):
        y = sy + 10 + row * 2
        seed = row + p.beat // 2
        indent = int(hash01(seed, 1) * 3) * 2
        length = 4 + int(hash01(seed, 2) * 10)
        c.rect(sx + 3 + indent, y, length, 1, phos)
        if hash01(seed, 3) > 0.5:
            c.rect(sx + 4 + indent + length, y, 2, 1, shade(phos, 0.6))
    if p.beat % 4 < 2:
        c.rect(sx + 3, sy + 15, 2, 1, "#ffffff")


def draw_panel(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    for k in range(5):
        c.rect(25 + k * 2 + ox, 44 + oy, 1, 3, "#232b40")
    c.disc(41 + ox, 45 + oy, 1.6, "#2a3349")
    c.put(41 + ox, 44 + oy, "#a5b4d0")
    led = LEDS.get(p.mood, LEDS["idle"])
    blink = {"work": 2, "error": 2, "sleep": 12, "angry": 3}.get(p.mood)
    lit = blink is None or (p.beat // max(1, blink // 2)) % 2 == 0
    c.rect(46 + ox, 44 + oy, 3, 2, led if lit else shade(led, 0.35))
    c.put(46 + ox, 44 + oy, "#ffffff" if lit else shade(led, 0.5))


def anchors(p: Pose) -> Anchors:
    ox = round(p.sway) + p.shake
    oy = round(p.bob)
    return Anchors(
        top=(54 + ox, 21 + oy),
        crown=(36 + ox, 14 + oy),
        eye=(31 + ox + p.look[0], 33 + oy),
        emitter=(48 + ox, 10 + oy),
        center=(36 + ox, 34 + oy),
        sparkles=((10, 14), (58, 30), (12, 34), (56, 50)),
    )


def glows(p: Pose) -> list[tuple[str, int]]:
    _, phos, _ = screen_colors(p)
    return [(phos, int(70 * min(1.0, p.glow)))] if p.glow > 0.2 else []


def quirk() -> list[Pose]:
    """Flips through test channels: collapse, color bars, static, a heart channel, then a wink."""
    face = dict(mood="idle")
    script = [
        dict(face, eyes="open"),
        dict(face, eyes="wide", look=(1, -1), flare=0.6, mouth="o"),
        dict(face, eyes="wide", look=(1, -1), flare=0.8, mouth="o"),
        dict(face, extra={"screen": "line", "width": 1.0}, flare=0.8),
        dict(face, extra={"screen": "line", "width": 0.4}, flare=0.6),
        dict(face, extra={"screen": "bars"}, flare=0.4),
        dict(face, extra={"screen": "bars"}, flare=0.4, sway=1),
        dict(face, extra={"screen": "bars"}, glitch=0.3, sway=1),
        dict(face, extra={"screen": "static"}, sway=0),
        dict(face, extra={"screen": "static"}, glitch=0.2),
        dict(mood="love", eyes="heart", mouth="cat", blush=1.0, bob=-1),
        dict(mood="love", eyes="heart", mouth="cat", blush=1.0, bob=-2, fx=(("hearts", 0.1),)),
        dict(mood="love", eyes="heart", mouth="cat", blush=1.0, bob=-1, fx=(("hearts", 0.25),)),
        dict(face, extra={"screen": "static"}),
        dict(face, eyes="wink", mouth="grin", flare=0.5, fx=(("sparkle", 0.1),)),
        dict(face, eyes="wink", mouth="grin", flare=0.5, fx=(("sparkle", 0.3),)),
        dict(face, eyes="happy", mouth="smile", flare=0.2),
        dict(face, eyes="open", mouth="smile"),
    ]
    return keyed("quirk", script)


def with_screens(poses: dict[str, list[Pose]]) -> dict[str, list[Pose]]:
    """Adds CRT-only touches: code on the working screen and power-on and power-off sweeps."""
    poses["working"] = retag(poses["working"], extra={"screen": "code"})
    wake = poses["wake_up"]
    wake[1] = replace(wake[1], extra={"screen": "dot"})
    wake[2] = replace(wake[2], extra={"screen": "line", "width": 0.6}, static=0.5)
    rec = poses["recover_error"]
    rec[2] = replace(rec[2], extra={"screen": "line", "width": 1.0})
    rec[3] = replace(rec[3], extra={"screen": "bars"})
    return poses


def build() -> tuple[dict, list]:
    poses = with_screens(flagship_poses(quirk()))
    return META, build_clips(poses, flagship_looping(), draw, anchors, glows)

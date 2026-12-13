"""The five lightweight starter packs: MINO-09, ARIADNE, CORVUS-X, ONIBOT, and BASTET-V2."""

from __future__ import annotations

import math
from dataclasses import replace
from typing import Callable

from motion import (
    EYES,
    EYES_SMALL,
    MOUTHS,
    Anchors,
    Pose,
    build_clips,
    draw_rows,
    eye_rows,
    lightweight_looping,
    lightweight_poses,
    osc,
)
from pixel_kit import Canvas, fade, hash01, mix, twinkle

GROUND_Y = 58
PARTY = ("#4dd4ff", "#ff6bbf", "#ffd43b", "#69f0ae")


def accent(p: Pose, table: dict[str, str], dark: str = "#151a2c") -> str:
    """Returns the glowing accent color of a character for the pose mood and glow level."""
    if p.mood == "party":
        return PARTY[(p.beat // 2) % len(PARTY)]
    base = table.get(p.mood, table["idle"])
    level = 0.0 if p.glow < 0.05 else 0.45 + 0.55 * min(1.0, p.glow)
    return mix(dark, base, level)


def offsets(p: Pose) -> tuple[int, int, int]:
    """Returns the body x and y offsets and how far the feet leave the ground."""
    return round(p.sway), round(p.bob) + round(max(0.0, p.squash) * 2), min(0, round(p.bob))


def make_anchors(top, eye, emitter, center, crown, back, sparkles) -> Callable[[Pose], Anchors]:
    """Builds an anchor function from rest positions that follow the pose offsets."""

    def at(p: Pose) -> Anchors:
        ox = round(p.sway) + p.shake
        oy = round(p.bob)

        def move(pt):
            return (pt[0] + ox, pt[1] + oy)

        return Anchors(
            top=move(top),
            eye=move(eye),
            emitter=move(emitter),
            center=move(center),
            crown=move(crown),
            back=move(back),
            sparkles=sparkles,
        )

    return at


# ---------------------------------------------------------------------------
# MINO-09: cyber-minotaur
# ---------------------------------------------------------------------------

MINO_GLOW = {
    "idle": "#a3ff4f",
    "sleep": "#4f8a2a",
    "work": "#ffd43b",
    "happy": "#c6ff7a",
    "error": "#ff3d64",
    "love": "#ff7ac8",
}
MINO_ARMOR = "#6a3fd0"
MINO_LIGHT = "#9b7bff"
MINO_DARK = "#3f2394"
MINO_HORN = "#efe8d6"


def draw_mino(c: Canvas, p: Pose) -> None:
    ox, oy, lift = offsets(p)
    glow = accent(p, MINO_GLOW)
    nod = round(p.droop * 3)
    draw_mino_tail(c, p, ox, oy)
    for x, col in ((26, MINO_DARK), (37, MINO_ARMOR)):
        foot = GROUND_Y - 3 + lift
        c.rect(x + 1 + ox, 48 + oy, 6, max(1, foot - 48 - oy), col)
        c.rect(x + 2 + ox, 48 + oy, 1, max(1, foot - 48 - oy), MINO_LIGHT)
        c.round_rect(x + ox, foot, 9, 3, 1, "#2a2140")
        c.rect(x + 4 + ox, foot, 1, 3, "#120d1f")
    c.round_rect(22 + ox, 34 + oy, 24, 17, 5, MINO_ARMOR)
    c.round_rect(22 + ox, 44 + oy, 24, 7, 3, MINO_DARK)
    c.rect(25 + ox, 35 + oy, 18, 1, MINO_LIGHT)
    c.disc(34 + ox, 41 + oy, 3, "#1b1430")
    c.disc(34 + ox, 41 + oy, 2, glow)
    c.put(33 + ox, 40 + oy, "#ffffff")
    c.round_rect(18 + ox, 33 + oy, 9, 8, 3, MINO_LIGHT)
    c.rect(19 + ox, 33 + oy, 7, 1, "#c9b8ff")
    draw_mino_arm(c, p, ox, oy, glow)
    draw_mino_head(c, p, ox, oy + nod, glow)


def draw_mino_tail(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    wag = osc(p.t, 2 if p.mood in ("happy", "party") else 1) * (2 + p.flare * 2)
    pts = [(22 + ox, 44 + oy)]
    for k in range(1, 7):
        u = k / 6
        pts.append((22 - u * 12 + ox, 44 + u * 6 - math.sin(u * math.pi) * 4 + wag * u + oy - p.droop * u * -3))
    for k, (x, y) in enumerate(pts):
        c.disc(x, y, 1.6, "#ff8a2a" if k % 2 else "#3a2a55")
    tx, ty = pts[-1]
    c.disc(tx - 1, ty + 1, 2.4, "#ff8a2a")
    c.put(tx - 2, ty, "#ffd08a")


def draw_mino_arm(c: Canvas, p: Pose, ox: int, oy: int, glow) -> None:
    fist = {
        "type_a": (50, 35),
        "type_b": (50, 46),
        "up": (49, 31),
        "cheer_a": (48, 28),
        "cheer_b": (50, 31),
    }.get(p.arm, (47, 47))
    fx, fy = fist[0] + ox, fist[1] + oy
    if p.mood == "work":
        c.rect(48 + ox, 51 + oy, 10, 3, "#5b6478")
        c.rect(50 + ox, 49 + oy, 6, 2, "#8a93a8")
        c.rect(52 + ox, 54 + oy, 3, 4, "#3b4258")
        if p.arm == "type_b":
            twinkle(c, 56 + ox, 47 + oy, 2, "#ffffff", "#ffd43b")
    c.line(41 + ox, 37 + oy, fx, fy, MINO_ARMOR, 4)
    c.round_rect(fx - 2, fy - 2, 6, 5, 2, MINO_LIGHT)
    c.rect(fx - 2, fy + 1, 6, 1, glow)


def draw_mino_head(c: Canvas, p: Pose, ox: int, oy: int, glow) -> None:
    hx, hy = 36 + ox, 24 + oy
    for side, base, ctrl, tip in (
        (-1, (hx - 8, hy - 5), (hx - 16, hy - 6), (hx - 15, hy - 16)),
        (1, (hx + 5, hy - 7), (hx + 14, hy - 9), (hx + 15, hy - 19)),
    ):
        lift = -p.flare * 2
        for k in range(10):
            u = k / 9
            x = (1 - u) ** 2 * base[0] + 2 * (1 - u) * u * ctrl[0] + u * u * tip[0]
            y = (1 - u) ** 2 * base[1] + 2 * (1 - u) * u * ctrl[1] + u * u * (tip[1] + lift)
            c.disc(x, y, 2.4 - u * 1.6, MINO_HORN if u < 0.7 else glow)
    c.round_rect(hx - 11, hy - 8, 21, 16, 6, MINO_ARMOR)
    c.round_rect(hx - 10, hy - 8, 19, 4, 3, MINO_LIGHT)
    c.round_rect(hx + 4, hy - 1, 12, 10, 4, "#8f70f0")
    c.rect(hx + 6, hy + 7, 8, 1, MINO_DARK)
    c.rect(hx + 8, hy + 2, 2, 2, "#22163f")
    c.rect(hx + 12, hy + 2, 2, 2, "#22163f")
    sway = round(osc(p.t, 1) * 1)
    c.ring(hx + 11 + sway, hy + 9, 2.2, "#ffc83d", 1.2)
    c.round_rect(hx - 8, hy - 4, 15, 5, 2, "#160f2b")
    lx, ly = p.look
    if p.eyes != "none":
        draw_rows(c, eye_rows(p.eyes, False, EYES_SMALL), hx - 6 + lx, hy - 4 + ly, glow, "#ffffff", glow)
        draw_rows(c, eye_rows(p.eyes, True, EYES_SMALL), hx + 1 + lx, hy - 4 + ly, glow, "#ffffff", glow)
    c.round_rect(hx - 15, hy - 3, 5, 4, 1, MINO_DARK)
    if p.blush:
        c.rect(hx + 5, hy + 1, 2, 1, fade("#ff7aa8", p.blush))
    steam = p.mood == "error" or (p.clip == "idle" and p.beat in (18, 19, 20))
    if steam:
        u = (p.beat % 3) / 3
        c.disc(hx + 17 + u * 3, hy + 4 - u * 2, 1.2 + u, fade("#eef1f8", 0.9 - u * 0.5))


mino_anchors = make_anchors(
    top=(49, 15), eye=(33, 22), emitter=(52, 8), center=(34, 34),
    crown=(36, 6), back=(8, 22), sparkles=((8, 10), (58, 26), (6, 40), (60, 52)),
)


def mino_glows(p: Pose) -> list[tuple[str, int]]:
    return [(accent(p, MINO_GLOW), 70)] if p.glow > 0.2 else []


# ---------------------------------------------------------------------------
# ARIADNE: thread-weaver bot
# ---------------------------------------------------------------------------

ARI_GLOW = {
    "idle": "#ffd43b",
    "sleep": "#8a6a1f",
    "work": "#5eead4",
    "happy": "#ffe58a",
    "error": "#ff3d64",
    "love": "#ff9ad5",
}
ARI_SHELL = "#f5b82e"
ARI_SHELL_DARK = "#c47a12"
ARI_SHELL_LIGHT = "#ffe08a"


def draw_ariadne(c: Canvas, p: Pose) -> None:
    ox = round(p.sway)
    oy = round(p.bob) + round(max(0.0, p.squash) * 2) + round(osc(p.t, 1, 0.25)) - 2
    glow = accent(p, ARI_GLOW)
    draw_threads(c, p, ox, oy, glow)
    cx, cy = 31 + ox, 28 + oy
    shell = Canvas()
    shell.ellipse(cx, cy, 20, 15, ARI_SHELL)
    shell.ellipse(cx + 4, cy + 1, 15, 10, "#f7c54a")
    shell.ellipse(cx - 7, cy - 8, 7, 3, ARI_SHELL_LIGHT)
    shell.ellipse(cx - 2, cy - 12, 7, 3.5, "#5eead4")
    shell.ellipse(cx - 3, cy - 13, 3, 1.2, "#c9fff6")
    shell.dither(cx - 20, cy - 3, cx + 20, cy + 4, fade("#b0640f", 0.6), 0.25)
    c.blit(shell.masked(lambda x, y: y <= cy + 3))
    c.ellipse(cx, cy + 4, 21, 4.5, ARI_SHELL_DARK)
    c.ellipse(cx, cy + 4.5, 19, 2.6, "#8a4f0c")
    for k in range(7):
        a = math.radians(200 - k * 30)
        c.put(cx + math.cos(a) * 19, cy + 4 - math.sin(a) * 3, "#ffe9b0")
    for ex in (cx + 3, cx + 13):
        c.disc(ex, cy - 2, 5, "#2a2333")
        c.disc(ex, cy - 2, 4, mix("#0e1626", glow, 0.35))
        c.ring(ex, cy - 2, 4.5, "#b8860b", 1)
        if p.eyes != "none":
            draw_rows(c, eye_rows(p.eyes, ex > cx + 5, EYES_SMALL), ex - 1 + p.look[0], cy - 3 + p.look[1], glow, "#ffffff", glow)
    if p.blush:
        c.rect(cx - 2, cy + 3, 2, 1, fade("#ff7aa8", p.blush))
        c.rect(cx + 17, cy + 3, 2, 1, fade("#ff7aa8", p.blush))


def draw_threads(c: Canvas, p: Pose, ox: int, oy: int, glow) -> None:
    cx, cy = 31 + ox, 32 + oy
    for k in range(6):
        root_x = cx - 15 + k * 6
        length = 15 + (k % 2) * 3 - p.droop * 2
        prev = (root_x, cy)
        for s in range(1, 9):
            u = s / 8
            sway = osc(p.t, 1, k * 0.15 + u * 0.4) * 2 * u
            if p.mood == "error":
                sway = (2 if (s + k + p.beat) % 2 else -2) * u
            if p.arm in ("up", "cheer_a", "cheer_b"):
                sway += (k - 2.5) * u * 1.6
            pt = (root_x + sway, cy + u * length - p.flare * u * 3)
            c.line(prev[0], prev[1], pt[0], pt[1], "#d9b45a")
            prev = pt
        c.disc(prev[0], prev[1], 1.2, glow)
        c.put(prev[0], prev[1] - 1, "#ffffff")
    if p.mood == "work":
        draw_web(c, p, cx, cy + 12, glow)


def draw_web(c: Canvas, p: Pose, cx: int, cy: int, glow) -> None:
    spokes = 6
    done = (p.beat % 12) / 11
    for k in range(spokes):
        a = math.radians(k * 60 + 15)
        c.line(cx, cy, cx + math.cos(a) * 9, cy + math.sin(a) * 5, fade(glow, 0.8))
    for ring in range(1, 4):
        if ring / 3 > done + 0.34:
            continue
        pts = [
            (cx + math.cos(math.radians(k * 60 + 15)) * ring * 3, cy + math.sin(math.radians(k * 60 + 15)) * ring * 1.7)
            for k in range(spokes + 1)
        ]
        for a, b in zip(pts, pts[1:]):
            c.line(a[0], a[1], b[0], b[1], fade("#e6fffb", 0.9))


ariadne_anchors = make_anchors(
    top=(50, 14), eye=(34, 26), emitter=(30, 10), center=(31, 30),
    crown=(30, 8), back=(6, 18), sparkles=((6, 10), (58, 10), (8, 50), (58, 46)),
)


def ariadne_glows(p: Pose) -> list[tuple[str, int]]:
    return [(accent(p, ARI_GLOW), 60)] if p.glow > 0.2 else []


# ---------------------------------------------------------------------------
# CORVUS-X: synth-raven
# ---------------------------------------------------------------------------

CORVUS_GLOW = {
    "idle": "#ff3d5e",
    "sleep": "#7a2433",
    "work": "#4dd4ff",
    "happy": "#ff7ab0",
    "error": "#ffd43b",
    "love": "#ff7ac8",
}
FEATHER = "#25304f"
FEATHER_LIGHT = "#3b4a75"
FEATHER_DARK = "#161c33"
CIRCUIT = "#38d7ff"


def draw_corvus(c: Canvas, p: Pose) -> None:
    ox, oy, lift = offsets(p)
    glow = accent(p, CORVUS_GLOW)
    fluff = 1 if p.mood == "sleep" else 0
    for x in (29, 35):
        foot = GROUND_Y - 1 + lift
        c.line(x + ox, 47 + oy, x + ox, foot, "#8d97ad", 2)
        c.line(x + ox - 2, foot, x + ox + 3, foot, "#8d97ad", 1)
        c.put(x + ox + 3, foot - 1, "#c3cbe0")
    tail_lift = round(osc(p.t, 2) * 1.5) if p.mood in ("happy", "party") else 0
    c.poly([(20 + ox, 42 + oy), (6 + ox, 52 + oy - tail_lift), (10 + ox, 55 + oy - tail_lift), (24 + ox, 47 + oy)], FEATHER_DARK)
    c.line(8 + ox, 53 + oy - tail_lift, 18 + ox, 46 + oy, CIRCUIT)
    c.ellipse(30 + ox, 39 + oy, 13 + fluff, 10 + fluff, FEATHER)
    c.ellipse(35 + ox, 42 + oy, 7, 6, FEATHER_LIGHT)
    c.dither(32 + ox, 38 + oy, 42 + ox, 48 + oy, fade("#4f6194", 0.8), 0.25)
    draw_wing(c, p, ox, oy)
    hx, hy = 40 + ox, 24 + oy + round(p.droop * 4)
    if p.mood == "work":
        draw_data_panel(c, p, ox, oy, glow)
    if p.arm == "type_a":
        hx, hy = hx + 2, hy + 3
    draw_corvus_head(c, p, hx, hy, glow)


def draw_wing(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    flap = 0.0
    if p.arm in ("up", "cheer_a"):
        flap = 1.0
    elif p.arm == "cheer_b":
        flap = 0.5
    root = (24 + ox, 34 + oy)
    tip = (12 + ox - flap * 2, 50 + oy - flap * 22)
    mid = (36 + ox, 42 + oy - flap * 10)
    c.poly([root, mid, tip], FEATHER_LIGHT)
    c.poly([root, (32 + ox, 40 + oy - flap * 9), tip], FEATHER)
    for k in range(3):
        u = 0.35 + k * 0.2
        x = root[0] + (tip[0] - root[0]) * u
        y = root[1] + (tip[1] - root[1]) * u
        c.line(x, y, x + 6 - k, y + 1 - flap * 3, CIRCUIT)
    c.put(tip[0], tip[1], CIRCUIT)


def draw_corvus_head(c: Canvas, p: Pose, hx: int, hy: int, glow) -> None:
    crest = 2 + round(p.flare * 2) - round(p.droop * 2)
    for k, dx in enumerate((-6, -3, 0)):
        c.line(hx + dx, hy - 6, hx + dx - 3, hy - 7 - crest - k, FEATHER_DARK, 2)
    c.disc(hx, hy, 8, FEATHER)
    c.disc(hx + 1, hy + 2, 5.5, FEATHER_LIGHT)
    open_beak = p.mouth in ("open", "grin", "o", "yawn", "wobble")
    c.poly([(hx + 5, hy - 2), (hx + 16, hy + 1), (hx + 6, hy + 3)], "#9aa5bd")
    c.line(hx + 6, hy - 1, hx + 14, hy + 1, "#d6deef")
    lower = 3 if open_beak else 0
    c.poly([(hx + 6, hy + 3), (hx + 13, hy + 3 + lower), (hx + 6, hy + 5)], "#6f7a93")
    c.rect(hx + 14, hy, 2, 2, CIRCUIT)
    c.disc(hx + 2, hy - 2, 3, "#0d1020")
    if p.eyes == "closed" or p.eyes == "blink":
        c.line(hx, hy - 2, hx + 4, hy - 2, glow)
    elif p.eyes == "happy":
        c.sprite((".#.", "#.#"), {"#": glow}, hx + 1, hy - 3)
    elif p.eyes == "x":
        c.sprite(("#.#", ".#.", "#.#"), {"#": glow}, hx + 1, hy - 3)
    elif p.eyes == "spiral":
        c.sprite(("##.", "#.#", ".##"), {"#": glow}, hx + 1, hy - 3)
    elif p.eyes == "half":
        c.rect(hx + 1, hy - 2, 3, 1, glow)
    elif p.eyes != "none":
        c.disc(hx + 2 + p.look[0] * 0.5, hy - 2 + p.look[1] * 0.5, 1.8, glow)
        c.put(hx + 1, hy - 3, "#ffffff")
    c.ring(hx + 2, hy - 2, 3.2, "#5b6a90", 1)
    if p.blush:
        c.rect(hx + 3, hy + 3, 2, 1, fade("#ff7aa8", p.blush))


def draw_data_panel(c: Canvas, p: Pose, ox: int, oy: int, glow) -> None:
    x0, y0 = 50 + ox, 30 + oy
    c.poly([(x0, y0), (x0 + 11, y0 - 2), (x0 + 11, y0 + 8), (x0, y0 + 10)], fade(CIRCUIT, 0.22))
    c.line(x0, y0, x0 + 11, y0 - 2, fade("#bdf3ff", 0.9))
    for row in range(3):
        seed = row + p.beat // 2
        c.rect(x0 + 2, y0 + 2 + row * 2, 2 + int(hash01(seed, 61) * 6), 1, fade("#e6faff", 0.9))
    if p.arm == "type_a":
        twinkle(c, x0 + 1, y0 + 4, 1, "#ffffff", CIRCUIT)


corvus_anchors = make_anchors(
    top=(51, 14), eye=(42, 22), emitter=(46, 14), center=(32, 34),
    crown=(38, 10), back=(8, 26), sparkles=((8, 12), (58, 34), (6, 34), (58, 54)),
)


def corvus_glows(p: Pose) -> list[tuple[str, int]]:
    return [(accent(p, CORVUS_GLOW), 80), (CIRCUIT, 45)] if p.glow > 0.2 else [(CIRCUIT, 30)]


# ---------------------------------------------------------------------------
# ONIBOT: neon oni daemon
# ---------------------------------------------------------------------------

ONI_GLOW = {
    "idle": "#3dfcff",
    "sleep": "#1f6f78",
    "work": "#69f0ae",
    "happy": "#ff9ad5",
    "error": "#ff3d64",
    "love": "#ff7ac8",
}
ONI_HELM = "#6d28d9"
ONI_HELM_DARK = "#3b1580"
ONI_HELM_LIGHT = "#a37bff"
ONI_HORN = "#ff3d9a"
ONI_FACE = "#e8ebf3"


def draw_onibot(c: Canvas, p: Pose) -> None:
    ox = round(p.sway)
    oy = round(p.bob) + round(max(0.0, p.squash) * 2) + round(osc(p.t, 1)) - 1
    glow = accent(p, ONI_GLOW)
    draw_wisps(c, p, ox, oy, glow, behind=True)
    draw_flame(c, p, ox, oy)
    cx, cy = 31 + ox, 30 + oy
    for base, ctrl, tip in (
        ((cx - 9, cy - 12), (cx - 16, cy - 16), (cx - 14, cy - 25)),
        ((cx + 5, cy - 13), (cx + 12, cy - 18), (cx + 9, cy - 27)),
    ):
        tip = (tip[0], tip[1] + p.droop * 4 - p.flare * 2)
        for k in range(10):
            u = k / 9
            x = (1 - u) ** 2 * base[0] + 2 * (1 - u) * u * ctrl[0] + u * u * tip[0]
            y = (1 - u) ** 2 * base[1] + 2 * (1 - u) * u * ctrl[1] + u * u * tip[1]
            c.disc(x, y, 2.8 - u * 2.1, ONI_HORN if u < 0.75 else "#ffc2e2")
    c.ellipse(cx, cy, 17, 17, ONI_HELM_DARK)
    c.ellipse(cx - 1, cy - 1, 16, 16, ONI_HELM)
    c.ellipse(cx - 6, cy - 9, 6, 4, ONI_HELM_LIGHT)
    c.ellipse(cx + 3, cy + 3, 12, 11.5, "#b6bccb")
    c.ellipse(cx + 3, cy + 2, 11.5, 11, ONI_FACE)
    c.rect(cx + 2, cy - 9, 3, 3, glow)
    c.put(cx + 2, cy - 9, "#ffffff")
    lx, ly = p.look
    brow = "#3b1580"
    c.line(cx - 6, cy - 6 + round(p.flare), cx - 1, cy - 5 - round(p.flare), brow, 2)
    c.line(cx + 7, cy - 5 - round(p.flare), cx + 12, cy - 6 + round(p.flare), brow, 2)
    if p.eyes != "none":
        draw_rows(c, eye_rows(p.eyes, False, EYES), cx - 6 + lx, cy - 3 + ly, glow, "#ffffff", "#10303a")
        draw_rows(c, eye_rows(p.eyes, True, EYES), cx + 6 + lx, cy - 3 + ly, glow, "#ffffff", "#10303a")
    rows = MOUTHS.get(p.mouth, MOUTHS["smile"])
    mx, my = cx + 5, cy + 6
    if rows:
        draw_rows(c, rows, mx - len(rows[0]) // 2, my, "#2a1240", "#ffffff", "#ff5fa8")
        c.put(mx - 2, my + len(rows), "#ffffff")
        c.put(mx + 2, my + len(rows), "#ffffff")
    if p.blush:
        c.rect(cx - 7, cy + 4, 3, 1, fade("#ff7aa8", p.blush))
        c.rect(cx + 14, cy + 4, 2, 1, fade("#ff7aa8", p.blush))
    if p.mood == "error":
        c.line(cx + 10, cy - 8, cx + 7, cy - 2, "#5b6478")
        c.line(cx + 7, cy - 2, cx + 9, cy + 1, "#5b6478")
    draw_wisps(c, p, ox, oy, glow, behind=False)


def draw_flame(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    cx, cy = 31 + ox, 46 + oy
    for k in range(9):
        u = k / 8
        wob = osc(p.t, 2, u * 0.6) * 2 * u
        w = 9 * (1 - u) + 1
        col = mix("#8b5cf6", "#3dfcff", u) if p.mood != "error" else mix("#ff3d64", "#5a1a28", u)
        c.rect(cx - w / 2 + wob, cy + k, round(w), 1, fade(col, 0.85 - u * 0.4))


def draw_wisps(c: Canvas, p: Pose, ox: int, oy: int, glow, behind: bool) -> None:
    speed = 2 if p.mood in ("work", "party", "happy") else 1
    for k in range(3):
        ang = (p.t * speed + k / 3) * 2 * math.pi
        depth = math.sin(ang)
        if (depth < 0) != behind:
            continue
        x = 32 + ox + math.cos(ang) * 25
        y = 32 + oy + depth * 6 - p.droop * 6 + k * 2
        col = glow if k % 2 == 0 else "#c084fc"
        if p.mood == "error" and hash01(p.beat, k) < 0.3:
            continue
        r = 2.2 if not behind else 1.6
        c.disc(x, y, r, col)
        c.put(x - 0.5, y - 0.5, "#ffffff")
        tail = -1 if math.cos(ang + 0.3) > math.cos(ang) else 1
        c.put(x + tail * 2, y, fade(col, 0.5))
        c.put(x + tail * 3, y, fade(col, 0.25))


onibot_anchors = make_anchors(
    top=(49, 12), eye=(26, 29), emitter=(42, 6), center=(32, 30),
    crown=(30, 6), back=(6, 22), sparkles=((5, 8), (58, 14), (6, 50), (58, 50)),
)


def onibot_glows(p: Pose) -> list[tuple[str, int]]:
    return [(accent(p, ONI_GLOW), 70), (ONI_HORN, 40)] if p.glow > 0.2 else [(ONI_HORN, 30)]


# ---------------------------------------------------------------------------
# BASTET-V2: chrome cyber-sphinx
# ---------------------------------------------------------------------------

BASTET_GLOW = {
    "idle": "#2de2c8",
    "sleep": "#1d6b62",
    "work": "#7cc7ff",
    "happy": "#7fffe6",
    "error": "#ff3d64",
    "love": "#ff9ad5",
}
CHROME = "#d5dce8"
CHROME_LIGHT = "#f4f7fb"
CHROME_SHADE = "#97a3b9"
CHROME_DARK = "#5f6b83"
NIGHT = "#161b2b"
GOLD = "#f5a524"


def draw_bastet(c: Canvas, p: Pose) -> None:
    ox, oy, lift = offsets(p)
    glow = accent(p, BASTET_GLOW)
    loaf = round(p.droop * 3)
    draw_bastet_tail(c, p, ox, oy + loaf)
    c.ellipse(26 + ox, 49 + oy + loaf, 9, 7 - loaf * 0.5, CHROME_SHADE)
    c.ellipse(25 + ox, 48 + oy + loaf, 7.5, 5.5 - loaf * 0.4, CHROME)
    c.round_rect(17 + ox, GROUND_Y - 3 + lift, 10, 3, 1, CHROME_DARK)
    c.ellipse(34 + ox, 42 + oy + loaf, 8, 10 - loaf, CHROME)
    c.ellipse(31 + ox, 44 + oy + loaf, 4, 6, CHROME_SHADE)
    c.ellipse(36 + ox, 39 + oy + loaf, 3, 4, CHROME_LIGHT)
    for x in (35, 40):
        foot = GROUND_Y - 3 + lift
        top = 46 + oy + loaf
        if x == 40 and p.arm in ("up", "cheer_a", "cheer_b", "type_a"):
            continue
        c.rect(x + ox, top, 4, max(1, foot - top), CHROME_SHADE if x == 35 else CHROME)
        c.rect(x + ox + 1, top, 1, max(1, foot - top), CHROME_LIGHT)
        c.round_rect(x + ox - 1, foot, 7, 3, 1, CHROME)
        c.rect(x + ox, foot + 2, 5, 1, CHROME_SHADE)
    raised = {"up": (46, 37), "cheer_a": (47, 33), "cheer_b": (46, 36), "type_a": (45, 44)}.get(p.arm)
    if raised:
        c.line(41 + ox, 46 + oy, raised[0] + ox, raised[1] + oy, CHROME, 4)
        c.disc(raised[0] + ox + 1, raised[1] + oy, 2.4, CHROME_LIGHT)
    c.poly([(28 + ox, 33 + oy + loaf), (42 + ox, 33 + oy + loaf), (40 + ox, 38 + oy + loaf), (30 + ox, 38 + oy + loaf)], GOLD)
    for k, x in enumerate(range(30, 41, 3)):
        c.put(x + ox, 35 + oy + loaf, glow if k % 2 else "#ffe9a8")
    c.rect(28 + ox, 33 + oy + loaf, 14, 1, "#ffe08a")
    draw_bastet_head(c, p, 37 + ox, 24 + oy + loaf, glow)
    if p.mood == "work":
        draw_glyphs(c, p, ox, oy, glow)


def draw_bastet_tail(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    swish = osc(p.t, 2 if p.mood in ("happy", "party") else 1) * 3
    up = p.flare * 6 - p.droop * 8
    base, ctrl, tip = (19 + ox, 50 + oy), (6 + ox + swish, 52 + oy), (9 + ox + swish * 1.5, 34 + oy - up)
    for k in range(14):
        u = k / 13
        x = (1 - u) ** 2 * base[0] + 2 * (1 - u) * u * ctrl[0] + u * u * tip[0]
        y = (1 - u) ** 2 * base[1] + 2 * (1 - u) * u * ctrl[1] + u * u * tip[1]
        c.disc(x, y, 1.6, NIGHT if k % 3 else CHROME_SHADE)
    c.disc(tip[0], tip[1], 1.6, BASTET_GLOW["idle"] if p.glow > 0.2 else CHROME_DARK)


def draw_bastet_head(c: Canvas, p: Pose, hx: int, hy: int, glow) -> None:
    for back, pts in (
        (True, [(hx - 8, hy - 3), (hx - 7, hy - 14 + p.droop * 4), (hx - 1, hy - 6)]),
        (False, [(hx + 1, hy - 6), (hx + 6, hy - 15 + p.droop * 4), (hx + 8, hy - 3)]),
    ):
        c.poly(pts, CHROME_SHADE if back else CHROME)
        inner = [(pts[0][0] + 2, pts[0][1] - 1), (pts[1][0], pts[1][1] + 3), (pts[2][0] - 2, pts[2][1] - 1)]
        c.poly(inner, NIGHT)
    c.ellipse(hx, hy, 8.5, 7.5, CHROME)
    c.ellipse(hx - 2, hy - 3, 4, 2, CHROME_LIGHT)
    c.poly([(hx + 4, hy - 1), (hx + 11, hy + 2), (hx + 10, hy + 5), (hx + 3, hy + 6)], CHROME)
    c.round_rect(hx - 6, hy - 3, 15, 6, 2, NIGHT)
    c.rect(hx + 10, hy + 1, 2, 2, "#2a2f45")
    lx, ly = p.look
    if p.eyes != "none":
        draw_rows(c, eye_rows(p.eyes, False, EYES_SMALL), hx - 4 + lx, hy - 2 + ly, glow, "#ffffff", glow)
        draw_rows(c, eye_rows(p.eyes, True, EYES_SMALL), hx + 3 + lx, hy - 2 + ly, glow, "#ffffff", glow)
    rows = MOUTHS.get(p.mouth, MOUTHS["smile"])
    if rows:
        draw_rows(c, rows, hx + 7 - len(rows[0]) // 2, hy + 4, "#3a3f58", "#ffffff", "#c44a7a")
    if p.blush:
        c.rect(hx - 5, hy + 4, 2, 1, fade("#ff7aa8", p.blush))
    gem_y = hy - 13 + round(osc(p.t, 1) * 1.2) - round(p.flare * 2)
    gem = glow if p.mood != "error" else ("#ff3d64" if p.beat % 2 else "#7a1a2c")
    c.poly([(hx, gem_y - 4), (hx + 3, gem_y), (hx, gem_y + 4), (hx - 3, gem_y)], gem)
    c.put(hx - 1, gem_y - 1, "#ffffff")


def draw_glyphs(c: Canvas, p: Pose, ox: int, oy: int, glow) -> None:
    x0, y0 = 49 + ox, 24 + oy
    c.rect(x0, y0, 12, 16, fade(glow, 0.2))
    c.rect(x0, y0, 12, 1, fade(glow, 0.9))
    shift = p.beat % 4
    for row in range(4):
        y = y0 + 2 + row * 4 - shift
        if not y0 < y < y0 + 14:
            continue
        kind = (row + p.beat // 4) % 3
        if kind == 0:
            c.ring(x0 + 4, y + 1, 1.6, fade("#e6fffb", 0.9))
            c.line(x0 + 4, y + 2, x0 + 4, y + 4, fade("#e6fffb", 0.9))
        elif kind == 1:
            c.rect(x0 + 2, y + 1, 8, 1, fade("#e6fffb", 0.9))
        else:
            c.line(x0 + 2, y + 3, x0 + 5, y, fade("#e6fffb", 0.9))
            c.line(x0 + 5, y, x0 + 8, y + 3, fade("#e6fffb", 0.9))


bastet_anchors = make_anchors(
    top=(50, 13), eye=(34, 24), emitter=(37, 8), center=(32, 36),
    crown=(37, 4), back=(6, 26), sparkles=((6, 10), (58, 20), (56, 52), (10, 34)),
)


def bastet_glows(p: Pose) -> list[tuple[str, int]]:
    return [(accent(p, BASTET_GLOW), 70)] if p.glow > 0.2 else []


# ---------------------------------------------------------------------------
# Pack table
# ---------------------------------------------------------------------------

CHARACTERS = {
    "mino-09": ("MINO-09", "Cyber-minotaur mech with neon horns and a brass nose ring", draw_mino, mino_anchors, mino_glows),
    "ariadne": ("ARIADNE", "Golden thread-weaver bot hovering on glowing threads", draw_ariadne, ariadne_anchors, ariadne_glows),
    "corvus-x": ("CORVUS-X", "Synth-raven with a red cyber-eye and circuit-lit wings", draw_corvus, corvus_anchors, corvus_glows),
    "onibot": ("ONIBOT", "Neon oni daemon mask circled by orbiting wisps", draw_onibot, onibot_anchors, onibot_glows),
    "bastet-v2": ("BASTET-V2", "Chrome cyber-sphinx cat with a floating crystal", draw_bastet, bastet_anchors, bastet_glows),
}


OWN_WORK_PROPS = ("mino-09", "ariadne", "corvus-x", "bastet-v2")


def build_pack(pack_id: str) -> tuple[dict, list]:
    """Renders one lightweight pack by id."""
    name, description, draw, anchors, glows = CHARACTERS[pack_id]
    meta = {"id": pack_id, "name": name, "description": description, "petted_clip": "petted"}
    poses = lightweight_poses()
    if pack_id in OWN_WORK_PROPS:
        poses["working"] = [replace(p, fx=()) for p in poses["working"]]
    clips = build_clips(poses, lightweight_looping(), draw, anchors, glows)
    return meta, clips


PACKS = {pack_id: (lambda pack_id=pack_id: build_pack(pack_id)) for pack_id in CHARACTERS}

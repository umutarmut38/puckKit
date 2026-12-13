"""KITSUNE-9: an armored cyber-fox drone with three luminous holographic tails and a visor face."""

from __future__ import annotations

import math
from dataclasses import replace

from motion import (
    EYES_SMALL,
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
)
from pixel_kit import Canvas, bezier, fade, hash01, mix, shade

META = {
    "id": "kitsune-9",
    "name": "KITSUNE-9",
    "description": "Armored cyber-fox drone with three luminous holographic tails",
    "quirk_clip": "quirk",
    "quirk_after_loops": 3,
    "petted_clip": "petted",
    "aliases": FLAGSHIP_ALIASES,
    "transitions": FLAGSHIP_TRANSITIONS,
}

FUR = "#f2f5fb"
FUR_SHADE = "#c3cde2"
FUR_DEEP = "#8f9cbb"
ARMOR = "#9aa7c4"
ARMOR_DARK = "#5d6a8c"
SEAM = "#ff6bbf"
EAR_INNER = "#ff9fd0"
VISOR = "#161a2d"
GOLD = "#f6b73c"
GROUND_Y = 58

VISOR_GLOW = {
    "idle": "#4dd4ff",
    "sleep": "#2d7896",
    "work": "#69f0ae",
    "think": "#c3a6ff",
    "happy": "#7ff0ff",
    "sad": "#6aa8ff",
    "angry": "#ff7a3d",
    "error": "#ff3d64",
    "love": "#ff7ac8",
}
TAIL_TONES = {
    "idle": ("#4dd4ff", "#a78bfa", "#ff6bbf"),
    "sleep": ("#2b6f8f", "#5b4f9a", "#8a4a7f"),
    "sad": ("#4f7fc9", "#6a6fb8", "#8b78b8"),
    "angry": ("#ff9f43", "#ff5e57", "#ff2e63"),
    "error": ("#ff3d64", "#8a3df2", "#3dfcff"),
}
PARTY = ("#4dd4ff", "#ff6bbf", "#ffd43b", "#69f0ae")


def visor_color(p: Pose) -> str:
    """Returns the visor glyph color for a pose."""
    if p.mood == "party":
        return PARTY[(p.beat // 2) % len(PARTY)]
    base = VISOR_GLOW.get(p.mood, VISOR_GLOW["idle"])
    level = 0.0 if p.glow < 0.05 else 0.45 + 0.55 * min(1.0, p.glow)
    return mix(VISOR, base, level)


def draw(c: Canvas, p: Pose) -> None:
    ox = round(p.sway)
    oy = round(p.bob) + round(max(0.0, p.squash) * 2)
    lift = min(0, round(p.bob))
    draw_tails(c, p, ox, oy)
    draw_body(c, p, ox, oy, lift)
    draw_head(c, p, ox, oy)
    draw_paw(c, p, ox, oy, lift)
    if p.mood == "work":
        draw_holo(c, p, ox, oy)


def tail_angles(p: Pose) -> list[float]:
    """Returns the angle, in degrees, of each of the three tails."""
    spin = p.extra.get("tail_spin", (0.0, 0.0, 0.0))
    out = []
    for k, base in enumerate((-168.0, -132.0, -98.0)):
        fan = (k - 1) * 16 * p.flare
        sway = osc(p.t, 1, k * 0.18) * (5 + 4 * p.flare)
        if p.mood == "angry":
            sway = (2 if (p.beat + k) % 2 else -2)
        out.append(base + fan + sway - p.droop * 42 + spin[k])
    return out


def tail_tones(p: Pose) -> tuple[str, str, str]:
    """Returns the root, middle, and end colors of the tails for a pose."""
    if p.mood == "party":
        shift = (p.beat // 2) % len(PARTY)
        return PARTY[shift], PARTY[(shift + 1) % 4], PARTY[(shift + 2) % 4]
    return TAIL_TONES.get(p.mood, TAIL_TONES["idle"])


def draw_tails(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    tones = tail_tones(p)
    root = (24 + ox, 48 + oy)
    for k, ang in enumerate(tail_angles(p)):
        length = 19 + p.flare * 3 - p.droop * 3 + (k == 1) * 2
        a = math.radians(ang)
        bend = math.radians(ang - 30)
        tip = (root[0] + math.cos(a) * length, root[1] + math.sin(a) * length)
        ctrl = (root[0] + math.cos(bend) * length * 0.65, root[1] + math.sin(bend) * length * 0.65)
        flicker = p.mood == "error" and hash01(p.beat, k, 3) < 0.3
        draw_holo_tail(c, root, ctrl, tip, tones, p.beat + k * 2, 0.45 if flicker else 1.0)


def draw_holo_tail(c: Canvas, root, ctrl, tip, tones, phase: int, alpha: float) -> None:
    pts = bezier(root, ctrl, tip, 40)
    layer = Canvas()
    for n, (x, y) in enumerate(pts):
        u = n / (len(pts) - 1)
        r = 1.6 + 3.6 * math.sin(math.pi * min(1.0, u**0.75 * 1.05))
        col = mix(tones[0], tones[1], u / 0.6) if u < 0.6 else mix(tones[1], tones[2], (u - 0.6) / 0.4)
        layer.disc(x, y, r, col)
    for i, px in enumerate(layer.pixels):
        if px[3] and (i // layer.w + phase) % 3 == 0:
            layer.pixels[i] = mix(px, "#ffffff", 0.35)
    tx, ty = tip
    layer.disc(tx, ty, 1.3, mix(tones[2], "#ffffff", 0.7))
    layer.recolor(lambda q: fade(q, 0.92 * alpha))
    c.blit(layer)


def draw_body(c: Canvas, p: Pose, ox: int, oy: int, lift: int) -> None:
    c.ellipse(27 + ox, 50 + oy, 8.5, 7, FUR_SHADE)
    c.ellipse(26 + ox, 49 + oy, 7, 5.5, FUR)
    c.ellipse(28 + ox, 52 + oy, 6, 3, ARMOR)
    c.rect(23 + ox, 52 + oy, 7, 1, SEAM)
    c.round_rect(20 + ox, GROUND_Y - 3 + lift, 9, 3, 1, ARMOR_DARK)
    c.rect(21 + ox, GROUND_Y - 3 + lift, 7, 1, ARMOR)
    c.ellipse(35 + ox, 43 + oy, 9, 10, FUR)
    c.ellipse(32 + ox, 45 + oy, 5, 7, FUR_SHADE)
    c.poly([(33 + ox, 36 + oy), (41 + ox, 36 + oy), (39 + ox, 46 + oy), (35 + ox, 46 + oy)], ARMOR)
    c.line(37 + ox, 37 + oy, 37 + ox, 45 + oy, SEAM)
    c.rect(34 + ox, 40 + oy, 6, 1, ARMOR_DARK)
    leg_top = 47 + oy
    for x, shade_col in ((36, ARMOR_DARK), (41, ARMOR)):
        foot = GROUND_Y - 3 + lift
        if x == 41 and p.arm in ("type_a", "up", "cheer_a", "cheer_b", "chin", "fist"):
            continue
        c.rect(x + ox, leg_top, 4, max(1, foot - leg_top), shade_col)
        c.rect(x + ox + 1, leg_top, 1, max(1, foot - leg_top), mix(shade_col, "#ffffff", 0.35))
        c.rect(x + ox, leg_top + 4, 4, 1, SEAM if x == 41 else FUR_DEEP)
        c.round_rect(x + ox - 1, foot, 7, 3, 1, FUR)
        c.rect(x + ox, foot + 2, 5, 1, FUR_SHADE)
    c.rect(33 + ox, 34 + oy, 11, 3, GOLD)
    c.rect(33 + ox, 34 + oy, 11, 1, "#ffe08a")
    c.rect(37 + ox, 36 + oy, 3, 2, visor_color(p))
    c.put(37 + ox, 36 + oy, "#ffffff")


def draw_paw(c: Canvas, p: Pose, ox: int, oy: int, lift: int) -> None:
    raised = {
        "type_a": (47, 48),
        "up": (47, 38),
        "cheer_a": (48, 34),
        "cheer_b": (47, 37),
        "chin": (45, 34),
        "fist": (46, 42),
    }.get(p.arm)
    if raised is None:
        return
    px, py = raised[0] + ox, raised[1] + oy
    c.line(42 + ox, 47 + oy, px, py, ARMOR, 4)
    c.line(42 + ox, 47 + oy, px, py, mix(ARMOR, "#ffffff", 0.3), 1)
    c.disc(px + 1, py, 2.6, FUR)
    c.put(px + 2, py - 1, FUR_SHADE)


def draw_head(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    hx, hy = 38 + ox, 24 + oy
    draw_ears(c, p, hx, hy)
    c.ellipse(hx, hy + 1, 8.5, 7.5, FUR)
    c.poly([(hx - 8, hy + 2), (hx - 12, hy + 9), (hx - 5, hy + 7)], FUR)
    c.poly([(hx - 3, hy + 6), (hx - 6, hy + 10), (hx + 1, hy + 8)], FUR_SHADE)
    c.poly([(hx + 3, hy), (hx + 13, hy + 4), (hx + 12, hy + 6), (hx + 3, hy + 8)], FUR)
    c.rect(hx + 4, hy + 7, 8, 1, FUR_SHADE)
    c.rect(hx + 11, hy + 3, 2, 2, "#2a2f45")
    c.put(hx + 11, hy + 3, "#8a93b0")
    c.rect(hx - 1, hy - 6, 2, 2, visor_color(p))
    draw_visor(c, p, hx, hy)
    rows = MOUTHS.get(p.mouth, MOUTHS["smile"])
    if rows:
        draw_rows(c, rows, hx + 7 - len(rows[0]) // 2, hy + 6, "#3a3f58", "#ffffff", "#c44a7a")
    if p.blush > 0:
        c.rect(hx - 5, hy + 4, 3, 1, fade("#ff7aa8", p.blush))
        c.rect(hx + 5, hy + 4, 2, 1, fade("#ff7aa8", p.blush))


def draw_ears(c: Canvas, p: Pose, hx: int, hy: int) -> None:
    twitch = 1 if p.clip == "idle" and p.beat in (8, 9) else 0
    for back, base_l, base_r, tip, droop_tip in (
        (True, (hx - 8, hy - 3), (hx - 1, hy - 6), (hx - 7, hy - 16), (hx - 13, hy - 12)),
        (False, (hx, hy - 6), (hx + 7, hy - 3), (hx + 6, hy - 17), (hx + 12, hy - 13)),
    ):
        tx = tip[0] + (droop_tip[0] - tip[0]) * p.droop
        ty = tip[1] + (droop_tip[1] - tip[1]) * p.droop - p.flare * 2
        if not back:
            tx += twitch
        c.poly([base_l, (tx, ty), base_r], FUR_SHADE if back else FUR)
        mid = ((base_l[0] + base_r[0]) / 2, (base_l[1] + base_r[1]) / 2)
        inner = [
            (base_l[0] + (mid[0] - base_l[0]) * 0.35, base_l[1] + (mid[1] - base_l[1]) * 0.35 - 1),
            (mid[0] + (tx - mid[0]) * 0.75, mid[1] + (ty - mid[1]) * 0.75),
            (base_r[0] + (mid[0] - base_r[0]) * 0.35, base_r[1] + (mid[1] - base_r[1]) * 0.35 - 1),
        ]
        c.poly(inner, EAR_INNER if not back else shade(EAR_INNER, 0.8))
        c.put(tx, ty, ARMOR_DARK)


def draw_visor(c: Canvas, p: Pose, hx: int, hy: int) -> None:
    glow = visor_color(p)
    c.poly([(hx - 7, hy - 2), (hx + 8, hy - 3), (hx + 8, hy + 2), (hx - 6, hy + 3)], VISOR)
    c.line(hx - 7, hy - 2, hx + 8, hy - 3, "#3d4870")
    lx, ly = p.look
    if p.eyes != "none":
        draw_rows(c, eye_rows(p.eyes, False, EYES_SMALL), hx - 4 + lx, hy - 1 + ly, glow, "#ffffff", glow)
        draw_rows(c, eye_rows(p.eyes, True, EYES_SMALL), hx + 3 + lx, hy - 2 + ly, glow, "#ffffff", glow)
    if p.static > 0:
        for x in range(hx - 6, hx + 8):
            for y in range(hy - 2, hy + 3):
                if hash01(x, y, p.beat, 17) < p.static * 0.35:
                    c.put(x, y, fade(glow, 0.8))
    c.put(hx + 6, hy - 2, fade("#ffffff", 0.45))


def draw_holo(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    x0, y0 = 48 + ox, 49 + oy
    c.poly([(x0, y0), (x0 + 13, y0), (x0 + 11, y0 + 5), (x0 - 2, y0 + 5)], fade("#69f0ae", 0.28))
    c.line(x0, y0, x0 + 13, y0, fade("#b9ffd9", 0.9))
    for k in range(4):
        lit = (p.beat + k) % 4 == 0
        c.rect(x0 + 1 + k * 3, y0 + 2, 2, 1, fade("#e6fff2", 0.95 if lit else 0.45))
    sx, sy = 51 + ox, 35 + oy
    c.rect(sx, sy, 11, 8, fade("#69f0ae", 0.22))
    c.rect(sx, sy, 11, 1, fade("#b9ffd9", 0.9))
    for row in range(3):
        seed = row + p.beat // 2
        c.rect(sx + 2, sy + 2 + row * 2, 2 + int(hash01(seed, 51) * 7), 1, fade("#e6fff2", 0.9))


def anchors(p: Pose) -> Anchors:
    ox = round(p.sway) + p.shake
    oy = round(p.bob)
    return Anchors(
        top=(50 + ox, 15 + oy),
        eye=(36 + ox + p.look[0], 25 + oy),
        emitter=(44 + ox, 6 + oy),
        center=(34 + ox, 34 + oy),
        crown=(38 + ox, 6 + oy),
        back=(8 + ox, 36 + oy),
        sparkles=((6, 8), (58, 12), (55, 50), (12, 54)),
    )


def glows(p: Pose) -> list[tuple[str, int]]:
    return [(visor_color(p), 70), (tail_tones(p)[2], 50)] if p.glow > 0.2 else []


def quirk() -> list[Pose]:
    """Glances back, fans the tails one by one into a holo display, flashes, and settles."""
    script = [
        dict(eyes="open", look=(-1, 0)),
        dict(eyes="open", look=(-1, 0)),
        dict(eyes="happy", look=(-1, 0), extra={"tail_spin": (-10.0, 0.0, 0.0)}),
        dict(eyes="happy", extra={"tail_spin": (-20.0, -10.0, 0.0)}, flare=0.3),
        dict(eyes="happy", extra={"tail_spin": (-25.0, -18.0, 12.0)}, flare=0.6),
        dict(eyes="wide", extra={"tail_spin": (-20.0, -5.0, 25.0)}, flare=0.9, bob=-1),
        dict(eyes="star", mouth="open", extra={"tail_spin": (-15.0, 0.0, 30.0)}, flare=1.0, bob=-2, mood="party"),
        dict(eyes="star", mouth="open", extra={"tail_spin": (-15.0, 0.0, 30.0)}, flare=1.0, bob=-2, mood="party", fx=(("burst", 0.2),)),
        dict(eyes="star", mouth="open", extra={"tail_spin": (-15.0, 0.0, 30.0)}, flare=1.0, bob=-1, mood="party", fx=(("burst", 0.5),)),
        dict(eyes="happy", mouth="grin", extra={"tail_spin": (-10.0, 0.0, 20.0)}, flare=0.8, mood="party", fx=(("burst", 0.8),)),
        dict(eyes="happy", mouth="grin", extra={"tail_spin": (-5.0, 0.0, 10.0)}, flare=0.6),
        dict(eyes="happy", mouth="grin", flare=0.4),
        dict(eyes="open", flare=0.2),
        dict(eyes="open", look=(1, 0)),
        dict(eyes="blink", look=(1, 0)),
        dict(eyes="open", look=(1, 0)),
        dict(eyes="open"),
        dict(eyes="open"),
    ]
    poses = keyed("quirk", script)
    return [replace(p, t=i / len(poses)) for i, p in enumerate(poses)]


def build() -> tuple[dict, list]:
    poses = flagship_poses(quirk())
    poses["working"] = [replace(p, fx=()) for p in poses["working"]]
    return META, build_clips(poses, flagship_looping(), draw, anchors, glows)

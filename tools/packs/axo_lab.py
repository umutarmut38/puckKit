"""AXO-LAB: a bioluminescent axolotl swimming inside an anti-gravity glass hover pod."""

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
from pixel_kit import Canvas, fade, hash01, mix, shade

META = {
    "id": "axo-lab",
    "name": "AXO-LAB",
    "description": "Bioluminescent axolotl in an anti-gravity glass hover pod",
    "quirk_clip": "quirk",
    "quirk_after_loops": 3,
    "petted_clip": "petted",
    "aliases": FLAGSHIP_ALIASES,
    "transitions": FLAGSHIP_TRANSITIONS,
}

BODY = "#ffb6d3"
BODY_LIGHT = "#ffd6e8"
BODY_SHADE = "#ec7fae"
BODY_LINE = "#7d2453"
GILL = "#d2337a"
FACE = "#3a1230"
DOME_X, DOME_Y, DOME_R = 32, 28, 17

WATERS = {
    "idle": ("#2fb8d6", "#ff7ac0"),
    "sleep": ("#1f4f8f", "#b06a98"),
    "work": ("#25c9a4", "#3df2c4"),
    "think": ("#5b6fd6", "#c3a6ff"),
    "happy": ("#45d3f0", "#ff9ad5"),
    "sad": ("#2a5aa3", "#8fb4ff"),
    "angry": ("#d4574c", "#ff8a3d"),
    "error": ("#6e2a48", "#ff3d64"),
    "love": ("#ef7cba", "#ffd0ea"),
}
PARTY = ("#ff7ac0", "#ffd43b", "#4dd4ff", "#69f0ae")


def water_colors(p: Pose) -> tuple[str, str]:
    """Returns the water tint and the glowing accent for a pose."""
    if p.mood == "party":
        accent = PARTY[(p.beat // 2) % len(PARTY)]
        return mix("#45d3f0", accent, 0.25), accent
    water, accent = WATERS.get(p.mood, WATERS["idle"])
    level = 0.0 if p.glow < 0.05 else 0.5 + 0.5 * min(1.0, p.glow)
    return mix("#0b1630", water, level), mix("#2a2238", accent, level)


def draw(c: Canvas, p: Pose) -> None:
    ox = round(p.sway)
    oy = round(p.bob)
    draw_thruster(c, p, ox, oy)
    draw_base(c, p, ox, oy)
    draw_dome(c, p, ox, oy)
    draw_base_lip(c, p, ox, oy)
    if p.mood == "work":
        draw_holo(c, p, ox, oy)


def draw_thruster(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    _, accent = water_colors(p)
    c.poly([(27 + ox, 53 + oy), (37 + ox, 53 + oy), (35 + ox, 57 + oy), (29 + ox, 57 + oy)], "#3a4462")
    c.rect(29 + ox, 57 + oy, 6, 1, "#262e45")
    if p.mood == "sleep" or p.glow < 0.05:
        c.rect(30 + ox, 58 + oy, 4, 1, fade(accent, 0.35))
        return
    length = 3 + (p.beat * 7) % 3
    if p.mood in ("happy", "party") or p.bob < -1:
        length += 2
    if p.mood == "error":
        length = int(hash01(p.beat, 3) * 5)
    for k in range(length):
        width = max(1, 6 - k)
        col = mix("#ffffff", "#6ee7ff", k / max(1, length - 1))
        c.rect(32 + ox - width / 2, 58 + oy + k, width, 1, fade(col, 1 - k / (length + 1)))


def draw_base(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    c.ellipse(32 + ox, 49 + oy, 22, 5.5, "#4d5876")
    c.ellipse(32 + ox, 50 + oy, 21, 4, "#3a4462")
    c.ellipse(32 + ox, 46 + oy, 20, 4, "#8e9ab8")
    c.ellipse(32 + ox, 45.5 + oy, 18, 2.8, "#b5c0d8")
    c.ellipse(32 + ox, 45.5 + oy, 16, 2, "#6f7b99")


def draw_base_lip(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    _, accent = water_colors(p)
    for x in range(14, 51):
        dx = (x - 32) / 18.5
        if abs(dx) > 1:
            continue
        y = 45.5 + 2.8 * math.sqrt(1 - dx * dx)
        c.put(x + ox, y + oy, "#c9d3e6")
        c.put(x + ox, y + oy + 1, "#7d89a6")
    chase = p.beat % 5
    for k, ang in enumerate((150, 120, 90, 60, 30)):
        a = math.radians(ang)
        x = 32 + 19 * math.cos(a) + ox
        y = 49.5 + 4.5 * math.sin(a) + oy
        lit = p.mood != "sleep" and (k == chase or p.mood in ("happy", "party", "love"))
        col = accent if p.mood != "party" else PARTY[(k + p.beat) % len(PARTY)]
        if p.mood == "sleep":
            lit = k == 2 and p.beat % 12 < 6
        c.rect(x - 1, y - 0.5, 2, 2, col if lit else shade(col, 0.45))
        if lit:
            c.put(x - 1, y - 0.5, "#ffffff")


def inside_dome(ox: int, oy: int, r: float = DOME_R - 1.5):
    """Returns a predicate for pixels inside the glass dome."""

    def keep(x: int, y: int) -> bool:
        return (x - DOME_X - ox) ** 2 + (y - DOME_Y - oy) ** 2 <= r * r and y <= DOME_Y + oy + 16

    return keep


def draw_dome(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    water, accent = water_colors(p)
    cx, cy = DOME_X + ox, DOME_Y + oy
    keep = inside_dome(ox, oy)
    for y in range(cy - DOME_R, cy + 17):
        for x in range(cx - DOME_R, cx + DOME_R + 1):
            if not keep(x, y):
                continue
            surface = cy - 12 + round(osc(p.t, 1, x / 9) * 0.8)
            if y < surface:
                c.put(x, y, fade("#d9f3ff", 0.35))
            elif y == surface:
                c.put(x, y, mix(water, "#ffffff", 0.55))
            else:
                depth = (y - surface) / 30
                c.put(x, y, fade(mix(water, "#0b1630", depth * 0.5), 0.86))
    if p.mood == "error":
        c.dither(cx - 16, cy - 10, cx + 16, cy + 16, fade("#2b0f1e", 0.5), 0.5)
    draw_bubbles(c, p, cx, cy, accent)
    axo = Canvas()
    draw_axolotl(axo, p, accent)
    swim = p.extra.get("swim", (0, 0, False))
    if swim[2]:
        axo = axo.mirrored()
    lag = round(-p.bob * 0.3) + round(osc(p.t, 1, 0.25) * 0.8)
    c.blit(axo.shifted(ox + swim[0], oy + swim[1] + lag).masked(keep))
    bubble = p.extra.get("big_bubble")
    if bubble:
        bx, by, br = bubble
        c.disc(cx + bx, cy + by, br, fade("#e6fbff", 0.35))
        c.ring(cx + bx, cy + by, br, fade("#ffffff", 0.9))
        c.put(cx + bx - br / 2, cy + by - br / 2, "#ffffff")
    c.ring(cx, cy, DOME_R + 0.5, fade("#e3f6ff", 0.75), 1.3)
    c.curve((cx - 13, cy - 2), (cx - 13, cy - 13), (cx - 3, cy - 15), fade("#ffffff", 0.75))
    c.put(cx - 10, cy - 4, fade("#ffffff", 0.8))
    c.put(cx + 12, cy + 8, fade("#ffffff", 0.5))
    if p.mood == "error":
        crack = [(cx + 8, cy - 11), (cx + 6, cy - 7), (cx + 9, cy - 4), (cx + 7, cy)]
        for a, b in zip(crack, crack[1:]):
            c.line(a[0], a[1], b[0], b[1], fade("#ffffff", 0.9))
    draw_cap(c, p, cx, cy, accent)


def draw_bubbles(c: Canvas, p: Pose, cx: int, cy: int, accent) -> None:
    speed = 2 if p.mood in ("angry", "party") else 1
    count = 2 if p.mood == "sleep" else 4 if p.mood != "angry" else 7
    for j in range(count):
        u = (p.t * speed + hash01(j, 21)) % 1.0
        x = cx - 11 + hash01(j, 22) * 22 + osc(u, 1.5) * 1.2
        y = cy + 14 - u * 25
        r = 1.0 if j % 2 else 1.6
        c.ring(x, y, r, fade("#f0fdff", 0.85))
        c.put(x - 0.5, y - 0.5, "#ffffff")


def draw_cap(c: Canvas, p: Pose, cx: int, cy: int, accent) -> None:
    c.round_rect(cx - 4, cy - DOME_R - 2, 9, 3, 1, "#7d89a6")
    c.rect(cx - 3, cy - DOME_R - 2, 7, 1, "#c9d3e6")
    beacon = accent
    if p.mood == "error":
        beacon = "#ff3d64" if p.beat % 2 == 0 else "#5a1a28"
    c.rect(cx - 1, cy - DOME_R - 4, 3, 2, beacon)
    c.put(cx - 1, cy - DOME_R - 4, "#ffffff")


def draw_axolotl(c: Canvas, p: Pose, accent) -> None:
    ax, ay = 34, 29 + sink(p)
    puff = 1 if p.mood == "angry" else 0
    head_rx = 7 + p.squash * 1.5 + puff
    head_ry = 5 - p.squash * 1.5 + puff * 0.5
    wave = osc(p.t, 2 if p.mood in ("work", "happy", "party") else 1) * 1.6
    draw_tail(c, ax, ay, wave)
    c.ellipse(ax - 6, ay + 5, 5.5, 3, BODY)
    c.ellipse(ax - 5, ay + 6.5, 4, 1.3, BODY_LIGHT)
    draw_limbs(c, p, ax, ay)
    draw_gills(c, p, ax, ay, accent, head_rx)
    c.ellipse(ax, ay, head_rx, head_ry, BODY)
    c.ellipse(ax + 1, ay + 2.5, head_rx - 2.5, 1.6, BODY_LIGHT)
    c.rect(ax - 4, ay - 4, 3, 1, fade("#ffffff", 0.5))
    draw_axo_face(c, p, ax, ay)
    c.outline(BODY_LINE)


def sink(p: Pose) -> int:
    """Returns how far the axolotl settles toward the pod floor when tired, sad, or squished."""
    return round(p.droop * 5) + round(max(0.0, p.squash) * 3)


def draw_tail(c: Canvas, ax: int, ay: int, wave: float) -> None:
    for k in range(10):
        u = k / 9
        x = ax - 10 - u * 8
        y = ay + 5 - u * 2 + wave * u * u
        r = 2.4 - u * 1.8
        c.disc(x, y - r - 0.2, 0.7, fade(BODY_LIGHT, 0.8))
        c.disc(x, y, r, BODY if k < 7 else BODY_SHADE)


def draw_limbs(c: Canvas, p: Pose, ax: int, ay: int) -> None:
    c.rect(ax - 10, ay + 7, 2, 2, BODY_SHADE)
    front = {
        "type_a": (ax + 3, ay + 5),
        "type_b": (ax + 3, ay + 7),
        "up": (ax + 5, ay + 2),
        "cheer_a": (ax + 5, ay + 1),
        "cheer_b": (ax + 6, ay + 3),
        "chin": (ax + 2, ay + 4),
        "fist": (ax + 2, ay + 7),
    }.get(p.arm, (ax, ay + 8))
    c.line(ax - 1, ay + 5, front[0], front[1], BODY_SHADE, 2)
    c.rect(ax - 4, ay + 7, 2, 2, BODY_SHADE)


def draw_gills(c: Canvas, p: Pose, ax: int, ay: int, accent, head_rx: float) -> None:
    for side in (-1, 1):
        root_x = ax + side * (head_rx - 1.5)
        for k in range(3):
            base = (-160 + k * 30) if side < 0 else (-20 - k * 30)
            spread = p.flare * 12 * (k - 1) * (1 if side < 0 else -1)
            droop = p.droop * 60 * (-1 if side < 0 else 1)
            wiggle = osc(p.t, 1, k * 0.2 + (0.5 if side > 0 else 0)) * 8
            ang = math.radians(base + spread + droop + wiggle)
            length = 4.5 + p.flare * 1.5 - p.droop * 0.5
            rx, ry = root_x, ay - 2.5 + k * 1.2
            tx, ty = rx + math.cos(ang) * length, ry + math.sin(ang) * length
            c.line(rx, ry, tx, ty, GILL)
            mx, my = rx + (tx - rx) * 0.55, ry + (ty - ry) * 0.55
            c.put(mx - math.sin(ang), my + math.cos(ang), fade(accent, 0.85))
            c.put(mx + math.sin(ang), my - math.cos(ang), fade(accent, 0.6))
            c.disc(tx, ty, 1.0, accent)
            c.put(tx, ty, mix(accent, "#ffffff", 0.6))


def draw_axo_face(c: Canvas, p: Pose, ax: int, ay: int) -> None:
    lx, ly = p.look
    if p.eyes != "none":
        draw_rows(c, eye_rows(p.eyes, False, EYES_SMALL), ax - 4 + lx, ay - 2 + ly, FACE, "#ffffff", FACE)
        draw_rows(c, eye_rows(p.eyes, True, EYES_SMALL), ax + 2 + lx, ay - 2 + ly, FACE, "#ffffff", FACE)
    rows = MOUTHS.get(p.mouth, MOUTHS["smile"])
    if rows:
        draw_rows(c, rows, ax + lx - len(rows[0]) // 2, ay + 1, "#a3305f", "#ffffff", "#5c1638")
    if p.blush > 0 or p.mood in ("idle", "happy", "love", "party"):
        alpha = max(0.5, p.blush)
        c.rect(ax - 6 + lx, ay + 1, 2, 1, fade("#ff4f8b", alpha))
        c.rect(ax + 5 + lx, ay + 1, 2, 1, fade("#ff4f8b", alpha))


def draw_holo(c: Canvas, p: Pose, ox: int, oy: int) -> None:
    x0, y0 = 50 + ox, 19 + oy
    c.rect(x0, y0, 12, 10, fade("#3df2c4", 0.25))
    c.rect(x0, y0, 12, 1, fade("#a7fff0", 0.9))
    c.rect(x0, y0 + 9, 12, 1, fade("#a7fff0", 0.9))
    for row in range(3):
        seed = row + p.beat // 2
        length = 3 + int(hash01(seed, 41) * 7)
        c.rect(x0 + 2, y0 + 2 + row * 2, length, 1, fade("#d2fff6", 0.95))
    c.line(x0 - 1, y0 + 10, x0 - 4, y0 + 13, fade("#a7fff0", 0.6))
    ping = (p.beat % 6) * 2
    if ping:
        c.ring(DOME_X + ox, DOME_Y + oy, DOME_R + ping, fade("#a7fff0", 0.55 - ping / 30))


def anchors(p: Pose) -> Anchors:
    ox = round(p.sway) + p.shake
    oy = round(p.bob)
    return Anchors(
        top=(45 + ox, 17 + oy),
        eye=(31 + ox, 30 + oy + sink(p)),
        emitter=(32 + ox, 8 + oy),
        center=(32 + ox, 30 + oy),
        crown=(32 + ox, 9 + oy),
        back=(10 + ox, 18 + oy),
        sparkles=((9, 12), (56, 18), (8, 38), (57, 44)),
    )


def glows(p: Pose) -> list[tuple[str, int]]:
    _, accent = water_colors(p)
    return [(accent, 60)] if p.glow > 0.2 else []


def quirk() -> list[Pose]:
    """Swims a loop around the pod, blows a big bubble, and pops it with a grin."""
    path = [
        (0, 0, False), (-2, 0, True), (-4, -1, True), (-6, -2, True),
        (-5, -4, False), (-2, -6, False), (1, -5, False), (3, -3, False),
        (3, -1, False), (2, 0, False),
    ]
    script = [dict(mood="idle", eyes="open", extra={"swim": s}, t=0.0) for s in path]
    for k, s in enumerate(script):
        s["eyes"] = "happy" if 3 <= k <= 6 else "open"
        s["mouth"] = "grin" if 3 <= k <= 6 else "smile"
    for r in (1.5, 2.5, 3.5, 4.5):
        script.append(dict(mood="idle", eyes="focus", mouth="o", extra={"swim": (2, 0, False), "big_bubble": (12, -4 - r, r)}))
    script.append(dict(mood="happy", eyes="wide", mouth="open", extra={"swim": (2, 0, False)}, fx=(("burst", 0.1),)))
    script.append(dict(mood="happy", eyes="happy", mouth="grin", blush=1.0, extra={"swim": (1, 0, False)}, fx=(("burst", 0.5),)))
    script.append(dict(mood="happy", eyes="happy", mouth="grin", blush=0.6))
    script.append(dict(mood="idle", eyes="open", mouth="smile"))
    poses = keyed("quirk", [{k: v for k, v in s.items() if k != "t"} for s in script])
    return [replace(p, t=i / len(poses)) for i, p in enumerate(poses)]


def with_lab_touches(poses: dict[str, list[Pose]]) -> dict[str, list[Pose]]:
    """Swaps the gear for the holo panel while working and twirls the axolotl when celebrating."""
    poses["working"] = [replace(p, fx=()) for p in poses["working"]]
    poses["celebrate"] = [
        replace(p, extra={"swim": (0, 0, (p.beat // 4) % 2 == 1)}) for p in poses["celebrate"]
    ]
    return poses


def build() -> tuple[dict, list]:
    poses = with_lab_touches(flagship_poses(quirk()))
    return META, build_clips(poses, flagship_looping(), draw, anchors, glows)

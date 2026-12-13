"""Poses, easing, mood particles, and the standard clip choreography shared by every starter pack."""

from __future__ import annotations

import math
from dataclasses import dataclass, field, replace
from typing import Callable, Sequence

from pixel_kit import Canvas, Clip, fade, glyph, hash01, mix, twinkle

TAU = 2 * math.pi
OUTLINE = "#11131f"

FLAGSHIP_LOOPS = ("idle", "sleep", "working", "thinking", "happy", "celebrate", "sad", "angry", "error")
FLAGSHIP_BRIDGES = ("wake_up", "fall_asleep", "into_happy", "into_error", "recover_error")
LIGHTWEIGHT_LOOPS = ("idle", "sleep", "working", "happy", "error")

FLAGSHIP_ALIASES = {
    "building": "working",
    "running": "working",
    "judging": "thinking",
    "crashed": "error",
}

FLAGSHIP_TRANSITIONS = [
    {"from": "sleep", "to": "*", "clip": "wake_up"},
    {"from": "*", "to": "sleep", "clip": "fall_asleep"},
    {"from": "error", "to": "*", "clip": "recover_error"},
    {"from": "*", "to": "error", "clip": "into_error"},
    {"from": "*", "to": "happy", "clip": "into_happy"},
    {"from": "*", "to": "celebrate", "clip": "into_happy"},
]


@dataclass(frozen=True)
class Pose:
    """Everything a character renderer needs to draw one frame."""

    clip: str = "idle"
    beat: int = 0
    t: float = 0.0
    bob: float = 0.0
    sway: float = 0.0
    squash: float = 0.0
    eyes: str = "open"
    mouth: str = "smile"
    look: tuple[int, int] = (0, 0)
    blush: float = 0.0
    mood: str = "idle"
    glow: float = 1.0
    arm: str = "rest"
    droop: float = 0.0
    flare: float = 0.0
    shake: int = 0
    glitch: float = 0.0
    static: float = 0.0
    fx: tuple = ()
    extra: dict = field(default_factory=dict)


@dataclass(frozen=True)
class Anchors:
    """Points on a character where mood particles attach, already offset by the pose."""

    top: tuple[float, float]
    eye: tuple[float, float]
    emitter: tuple[float, float]
    center: tuple[float, float]
    crown: tuple[float, float] = (32, 12)
    back: tuple[float, float] = (12, 14)
    sparkles: Sequence[tuple[float, float]] = ()


def osc(t: float, cycles: float = 1.0, phase: float = 0.0) -> float:
    """Returns `sin` of the loop phase `t`, completing `cycles` full waves per loop."""
    return math.sin(TAU * (t * cycles + phase))


def breathe(t: float, depth: float = 1.0) -> float:
    """Returns a 0..-depth vertical offset that rises once per loop like a breath."""
    return -round((1 - math.cos(TAU * t)) / 2 * depth)


# ---------------------------------------------------------------------------
# Standard loops
# ---------------------------------------------------------------------------


def idle(n: int = 24) -> list[Pose]:
    """Calm breathing with a glance to the side and one blink per loop."""
    out = []
    for i in range(n):
        t = i / n
        eyes = {n - 6: "half", n - 5: "blink", n - 4: "half"}.get(i, "open")
        look = (1, 0) if n // 4 <= i < n // 2 else (0, 0)
        out.append(Pose(clip="idle", beat=i, t=t, bob=breathe(t), eyes=eyes, look=look, mood="idle"))
    return out


def sleep(n: int = 24) -> list[Pose]:
    """Slumped slow breathing with closed eyes and rising Zs."""
    out = []
    for i in range(n):
        t = i / n
        inhale = (1 - math.cos(TAU * t)) / 2
        out.append(
            Pose(
                clip="sleep",
                beat=i,
                t=t,
                bob=2 - round(inhale),
                squash=0.2 - 0.2 * inhale,
                eyes="closed",
                mouth="o" if inhale > 0.6 else "sleep",
                mood="sleep",
                glow=0.35 + 0.1 * inhale,
                droop=1.0,
                fx=(("zzz", t),),
            )
        )
    return out


def working(n: int = 12) -> list[Pose]:
    """Focused fast typing with a tiny jitter."""
    out = []
    for i in range(n):
        t = i / n
        out.append(
            Pose(
                clip="working",
                beat=i,
                t=t,
                bob=-1 if i % 4 in (1, 2) else 0,
                eyes="blink" if i == n - 3 else "focus",
                mouth="o" if i % 6 == 3 else "flat",
                look=(1, 1),
                mood="work",
                arm="type_a" if i % 4 < 2 else "type_b",
                fx=(("gear", t),),
            )
        )
    return out


def thinking(n: int = 16) -> list[Pose]:
    """Slow lean while looking up with a thought bubble."""
    out = []
    for i in range(n):
        t = i / n
        out.append(
            Pose(
                clip="thinking",
                beat=i,
                t=t,
                sway=round(osc(t)),
                bob=breathe(t),
                eyes="blink" if i == n // 2 + 2 else "up",
                mouth="hmm",
                look=(1, -1),
                mood="think",
                arm="chin",
                fx=(("dots", t),),
            )
        )
    return out


def happy(n: int = 12) -> list[Pose]:
    """Two springy hops per loop with sparkles."""
    out = []
    for i in range(n):
        t = i / n
        height = abs(osc(t, 1.0))
        out.append(
            Pose(
                clip="happy",
                beat=i,
                t=t,
                bob=-round(height * 4),
                squash=0.4 if height < 0.1 else -0.25 * height,
                eyes="happy",
                mouth="grin",
                blush=0.8,
                mood="happy",
                flare=0.6,
                arm="up" if height > 0.5 else "rest",
                fx=(("sparkle", t), ("notes", t)),
            )
        )
    return out


def celebrate(n: int = 16) -> list[Pose]:
    """Big cheering jumps under falling confetti."""
    out = []
    for i in range(n):
        t = i / n
        height = abs(osc(t, 1.0))
        out.append(
            Pose(
                clip="celebrate",
                beat=i,
                t=t,
                bob=-round(height * 5),
                squash=0.45 if height < 0.1 else -0.3 * height,
                eyes="star" if i % 4 < 2 else "happy",
                mouth="open",
                blush=1.0,
                mood="party",
                flare=1.0,
                arm="cheer_a" if i % 4 < 2 else "cheer_b",
                fx=(("confetti", t), ("sparkle", t)),
            )
        )
    return out


def sad(n: int = 16) -> list[Pose]:
    """Drooping, sniffling, and a little rain cloud."""
    out = []
    for i in range(n):
        t = i / n
        out.append(
            Pose(
                clip="sad",
                beat=i,
                t=t,
                bob=2 + (1 if i % 8 in (5, 6) else 0),
                sway=-round(osc(t) * 0.6),
                eyes="sad",
                mouth="frown",
                look=(0, 1),
                mood="sad",
                glow=0.6,
                droop=1.0,
                fx=(("rain", t), ("tear", t)),
            )
        )
    return out


def angry(n: int = 12) -> list[Pose]:
    """Stomping and shaking with steam and an anger mark."""
    jitter = (1, -1, 1, 0, -1, 1, -1, 0, 1, -1, 0, -1)
    out = []
    for i in range(n):
        t = i / n
        out.append(
            Pose(
                clip="angry",
                beat=i,
                t=t,
                bob=-1 if i % 6 < 2 else 0,
                squash=0.25 if i % 6 == 2 else 0.0,
                shake=jitter[i % len(jitter)],
                eyes="angry",
                mouth="grit",
                mood="angry",
                flare=1.0,
                arm="fist",
                fx=(("steam", t), ("vein", t)),
            )
        )
    return out


def error(n: int = 12) -> list[Pose]:
    """Glitching and sparking with crossed-out eyes."""
    spikes = (0.8, 0.5, 0.15, 0.0, 0.2, 1.0, 0.1, 0.0, 0.0, 0.6, 0.3, 0.0)
    out = []
    for i in range(n):
        t = i / n
        g = spikes[i % len(spikes)]
        out.append(
            Pose(
                clip="error",
                beat=i,
                t=t,
                bob=1,
                shake=(1 if i % 2 else -1) if g > 0.5 else 0,
                eyes="spiral" if i in (5, 6) else "x",
                mouth="wobble",
                mood="error",
                glitch=g,
                static=0.15 + 0.4 * g,
                droop=0.4,
                fx=(("sparks", t), ("bang", t)),
            )
        )
    return out


def petted(n: int = 12) -> list[Pose]:
    """Squished by a click, then a happy wiggle with floating hearts."""
    bobs = (1, 2, 0, -2, -1, 0, 0, -1, 0, 0, -1, 0)
    squash = (0.4, 0.6, 0.0, -0.3, -0.1, 0.15, 0.0, 0.0, 0.1, 0.0, 0.0, 0.0)
    out = []
    for i in range(n):
        t = i / n
        out.append(
            Pose(
                clip="petted",
                beat=i,
                t=t,
                bob=bobs[i % len(bobs)],
                squash=squash[i % len(squash)],
                sway=round(osc(t, 2) * 0.6) if i > 4 else 0,
                eyes="happy",
                mouth="cat",
                blush=1.0,
                mood="love",
                flare=0.4,
                fx=(("hearts", t),),
            )
        )
    return out


# ---------------------------------------------------------------------------
# Transition bridges
# ---------------------------------------------------------------------------


def wake_up(n: int = 8) -> list[Pose]:
    """From slumped sleep through a stretch and yawn to alert idle."""
    script = (
        dict(bob=2, eyes="closed", mouth="sleep", mood="sleep", glow=0.35, droop=1.0),
        dict(bob=2, eyes="closed", mouth="sleep", mood="sleep", glow=0.5, droop=0.9),
        dict(bob=1, eyes="half", mouth="flat", mood="idle", glow=0.7, droop=0.7),
        dict(bob=-1, squash=-0.3, eyes="closed", mouth="yawn", mood="idle", glow=0.85, droop=0.4, arm="up"),
        dict(bob=-2, squash=-0.4, eyes="closed", mouth="yawn", mood="idle", glow=1.0, droop=0.2, arm="up"),
        dict(bob=0, squash=0.2, eyes="wide", mouth="o", mood="idle", flare=0.4, fx=(("sparkle", 0.3),)),
        dict(bob=0, eyes="blink", mouth="smile", mood="idle"),
        dict(bob=0, eyes="open", mouth="smile", mood="idle"),
    )
    return bridge("wake_up", script, n)


def fall_asleep(n: int = 8) -> list[Pose]:
    """From idle through a yawn and heavy eyelids into sleep."""
    script = (
        dict(bob=0, eyes="open", mood="idle"),
        dict(bob=0, eyes="half", mood="idle", droop=0.1),
        dict(bob=-1, squash=-0.2, eyes="closed", mouth="yawn", mood="idle", droop=0.2, arm="up"),
        dict(bob=-1, squash=-0.2, eyes="closed", mouth="yawn", mood="idle", droop=0.3, arm="up"),
        dict(bob=0, eyes="half", mouth="flat", mood="idle", glow=0.8, droop=0.5),
        dict(bob=1, eyes="closed", mouth="sleep", mood="sleep", glow=0.6, droop=0.7),
        dict(bob=2, eyes="closed", mouth="sleep", mood="sleep", glow=0.45, droop=0.9, squash=0.1),
        dict(bob=2, eyes="closed", mouth="sleep", mood="sleep", glow=0.35, droop=1.0, squash=0.2),
    )
    return bridge("fall_asleep", script, n)


def into_happy(n: int = 6) -> list[Pose]:
    """A crouch, a launch, and a sparkle burst that lands in the happy loop."""
    script = (
        dict(bob=0, eyes="open", mood="idle"),
        dict(bob=2, squash=0.5, eyes="happy", mouth="grin", mood="happy", blush=0.5),
        dict(bob=-4, squash=-0.35, eyes="happy", mouth="open", mood="happy", blush=0.8, flare=0.6, arm="up", fx=(("burst", 0.2),)),
        dict(bob=-5, squash=-0.2, eyes="star", mouth="open", mood="happy", blush=0.8, flare=0.8, arm="up", fx=(("burst", 0.55),)),
        dict(bob=-3, eyes="happy", mouth="grin", mood="happy", blush=0.8, flare=0.6, fx=(("burst", 0.85),)),
        dict(bob=0, squash=0.35, eyes="happy", mouth="grin", mood="happy", blush=0.8, flare=0.6),
    )
    return bridge("into_happy", script, n)


def into_error(n: int = 6) -> list[Pose]:
    """A shocked flinch that tears into a glitching error face."""
    script = (
        dict(eyes="wide", mouth="o", mood="idle", fx=(("bang", 0.0),)),
        dict(eyes="wide", mouth="o", mood="idle", glitch=0.4, shake=1, flare=0.6, fx=(("bang", 0.1),)),
        dict(eyes="x", mouth="wobble", mood="error", glitch=1.0, static=1.0, shake=-2, fx=(("sparks", 0.2),)),
        dict(eyes="x", mouth="wobble", mood="error", glitch=0.3, static=0.6, shake=1, bob=1),
        dict(eyes="spiral", mouth="wobble", mood="error", glitch=0.8, static=0.8, bob=1, fx=(("sparks", 0.6),)),
        dict(eyes="x", mouth="wobble", mood="error", glitch=0.2, static=0.4, bob=1, droop=0.4),
    )
    return bridge("into_error", script, n)


def recover_error(n: int = 8) -> list[Pose]:
    """Static, a blackout, a reboot blink, and a relieved shake back to idle."""
    script = (
        dict(eyes="x", mouth="wobble", mood="error", glitch=0.5, static=0.6, bob=1, droop=0.4),
        dict(eyes="none", mouth="none", mood="error", glitch=0.6, static=1.0, bob=1, droop=0.3),
        dict(eyes="none", mouth="none", mood="idle", glow=0.0, static=0.4, bob=1, droop=0.2),
        dict(eyes="closed", mouth="flat", mood="idle", glow=0.35, bob=0),
        dict(eyes="blink", mouth="flat", mood="idle", glow=0.7, bob=0),
        dict(eyes="open", mouth="smile", mood="idle", fx=(("check", 0.2),)),
        dict(eyes="happy", mouth="smile", mood="idle", sway=-1, fx=(("check", 0.6),)),
        dict(eyes="open", mouth="smile", mood="idle"),
    )
    return bridge("recover_error", script, n)


def bridge(name: str, script: Sequence[dict], n: int) -> list[Pose]:
    """Turns a bridge script of exactly `n` keyframes into poses."""
    assert len(script) == n, f"{name} needs {n} keyframes"
    return keyed(name, script)


def keyed(name: str, script: Sequence[dict]) -> list[Pose]:
    """Turns a keyframe script into poses, one keyframe per frame."""
    n = len(script)
    return [Pose(clip=name, beat=i, t=i / max(1, n - 1), **keys) for i, keys in enumerate(script)]


# ---------------------------------------------------------------------------
# Mood particles
# ---------------------------------------------------------------------------

ZZZ = "#dbe4ff"
HEART = "#ff5d8f"
HEART_SHINE = "#ffd1de"
SPARK_CORE = "#ffffff"
SPARK_ARM = "#ffe066"
CONFETTI = ("#ff5d8f", "#ffd43b", "#4dd4ff", "#69f0ae", "#b197fc", "#ff922b")


def draw_fx(c: Canvas, p: Pose, a: Anchors) -> None:
    """Draws every particle effect listed in the pose."""
    for kind, t, *_ in p.fx:
        PARTICLES[kind](c, t, p, a)


def fx_zzz(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.top
    for k in range(3):
        u = (t + k / 3) % 1.0
        name = "z3" if u < 0.34 else "z4" if u < 0.67 else "z5"
        size = int(name[1])
        alpha = min(1.0, u / 0.12, (1 - u) / 0.15)
        x = x0 + 1 + u * 5 + osc(u, 1) * 1.2
        y = y0 - u * 13
        glyph(c, name, x, y - size, fade(ZZZ, alpha))


def fx_hearts(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.top
    for k, (name, dx) in enumerate((("heart7", 4), ("heart5", -8))):
        u = (t + k * 0.5) % 1.0
        alpha = min(1.0, u / 0.1, (1 - u) / 0.2)
        x = x0 + dx + osc(u, 1.5) * 2
        y = y0 + 2 - u * 14
        glyph(c, name, x, y, fade(HEART, alpha))
        c.put(x + 1, y + 1, fade(HEART_SHINE, alpha))


def fx_sparkle(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    for j, (x, y) in enumerate(a.sparkles):
        u = (t * 2 + j * 0.37) % 1.0
        size = round(2.4 * math.sin(math.pi * u))
        twinkle(c, x, y, size, SPARK_CORE, SPARK_ARM)


def fx_burst(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    cx, cy = a.center
    radius = 8 + t * 18
    for k in range(8):
        ang = k * TAU / 8 + 0.2
        x = cx + math.cos(ang) * radius
        y = cy + math.sin(ang) * radius * 0.85
        twinkle(c, x, y, 2 if k % 2 else 1, SPARK_CORE, mix(SPARK_ARM, HEART, 0.3 * (k % 2)))


def fx_confetti(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    for j in range(16):
        speed = 1 + j % 2
        u = (t * speed + hash01(j, 7)) % 1.0
        x = 3 + hash01(j, 3) * 58 + osc(u, 2, hash01(j, 5)) * 2
        y = -3 + u * 68
        col = CONFETTI[j % len(CONFETTI)]
        if (p.beat + j) % 2:
            c.rect(x, y, 2, 1, col)
        else:
            c.rect(x, y, 1, 2, col)


def fx_notes(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    u = t % 1.0
    alpha = min(1.0, u / 0.15, (1 - u) / 0.2)
    x0, y0 = a.back
    glyph(c, "note", x0 - u * 4, y0 - u * 10 + osc(u, 2), fade("#8ce99a", alpha))


def fx_dots(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.top
    lift = round(osc(t))
    bx, by = x0 + 9, y0 - 7 + lift
    c.disc(x0 + 1, y0 + 1, 1.0, "#e9ecf5")
    c.disc(x0 + 4, y0 - 2 + lift, 1.4, "#e9ecf5")
    c.ellipse(bx, by, 7.5, 5, "#e9ecf5")
    shown = int(t * 4) % 4
    for k in range(shown):
        c.rect(bx - 4 + k * 3, by, 2, 2, "#5b6478")


def fx_gear(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.top
    cx, cy = x0 + 6, y0 - 3
    turn = t * TAU / 3
    for k in range(6):
        ang = turn + k * TAU / 6
        c.rect(cx + math.cos(ang) * 3.6 - 0.5, cy + math.sin(ang) * 3.6 - 0.5, 2, 2, "#9aa5bd")
    c.disc(cx, cy, 3.0, "#c3cbe0")
    c.disc(cx, cy, 1.2, "#3b4258")


def fx_steam(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.crown
    for k, side in enumerate((-1, 1)):
        u = (t * 2 + k * 0.5) % 1.0
        x = x0 + side * (8 + u * 4)
        y = y0 + 2 - u * 10
        c.disc(x, y, 1.6 + u * 2.2, fade("#f4f6fb", 1 - u * 0.75))
        c.disc(x - 1, y - 1, 0.8 + u, fade("#ffffff", 1 - u))


def fx_vein(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.top
    big = p.beat % 4 < 2
    rows = (
        (".#.#.", "##.##", ".....", "##.##", ".#.#.")
        if big
        else (".#.", "#.#", ".#.")
    )
    c.sprite(rows, {"#": "#ff3b3b"}, x0 + 8, y0 - 1)


def fx_tear(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.eye
    u = (t * 2) % 1.0
    y = y0 + 1 + u * 9
    alpha = min(1.0, (1 - u) / 0.25)
    c.rect(x0, y, 1, 2, fade("#8fd3ff", alpha))
    c.put(x0, y - 1, fade("#d0f0ff", alpha * 0.8))


def fx_rain(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    cx, cy = a.crown[0], a.crown[1] - 5
    for k in range(3):
        u = (t * 2 + k / 3) % 1.0
        c.rect(cx - 4 + k * 4, cy + 3 + u * 7, 1, 2, fade("#6cb6ff", 1 - u * 0.6))
    c.ellipse(cx, cy, 7, 3, "#7d879c")
    c.ellipse(cx - 2, cy - 2, 4, 2.5, "#99a3b8")
    c.ellipse(cx + 3, cy - 1, 3.5, 2, "#8a94aa")


def fx_sparks(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.emitter
    for k in range(3):
        if hash01(p.beat, k, 11) < 0.35:
            continue
        ang = hash01(p.beat, k, 13) * TAU
        x, y = x0, y0
        for seg in range(3):
            bend = 0.9 if seg % 2 else -0.9
            nx = x + math.cos(ang + bend) * 2.5
            ny = y + math.sin(ang + bend) * 2.5
            c.line(x, y, nx, ny, SPARK_ARM)
            x, y = nx, ny
        c.put(x, y, SPARK_CORE)
    c.put(x0, y0, SPARK_CORE)


def fx_bang(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    if p.beat % 6 >= 4:
        return
    x0, y0 = a.top
    glyph(c, "bang", x0 + 9, y0 - 8, "#ff4d5e")


def fx_check(c: Canvas, t: float, p: Pose, a: Anchors) -> None:
    x0, y0 = a.top
    glyph(c, "check", x0 + 6, y0 - 6 - round(t * 3), "#51e08a")


PARTICLES: dict[str, Callable[[Canvas, float, Pose, Anchors], None]] = {
    "zzz": fx_zzz,
    "hearts": fx_hearts,
    "sparkle": fx_sparkle,
    "burst": fx_burst,
    "confetti": fx_confetti,
    "notes": fx_notes,
    "dots": fx_dots,
    "gear": fx_gear,
    "steam": fx_steam,
    "vein": fx_vein,
    "tear": fx_tear,
    "rain": fx_rain,
    "sparks": fx_sparks,
    "bang": fx_bang,
    "check": fx_check,
}


# ---------------------------------------------------------------------------
# Expression glyphs: `#` main color, `+` highlight, `-` dark fill
# ---------------------------------------------------------------------------

EYES = {
    "open": (".###.", "#+###", "#####", "#####", ".###."),
    "blink": (".....", ".....", "#####", ".....", "....."),
    "half": (".....", ".....", "#####", "#+###", ".###."),
    "closed": (".....", ".....", "#...#", ".###.", "....."),
    "happy": (".....", ".###.", "##.##", "#...#", "....."),
    "wide": (".###.", "#...#", "#.+.#", "#...#", ".###."),
    "focus": (".....", "#####", "#+###", ".###.", "....."),
    "up": (".###.", "#+###", "#####", ".###.", "....."),
    "sad": (".....", "...##", ".#+##", "#####", ".###."),
    "angry": ("##...", "###..", "#+###", "#####", ".###."),
    "x": ("#...#", ".#.#.", "..#..", ".#.#.", "#...#"),
    "spiral": (".###.", "#...#", "#.#.#", "#..##", ".##.."),
    "star": ("..#..", ".###.", "#####", ".###.", ".#.#."),
    "heart": (".#.#.", "#####", "#####", ".###.", "..#.."),
    "none": (),
}

EYES_SMALL = {
    "open": ("+#", "##"),
    "blink": ("...", "###"),
    "half": ("...", "###", "+##"),
    "closed": ("...", "#.#", ".#."),
    "happy": (".#.", "#.#"),
    "wide": ("###", "#+#", "###"),
    "focus": ("###", "+##"),
    "up": ("+#", "##"),
    "sad": ("..#", "+#.", "##."),
    "angry": ("#..", ".##", ".+#"),
    "x": ("#.#", ".#.", "#.#"),
    "spiral": ("##.", "#.#", ".##"),
    "star": (".#.", "###", ".#."),
    "heart": ("#.#", "###", ".#."),
    "none": (),
}

MOUTHS = {
    "smile": ("#...#", ".###."),
    "grin": ("#####", "#---#", ".###."),
    "open": (".###.", "#---#", "#---#", ".###."),
    "o": (".#.", "#-#", ".#."),
    "sleep": (".##.",),
    "flat": ("####",),
    "hmm": ("...#", "###."),
    "frown": (".###.", "#...#"),
    "wobble": (".#.#.", "#.#.#"),
    "grit": ("#######", "#+#+#+#", "#######"),
    "yawn": (".###.", "#---#", "#---#", "#---#", ".###."),
    "cat": ("#.#.#", ".#.#."),
    "none": (),
}


def eye_rows(kind: str, right: bool, table: dict | None = None) -> tuple[str, ...]:
    """Returns an eye glyph, mirrored for the right eye so slanted lids point inward."""
    table = EYES if table is None else table
    rows = table.get(kind, table["open"])
    return tuple(row[::-1] for row in rows) if right else rows


def draw_rows(c: Canvas, rows: Sequence[str], x: float, y: float, main, hi, dark) -> None:
    """Draws an expression glyph with its three tones."""
    c.sprite(rows, {"#": main, "+": hi, "-": dark}, x, y)


# ---------------------------------------------------------------------------
# Rendering
# ---------------------------------------------------------------------------


def glitched(c: Canvas, strength: float, seed: int) -> Canvas:
    """Displaces a few horizontal bands and tints them like a broken signal."""
    if strength <= 0:
        return c
    out = c.copy()
    bands = 1 + int(strength * 3)
    for b in range(bands):
        y0 = int(hash01(seed, b, 1) * 56) + 4
        height = 1 + int(hash01(seed, b, 2) * (2 + strength * 3))
        dx = (1 + int(hash01(seed, b, 3) * (1 + strength * 2.5))) * (1 if hash01(seed, b, 4) > 0.5 else -1)
        tint = "#ff3df2" if b % 2 else "#3dfcff"
        for y in range(y0, min(c.h, y0 + height)):
            for x in range(c.w):
                src = c.get(x - dx, y)
                out.set(x, y, mix(src, tint, 0.35) if src[3] else src)
    return out


def render(
    draw: Callable[[Canvas, Pose], None],
    anchors: Callable[[Pose], Anchors],
    glows: Callable[[Pose], Sequence[tuple[str, int]]],
    p: Pose,
) -> Canvas:
    """Draws the body, outlines and lights it, applies glitch and shake, then adds particles."""
    body = Canvas()
    draw(body, p)
    body.outline(OUTLINE)
    for color, alpha in glows(p):
        body.glow(color, alpha)
    body = glitched(body, p.glitch, p.beat * 31 + len(p.clip))
    if p.shake:
        body = body.shifted(p.shake, 0)
    layer = Canvas()
    draw_fx(layer, p, anchors(p))
    layer.outline(OUTLINE, cutoff=200)
    body.blit(layer)
    return body


def build_clips(
    poses: dict[str, list[Pose]],
    looping: dict[str, bool],
    draw: Callable[[Canvas, Pose], None],
    anchors: Callable[[Pose], Anchors],
    glows: Callable[[Pose], Sequence[tuple[str, int]]],
) -> list[Clip]:
    """Renders every clip in insertion order."""
    return [
        Clip(name, [render(draw, anchors, glows, p) for p in frames], looping[name])
        for name, frames in poses.items()
    ]


def flagship_poses(quirk: list[Pose]) -> dict[str, list[Pose]]:
    """Returns the standard poses of a flagship pack, with the character's own quirk."""
    return {
        "idle": idle(),
        "sleep": sleep(),
        "working": working(),
        "thinking": thinking(),
        "happy": happy(),
        "celebrate": celebrate(),
        "sad": sad(),
        "angry": angry(),
        "error": error(),
        "quirk": quirk,
        "petted": petted(),
        "wake_up": wake_up(),
        "fall_asleep": fall_asleep(),
        "into_happy": into_happy(),
        "into_error": into_error(),
        "recover_error": recover_error(),
    }


def flagship_looping() -> dict[str, bool]:
    """Tells which flagship clips loop: the nine moods do, quirk, petted, and bridges do not."""
    flags = {name: True for name in FLAGSHIP_LOOPS}
    flags.update({name: False for name in ("quirk", "petted", *FLAGSHIP_BRIDGES)})
    return flags


def lightweight_poses() -> dict[str, list[Pose]]:
    """Returns the standard poses of a lightweight pack."""
    return {
        "idle": idle(),
        "sleep": sleep(),
        "working": working(),
        "happy": happy(),
        "error": error(),
        "petted": petted(),
    }


def lightweight_looping() -> dict[str, bool]:
    """Tells which lightweight clips loop: all five moods do, petted does not."""
    flags = {name: True for name in LIGHTWEIGHT_LOOPS}
    flags["petted"] = False
    return flags


def retag(poses: list[Pose], **changes) -> list[Pose]:
    """Returns copies of `poses` with the given fields replaced."""
    return [replace(p, **changes) for p in poses]

"""Checks that the glow pass lights a halo outside the outline.

Run with `python3 -m unittest discover -s tools/packs`.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import axo_lab  # noqa: E402
import cathode  # noqa: E402
import kitsune_9  # noqa: E402
from motion import OUTLINE, idle, render  # noqa: E402
from pixel_kit import Canvas, rgba  # noqa: E402

FLAGSHIPS = {"cathode": cathode, "axo-lab": axo_lab, "kitsune-9": kitsune_9}


class GlowTest(unittest.TestCase):
    def assert_halo(self, before: list, after: list, color: tuple[int, int, int] | None = None) -> None:
        """Asserts some pixels changed, each from transparent to a semi-transparent halo."""
        changed = [(a, b) for a, b in zip(before, after) if a != b]
        self.assertTrue(changed, "glow lit no pixels")
        for old, new in changed:
            self.assertEqual(old[3], 0, "glow painted over a visible pixel")
            self.assertTrue(0 < new[3] < 255, f"halo pixel {new} is not semi-transparent")
            if color is not None:
                self.assertEqual(new[:3], color)

    def test_glow_lights_a_halo_past_the_outline(self) -> None:
        c = Canvas()
        c.disc(32, 32, 4, "#4dd4ff")
        c.outline(OUTLINE)
        before = c.pixels[:]
        c.glow("#4dd4ff", 70)
        self.assert_halo(before, c.pixels, rgba("#4dd4ff")[:3])

    def test_flagship_idle_frames_glow(self) -> None:
        for pack_id, module in FLAGSHIPS.items():
            for p in idle():
                with self.subTest(pack=pack_id, beat=p.beat):
                    dark = render(module.draw, module.anchors, lambda _p: [], p)
                    lit = render(module.draw, module.anchors, module.glows, p)
                    self.assert_halo(dark.pixels, lit.pixels)


if __name__ == "__main__":
    unittest.main()

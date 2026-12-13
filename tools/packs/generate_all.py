"""Regenerates every starter pack into `crates/puckkit/assets/packs/<id>/{atlas.png,pack.json}`.

Run from anywhere with `python3 tools/packs/generate_all.py`; the output is byte-for-byte reproducible.
"""

from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import axo_lab  # noqa: E402
import cathode  # noqa: E402
import kitsune_9  # noqa: E402
import lightweights  # noqa: E402
from pixel_kit import write_pack  # noqa: E402

OUT_DIR = HERE.parents[1] / "crates" / "puckkit" / "assets" / "packs"

BUILDERS = [
    cathode.build,
    axo_lab.build,
    kitsune_9.build,
    *lightweights.PACKS.values(),
]


def main() -> None:
    for build in BUILDERS:
        meta, clips = build()
        target = OUT_DIR / meta["id"]
        manifest = write_pack(target, meta, clips)
        frames = sum(len(clip.frames) for clip in clips)
        size = (target / "atlas.png").stat().st_size
        print(
            f"{meta['id']:<10} {len(clips):>2} clips {frames:>3} frames "
            f"{manifest['cols'] * 64}x{manifest['rows'] * 64} atlas {size / 1024:.1f} KiB"
        )


if __name__ == "__main__":
    main()

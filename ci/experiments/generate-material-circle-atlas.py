#!/usr/bin/env python3
"""Regenerate compact circular previews from the checked-in native screenshot strips."""
from pathlib import Path
import math

src_dir = Path(__file__).resolve().parents[2] / "native/rust-prototype/src"
source = bytes.fromhex((src_dir / "material_preview.rgb.hex").read_text())
assert len(source) == 288 * 168 * 3
size = 28
electric = bytes.fromhex((src_dir / "electric-preview.rgb.hex").read_text())
assert len(electric) == size * size * 3
width, height = size * 3, size * 7
pixels = bytearray(width * height * 4)
for index in range(20):
    if index == 18:  # Retired Electric Fork; leave the stable atlas slot transparent.
        continue
    column, row = index % 3, index // 3
    for y in range(size):
        for x in range(size):
            if index < 18:
                start = x * 96 // size
                end = (x + 1) * 96 // size
                rgb = [
                    round(sum(source[((row * size + y) * 288 + column * 96 + sx) * 3 + c]
                              for sx in range(start, end)) / (end - start))
                    for c in range(3)
                ]
            else:
                start = (y * size + x) * 3
                rgb = electric[start:start + 3]
            distance = math.hypot(x + 0.5 - size / 2, y + 0.5 - size / 2)
            alpha = round(255 * min(1.0, max(0.0, size / 2 - distance)))
            target = ((row * size + y) * width + column * size + x) * 4
            pixels[target:target + 4] = bytes([*rgb, alpha])
(src_dir / "material_preview.rgba.hex").write_text(pixels.hex() + "\n")

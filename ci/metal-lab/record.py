# Lossless record of the uncompressed frames: the original, and the specialized one as XOR.
# File: per frame two little-endian u32 lengths, then both zlib blocks of 1280x720 RGB.
import pathlib, struct, sys, zlib
import numpy as np
name, src, out = sys.argv[1], pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
W, H = 1280, 720
a, b = (np.memmap(src / f"{s}.raw", np.uint8, "r").reshape(-1, H, W, 4) for s in ("original", "special"))
assert len(a) == len(b)
alpha = (int(a[..., 3].min()), int(b[..., 3].min()))
seen, changed, lit, top = [], [], [], 0
with open(out / f"{name}.bin", "wb") as f:
    for x, y in zip(a, b):
        x, y = x[..., 2::-1], y[..., 2::-1]
        e = np.abs(x.astype(np.int16) - y).max(2); top = max(top, int(e.max()))
        seen.append(int((e > 8).sum())); changed.append(int((e > 0).sum())); lit.append(int((x.max(2) > 0).sum()))
        p, q = zlib.compress(x.tobytes(), 1), zlib.compress((x ^ y).tobytes(), 1)
        f.write(struct.pack("<II", len(p), len(q)) + p + q)
print(f"LAB {name}: frames {len(a)}, lit {np.mean(lit):.0f}, changed mean {np.mean(changed):.0f}, over 8: mean {np.mean(seen):.1f} max {max(seen)}, frames with any {sum(v > 0 for v in seen)}, largest {top}, smallest alpha {alpha}, bytes {(out / f'{name}.bin').stat().st_size}")

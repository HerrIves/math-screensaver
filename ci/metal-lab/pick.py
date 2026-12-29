# Keeps the pair with the most changed values for each look, as PNG.
import pathlib, re, struct, sys, zlib
src, out = map(pathlib.Path, sys.argv[1:]); out.mkdir(parents=True, exist_ok=True)
W, H = 1280, 720
def png(path, bgra):
    rgb = bytearray(W * H * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = bgra[2::4], bgra[1::4], bgra[0::4]
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    rows = b"".join(b"\0" + bytes(rgb[y * W * 3:(y + 1) * W * 3]) for y in range(H))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b""))
best = {}
for a in src.glob("*.original"):
    x, y = a.read_bytes(), a.with_suffix(".special").read_bytes()
    big = sum(1 for p, q in zip(x, y) if p != q and abs(p - q) > 8); n = sum(1 for p, q in zip(x, y) if p != q)
    look = re.search(r"(FireMolten|FireEmber|WindZephyr|WindSirocco|ElectricLightning)_(Orbit|Center|Chase)", a.stem).group(0)
    print(f"LAB {a.stem}: changed {n}, by more than 8: {big}")
    if (big, n) > best.get(look, ((-1, -1), None))[0]: best[look] = ((big, n), a)
for look, (_, a) in best.items():
    png(out / f"{a.stem}.original.png", a.read_bytes()); png(out / f"{a.stem}.special.png", a.with_suffix(".special").read_bytes())

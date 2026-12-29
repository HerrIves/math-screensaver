import pathlib, struct, sys, zlib
import numpy as np
src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
data = src.read_bytes(); at = 0
with open(out / "original.raw", "wb") as f, open(out / "special.raw", "wb") as g:
    while at < len(data):
        n, m = struct.unpack_from("<II", data, at); at += 8
        a = np.frombuffer(zlib.decompress(data[at:at + n]), np.uint8); b = a ^ np.frombuffer(zlib.decompress(data[at + n:at + n + m]), np.uint8); at += n + m
        for h, v in ((f, a), (g, b)):
            q = np.full((1280 * 720, 4), 255, np.uint8); q[:, 2::-1] = v.reshape(-1, 3); h.write(q.tobytes())

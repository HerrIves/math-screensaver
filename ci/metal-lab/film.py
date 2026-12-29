# Two programs side by side, the spot with the most visible differences enlarged below.
import pathlib, subprocess, sys
import imageio_ffmpeg, numpy as np
from PIL import Image, ImageDraw, ImageFont
clip, src, out = sys.argv[1], pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
W, H, CW, CH, K = 1280, 720, 160, 80, 6
name, title = {
    "1": ("1-fire-molten-center-x32", "Fire Molten, Center ×32"),
    "2": ("2-fire-molten-chase-x64", "Fire Molten, Chase ×64"),
    "3": ("3-fire-molten-orbit-x1", "Fire Molten, Orbit ×1"),
    "4": ("4-electric-lightning-center-x6", "Electric Lightning, Center ×6"),
}[clip]
a, b = (np.memmap(src / f"{s}.raw", np.uint8, "r").reshape(-1, H, W, 4)[..., 2::-1] for s in ("original", "special"))
heat = np.zeros((H, W)); seen = []; top = 0; lit = []; small = []
jump = [0, 0]; pa = pb = None
for x, y in zip(a, b):
    x, y = x.astype(np.int16), y.astype(np.int16)
    e = np.abs(x - y).max(2); top = max(top, int(e.max())); seen.append(int((e > 8).sum())); small.append(int((e > 0).sum()))
    lit.append(int((x.max(2) > 0).sum())); heat += np.where(e > 8, 1000.0, e)
    if pa is not None:
        jump[0] += int((np.abs(x - pa).max(2) > 32).sum()); jump[1] += int((np.abs(y - pb).max(2) > 32).sum())
    pa, pb = x, y
n = len(seen)
s = np.pad(heat, ((1, 0), (1, 0))).cumsum(0).cumsum(1)
box = s[CH:, CW:] - s[:-CH, CW:] - s[CH:, :-CW] + s[:-CH, :-CW]
y0, x0 = map(int, np.unravel_index(box.argmax(), box.shape))
print(f"LAB {title}: frames {n}, lit {np.mean(lit):.0f}, changed mean {np.mean(small):.0f}, over 8: mean {np.mean(seen):.1f} max {max(seen)}, frames with any {sum(v > 0 for v in seen)}, largest {top}, spot {x0},{y0}")
print(f"LAB   pixels jumping by more than 32 between frames, per frame: original {jump[0] / (n - 1):.1f}, special {jump[1] / (n - 1):.1f}")
font = ImageFont.truetype("/System/Library/Fonts/Supplemental/Arial.ttf", 20)
ff = subprocess.Popen([imageio_ffmpeg.get_ffmpeg_exe(), "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "1920x1080", "-r", "60", "-i", "-",
    "-c:v", "libx264", "-crf", "15", "-preset", "medium", "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(out / f"{name}.mp4")], stdin=subprocess.PIPE)
for i, pair in enumerate(zip(a, b)):
    page = Image.new("RGB", (1920, 1080), (21, 24, 28)); d = ImageDraw.Draw(page)
    for side, (x, label) in enumerate(zip(pair, ("Исходный шейдер", "Ускоренный шейдер"))):
        left = side * 962; picture = Image.fromarray(np.ascontiguousarray(x))
        page.paste(picture.resize((958, 539), Image.BOX), (left, 30))
        page.paste(picture.crop((x0, y0, x0 + CW, y0 + CH)).resize((958, 479), Image.NEAREST), (left, 601))
        d.rectangle([left + x0 * 958 / W - 1, 30 + y0 * 539 / H - 1, left + (x0 + CW) * 958 / W, 30 + (y0 + CH) * 539 / H], outline=(255, 255, 255))
        d.text((left + 8, 3), f"{label}   {title}", font=font, fill=(235, 235, 235))
        d.text((left + 8, 573), f"Рамка, увеличено ×6{'   заметно отличается точек в кадре: ' + str(seen[i]) if side else ''}", font=font, fill=(170, 170, 170))
    if i == int(np.argmax(seen)): page.save(out / f"{name}.png")
    ff.stdin.write(page.tobytes())
ff.stdin.close(); assert ff.wait() == 0

# R128 C — Changing Attractor (test prototype)

Owner-approved design: the changing simultaneous Sin-Cos recurrence shown in
the C concept, with real delay-coordinate depth. No mesh, image, artificial
chord, interpolated curve or guarantee of infinite/fractal-dimension geometry.
Source inspiration: [Simone Conradi's demonstrated map](https://www.instagram.com/reel/DY2t7WUBOE6/)
and [second reference](https://www.instagram.com/prof_conradi/reel/DZAPh3mBrqq/);
the parameter loop and 3D delay-coordinate presentation are our design.

- (x_{n+1}=\sin(x_n^2-y_n^2+a)), (y_{n+1}=\cos(2x_ny_n+b)), both from
  the same old pair; (z_n=x_{n-1}).
- (a=5.86+0.028\cos(t)), (b=3.83+0.03\sin(t)). At 0.6×, 36,000 real
  iterates per second; one parameter cycle is eight seconds. Initial state
  (0.127, 0.218), 1,200 discarded warmup iterates at (5.888, 3.83), 48,000
  sample history. Rolling history continues across parameter loop seams.
  Finite bounded history; a discrete marker can jump mathematically.
- A one-point-per-sample additive draw uses the existing world storage; no
  additional pass or full-screen glow. The 48,009 vertices include nine
  marker coverage pixels. Initial upload 768 KB; at default 30 FPS roughly
  1,200 new vertices / 19.2 KB per frame, at 60 FPS roughly 600 / 9.6 KB;
  camera update and palette/viewport invariant folding happen once per frame.
  No new shader path is compiled when another figure is selected.
- Center/Chase track the smooth local distribution, not discontinuous sample
  jumps. Rotation, position and log-zoom ease directly. Pause freezes the
  current history and pose; manual paused zoom/projection remains usable.
  Point effects that imply a continuous trail are deliberately replaced only
  here by a real discrete marker. Palette tints the depth gradient.
- The canonical preset uses the existing Sin-Cos Map JSON schema. The old
  profile projects selected Changing Attractor to the existing Sin-Cos Map,
  with the exact canonical definition retained in the extension and restored
  after older edits. A renamed or edited formula remains a plain frozen map.
- Discarded four-pixel analytic coverage: same exact 48,000 samples but
  192,009 raster vertices; one direct paired software Vulkan smoke at FHD
  Orbit 9.933→35.197 ms, Center 10.760→41.010 ms, 3440×1440 Chase
  9.187→36.101 ms GPU p50. Process CPU 2.893→8.178 s (+182.7%), RSS
  177,848→220,868 KiB. This is diagnostic, not a physical watt measurement
  or a calibrated statistical result. Do not merge this discarded variant.
  Reproduce in a disposable copy using ci/experiments/r128-attractor-harness.py
  and r128-attractor-paired.py; choose candidate-mode bilinear for the discarded
  variant, final for the optimized brighter single-pixel renderer.

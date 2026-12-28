# Reduced precision: depth, particles, half-precision colour

Three separate candidates on the exact base `e9e7aa2a6dd2b52e2a0400e9f177862e37166455` (#61). Nothing here is for merging by itself.

| Candidate | Head | Verdict |
|---|---|---|
| 16-bit scene depth | #89 `ff80dd0adbfd79120e9fa430e8661c3301072186` | Keep as a candidate. Frames are identical and less memory is used per scene. The required gate is red (unreliable, no confirmed growth). |
| 16-bit particle light and age | #90 `6ee437177b42c69fb3a6738a3d91ac1f7ca449a6` | Refused. No measurable gain, and a few pixels change. |
| Half-precision (f16) colour and glow | `fp16/` in this folder | Refused for the current program. It needs a new wgpu, egui and winit, and no hosted adapter became faster. |

All adapters are hosted ones: Mesa llvmpipe (Vulkan), Microsoft Basic Render Driver (DX12) and "Apple Paravirtual device" (Metal). The first two run on the processor. None of this shows energy use or the speed of a physical card.

## How it was measured

`lab.py` builds both exact commits and captures the real program: 12 still scenes and 3 motions of 24 frames, up to 3840×2160 and 64×. The base is captured twice; it repeated itself exactly in every still scene. The timing part runs 3 A/A blocks and then 5 A/B blocks at 3840×2160. Calibration, order and verdict rules are imported unchanged from `ci/perf_gate.py` of the base. The hosted Mac has no GPU timestamps, so its "gpu" values are whole-frame times.

Runs: [52313699551](https://github.com/HerrIves/math-screensaver/actions/runs/52313699551), [52314859686](https://github.com/HerrIves/math-screensaver/actions/runs/52314859686), [52320146443](https://github.com/HerrIves/math-screensaver/actions/runs/52320146443), [52323682939](https://github.com/HerrIves/math-screensaver/actions/runs/52323682939). Several Mac jobs were cancelled by GitHub because no machine was free. They never started, so asking again was not a repeat of a measurement.

Raw numbers are in `results/data`, checksums in `results/SHA256SUMS`. Motion files show base, candidate and the difference ×64 side by side (centre crop).

## 1. Scene depth, 32 → 16 bits

Both scene pipelines compare with `Always` and never write depth. No strand is hidden or shown by depth, so there are no intersection decisions that lower precision could change.

| Adapter | Still scenes identical | Motion frames identical |
|---|---:|---:|
| Linux, Vulkan | 12 of 12 | 72 of 72 |
| Windows, DX12 | 12 of 12 | 72 of 72 |
| Mac, Metal | 12 of 12 | 72 of 72 |

Peak memory at 3840×2160, median of 5 A/B blocks:

| Measurement | Linux | Windows | Mac |
|---|---:|---:|---:|
| First image, Center 64× | 236.6 → 220.8 MiB (−6.7 %) | 186.6 → 170.6 MiB (−8.6 %) | 79.5 → 79.2 MiB (inside noise) |
| Three scenes in one process | 261.7 → 243.9 MiB (−6.8 %, A/A noise ±7.9 %) | 213.5 → 181.8 MiB (−14.8 %) | 28.2 → 27.8 MiB (unreliable) |

On the Mac the process size does not visibly include graphics memory, so the saving cannot be seen there. The attachment itself shrinks from 33.2 MB to 16.6 MB. Frame times did not grow in any 4K scene. On Linux most differences are inside the noise. On Windows Chase 64× was 9.8 % shorter with ±8.7 % noise, which is not a dependable gain. On the Mac almost all timings were unreliable; the start of the first Chase 64× image was 18 % slower with ±13 % noise and only 3 of 5 blocks up, so neither a gain nor a loss is shown.

**The required gate is red.** [Run 52313767396](https://github.com/HerrIves/math-screensaver/actions/runs/52313767396) confirmed no growth, but ten measurements were unreliable. One of them is a real effect: peak memory of the gate's mixed scene list is higher.

| Linux, median of repeated runs | Base | 16-bit depth |
|---|---:|---:|
| Gate's ten scenes in one process | 227.6 MiB | 246.6 MiB |
| The same, fixed `malloc` threshold | 225.3 MiB | 244.3 MiB |
| Only 1920×1080 | 129.1 MiB | 128.6 MiB |
| Only 3440×1440 | 152.1 MiB | 142.6 MiB |

- The increase of 19 MiB repeats in 19 of 20 run pairs (once the base itself peaked at 281 MiB). It did not appear when a process kept one size.
- glibc is not the reason: a fixed threshold changes nothing.
- 18.9 MiB is exactly one 3440×1440 colour buffer. wgpu-hal 0.19 on Vulkan takes images below 32 MiB from shared chunks (`gpu-alloc`), so smaller depth images can be packed differently and keep one more chunk alive. This explanation fits but is not proven.
- The program allocates this texture again when its window size changes, so the effect is not limited to the gate in principle.

Images: [Trefoil 4K before](results/depth16/trefoil-orbit-4k-base.png) · [after](results/depth16/trefoil-orbit-4k-candidate.png) · [Chase 64× 4K before](results/depth16/tree-chase64-4k-base.png) · [after](results/depth16/tree-chase64-4k-candidate.png) · [motion, Trefoil 4K](results/depth16/motion-trefoil-orbit-4k.webp) · [motion, Chase 64× 4K](results/depth16/motion-tree-chase64-4k.webp)

## 2. Particle light and age, 32 → 16 bits

Particles are not in a vertex buffer. They are part of one uniform block that is uploaded once per frame. It shrinks from 3504 to 2944 bytes, about 34 KB/s less at 60 frames per second. Positions, directions, screen anchors and phase keep 32 bits.

The first head `9b1c8a9f` had a real defect: the light of a newborn dust puff was rounded to zero, and the shader then treated it as absent. Two of 24 frames in Chase 64× differed by up to 16 of 255 ([motion](results/particles/motion-tree-chase64-4k-first-head-9b1c8a9f.webp)). Head `6ee43717` fixes this.

| `6ee43717` | Linux | Windows | Mac |
|---|---:|---:|---:|
| Most changed pixels in a frame | 186 | 197 | 204 |
| Largest difference, of 255 | 7 | 7 | 7 |
| Pixels in one frame that differ by more than 4 | 2 | 2 | 1 |
| Whole scene process, processor time | +0.2 % (±6.7 %) | +1.9 % (±2.0 %) | −8.4 % (±23.9 %) |

No measurement shows a dependable gain in frame time. On Windows the first 4K Orbit image needed 5.1 % more processor time (confirmed, 5 of 5 blocks). The gate on #90 is red without confirmed growth ([run 52314860526](https://github.com/HerrIves/math-screensaver/actions/runs/52314860526)). The extra code and the small pixel changes buy nothing measurable.

Images: [Center 64× 4K before](results/particles/mercury-center64-4k-base.png) · [after](results/particles/mercury-center64-4k-candidate.png) · [difference ×64](results/particles/mercury-center64-4k-difference-x64.png) · [motion, Chase 64× 4K](results/particles/motion-tree-chase64-4k.webp)

## 3. Real half-precision arithmetic

**The current versions cannot do it safely.** Naga 0.19.2 rejects the shader in its parser (`enable f16`). wgpu 0.19 can reach f16 only by passing SPIR-V through without validation, and only on Vulkan. That was not used.

**Smallest safe path.** wgpu 25 added f16 to WGSL. The isolated program in `fp16/` uses wgpu 27.0.1 and is not linked to the product. Its shader passes the normal validation and really contains 16-bit types: about 200 uses each in the generated Metal and HLSL text, none in the 32-bit versions. Colour and glow of the fragment stage use f16. Positions, phase, age and derivatives stay f32. For the product this would mean replacing wgpu, egui, egui-winit and winit together, and shipping `dxcompiler.dll` on Windows.

The timing compares the same shader text with f32 (A) and f16 (B):

| 3840×2160 unless noted, median frame | Linux | Windows | Mac |
|---|---:|---:|---:|
| Trefoil Orbit | +82 % | +238 % | −5 % (±8 %) |
| Center 64× | +100 % (±12 %) | +173 % | +16 % (±19 %) |
| Chase 64× | +65 % | +150 % | +3 % (±46 %) |
| Mercury Center 16×, 1920×1080 | +88 % | +310 % | +17 % (±11 %) |

- The two software adapters emulate f16, so their slowdown says nothing about a physical card. It does show what users without a graphics driver would get.
- The Mac adapter is a virtual device and very noisy. It shows no gain.
- Frames differ by at most 4 of 255; up to 27 424 pixels of a 1920×1080 frame change (Neon Arc).
- Physical Intel, AMD, NVIDIA and Apple cards were not measured. f16 may help there. That would need a test on real hardware before any dependency change.

Images, Metal: [Neon Arc f32](results/fp16/metal-arc-orbit-fhd-f32.png) · [f16](results/fp16/metal-arc-orbit-fhd-f16.png) · [difference ×64](results/fp16/metal-arc-orbit-fhd-difference-x64.png) · [motion, Chase 64× 4K](results/fp16/metal-motion-tree-chase64-4k.webp)

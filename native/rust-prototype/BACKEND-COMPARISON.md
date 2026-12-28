# Backend comparison — experimental, not a graphics setting

Base: exact #93 `0c9b293c474611d0c93606775efe5d491bcaeb92`. No CUDA
migration, no shader or renderer quality changes, no FPS policy changes. Auto
remains the original wgpu instance and adapter selection. An explicit backend
uses only DX12 or Vulkan; unsupported API/device or CPU/virtual/unknown adapter
is an error rather than an automatic fallback. DX12 requires Windows; Vulkan
comparison is available on Windows/Linux. An adapter name and backend are shown
in the existing diagnostics panel when enabled. The explicit diagnostic label
puts the backend first to make it visible even with long adapter names.

## Real RTX 3060 A/B

Use the **same exact Windows executable** with different launch arguments.
Do not install or replace the system screensaver for this test. Make two
fresh separate test directories; copy the same verified test profile
`curves.json` into each before every run. Do not copy or overwrite a live
profile. Verify the same scene, palette, speed, point effect, follow mode,
zoom, resolution, refresh rate, monitor and diagnostic visibility in each.
Choose the same physical RTX 3060 device via the existing Windows GPU preference
if already configured; this experiment makes no OS/driver setting changes.
Use `--adapter-vendor nvidia`: this enumerates only the selected backend, accepts exactly one compatible physical NVIDIA device (PCI vendor 10DE), and fails on zero/multiple candidates. Compare the actual vendor/device ID and adapter name in diagnostics; if they differ, the pair is invalid. PCI vendor/device IDs identify the model, not an individual board, so selection refuses multiple NVIDIA candidates.

PowerShell example (separate terminals with these paths already prepared):

```powershell
.\MathSaver.exe --window --backend dx12 --adapter-vendor nvidia --seconds 180 --profile "$PWD\dx12-test"
.\MathSaver.exe --window --backend vulkan --adapter-vendor nvidia --seconds 180 --profile "$PWD\vulkan-test"
```

The launchers also include `Compare-Backend.cmd dx12 <test-profile-directory>` and `Compare-Backend.cmd vulkan <test-profile-directory>`. For double-click launch, use `Run-DX12-Comparison.cmd` and `Run-Vulkan-Comparison.cmd` after creating sibling directories `dx12-test` and `vulkan-test` with identical copied `curves.json` files. The wrapper requires a prepared `curves.json` and refuses unsupported backend names; it does not copy or modify a profile itself.

Run sequentially, not together. For a strict 30 FPS comparison on #93, start
with ordinary Orbit, zoom below 1.5×: that is the existing 30 FPS path.
For tracking or high zoom, use the separate 30 FPS experiment once integrated
with this selector; #93 by itself runs those modes at display refresh. Do not
compare a 30 FPS case against a refresh-rate case. Confirm actual FPS in each
run, not just the intended target. Compare the same physical work area and
window size or the same fullscreen monitor. Stop on any unsupported-backend
error, and record it instead of switching automatically. Use the same
deterministic profile and warm-up. Measure the RTX board power in watts,
GPU engine activity, process CPU, RAM and frame time using the same sampler
and intervals for both backends. Board watts are system/device measurements
rather than process-only energy; avoid concurrent workloads.

Use at least three A/A matched pairs to characterize noise and five alternating
A/B and B/A matched pairs. Keep all raw measurements; compare total energy
over equal-duration steady windows plus visual screenshots. Whichever backend
uses less energy at equal quality/FPS may be an option for that device; this
does not establish a universal winner. Keep Auto for ordinary launches until
hardware evidence and review support a decision.

Integrated R83–R86 test bundle: the double-click comparison wrappers select a 30 FPS session-only cap on both backends. Leave Max FPS unchecked for the paired comparison; it changes the experiment and overrides the cap. The separate profiles never replace the live profile.

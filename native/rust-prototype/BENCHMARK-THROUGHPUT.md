# GPU throughput comparison (opt-in)

In the standalone desktop renderer, open Settings and tick **GPU throughput benchmark (20 s)**. It is off every launch and never saved. The benchmark freezes the current figure, palette, effect, camera, zoom, phase, and scene time; the settings overlay remains visible and the diagnostics graph is not updated during the sample. This is a fixed-scene throughput comparison, not a moving-scene battery measurement.

- Normal: 5 seconds with the ordinary FIFO presentation and ordinary software pacing (30 FPS for Orbit below 1.5×; display-paced in closer/tracking views).
- Capacity attempt: up to 15 seconds, Immediate if supported, otherwise Mailbox, without the software 30 FPS cap. The first second of each stage is warmup. If no non-FIFO presentation mode is supported, it ends after the normal stage as capped/inconclusive.
- The result shows successful frame submissions per elapsed interval (FPS and mean frame interval), sparse asynchronous GPU **scene pass** timestamp samples when supported, and measured throughput ratio. The ratio is not GPU utilization, universal GPU capacity, or energy consumption. CPU, compositor, driver, queue and display constraints may still limit achieved throughput. With no comparable samples or no meaningful increase, capacity is inconclusive.
- Uncheck to stop; Esc during the benchmark also stops it rather than exiting. Focus loss, occlusion, resize, changed scene/interface, surface failure, or the timeout ends it and restores normal FIFO and pacing. The ordinary screensaver shutdown behavior remains otherwise unchanged. A whole OS/driver hang cannot be timed out by application code.
- Unsupported OS preview or embedded native macOS host shows a disabled checkbox. No overclock, thermal/power/clock/fan controls, resolution or fidelity changes, or extra geometry.

The benchmark's sparse scene timestamps exclude UI, presentation, CPU preparation and queue waiting. They are collected only while the user-requested comparison is active; unsupported hardware reports N/A. No physical Windows/Apple GPU utilization or battery saving is inferred from a hosted software-Vulkan test.


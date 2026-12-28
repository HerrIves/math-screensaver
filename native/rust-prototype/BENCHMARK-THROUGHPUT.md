# Max FPS (opt-in)

In the standalone desktop renderer, open Settings and tick **Max FPS**. It is off every launch and never saved. The checkbox stays active until unchecked, or until a safety stop; no automatic countdown. Normal animation, camera motion, display resolution, selected figure/palette/effect and render quality are unchanged.

- The renderer attempts Immediate presentation when supported, otherwise Mailbox, and removes the ordinary software pacing cap. If neither presentation mode is supported, it remains in normal FIFO and shows capped/unavailable.
- Actual successful presentation calls per elapsed interval are sampled in three-second windows, reported as submitted FPS and mean interval, not actual displayed/scanout frames. Mailbox may discard queued frames; Immediate may tear or remain compositor-limited. Sparse asynchronous GPU **scene pass** timestamp samples are reported when supported; they exclude UI, CPU preparation and queue waiting.
- A preceding normal presentation sample is collected while Settings is open. If the scene/control state changed or no comparable normal sample exists, the ratio is inconclusive. The moving-scene ratio is only observed workload-specific throughput, not GPU utilization, universal GPU capacity, or energy consumption. CPU, compositor, driver, queue and display constraints may still limit achieved throughput.
- Uncheck or press Esc to stop; focus loss, occlusion, resize, or surface failure also stops and restores normal FIFO and pacing. Normal screensaver shutdown behavior remains otherwise unchanged. A whole OS/driver hang cannot be controlled by application code.
- Unsupported OS preview or embedded native macOS host shows a disabled checkbox. No overclock, thermal/power/clock/fan controls, resolution or fidelity changes, or extra geometry.

Normal pacing stays unchanged: 30 FPS for Orbit below 1.5×; display-paced in closer/tracking views. Normal animation is not frozen, hence measured scene-dependent throughput may vary. No physical Windows/Apple GPU utilization or battery saving is inferred from a hosted software-Vulkan test.

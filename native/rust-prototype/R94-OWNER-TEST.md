# R94 combined owner-test build (not a release)

This draft deliberately combines the owner-requested visual alternatives and
camera experiments for side-by-side testing. It is not a resource-gate waiver,
stable release, or operating-system acceptance. No main or frozen Legacy
changes. Use a separate copied profile.

## Exact source lineage
- Parent: #103 `1e914aafe9b1742d4a459fab4ff6b45889cbc439`.
- Fractal-only R90 camera smoothing: #102 `a15215bc7fb8b2fdf0608f29701489973d11cbdc`.
- Palette-colored distant glints / Garland fireworks: #104 `dc65743cf18b5439f3aea73cea2ab6a2972f7490`.
- Direct Auto camera R92: #105 `7b11be8f655c9fc031195eb466c8050ceadad3ca`.
- Fire IDs 10/11: #107 `026b04f42d816ed3004ed4e8f5d57e3cfb9ed0cd`.
- Water IDs 12/13: #108 `be5815c4eb4b8f2f2b99b2bd7fdf3bb6767031d4`.
- Wind IDs 14/15: #110 `7dd8531ee930c3ae36d5de7071705de7a61d5a07` (selected V3; replaces V2).
- Spark Needle (stable profile key `Star`, mode 2) and Spark Flint (mode 3):
  #109 `3d8bfc5d6c65aa50a2eeaecce7afa018c91f2a4a`.

Source-agent visual reports and exact functional tests were inspected before
integration. The optional Auto transition shader is derived from the actual
combined steady shader, including all material and Spark semantics. The
ordinary steady pipeline does not compile the transition program. R90 filtered
center/eye is used at both direct transition endpoints rather than resetting to
the global center; new Spark clipping uses the same affine denominator inside
the optional program. Stable palette IDs, Comet/Christmas Star modes, default
fresh Tree + Garland, old profiles, Advanced FPS/MaxFPS, NVML and backend scripts
are preserved.

## Known experimental limitations, test only
- Parent #103 had a red resource gate; it was not promoted to main.
- R90 source measured cold startup +4.5ms; R93 source process CPU +2.47%.
- R92 isolated lazy shader remedy removed confirmed steady-resource increases
  (old strict gate red/inconclusive, zero confirmed regressions) but its actual
  first transition draw took 502ms on software Vulkan. It is not accepted for
  smooth real-time transition. The combined build must not be called fixed
  just because deterministic offline frame sequences are visually continuous.
- Water V2 source gate confirmed first-image RSS +456/596 KiB and Chase16 first
  image wall +5.06ms, plus inconclusive signals. Corrected targeted software workload showed GPU/CPU rises (three paired samples, no A/A calibration): Caustic Orbit
  +5.69/+9.8%, Caustic Chase +3.06/+3.73%, Current Orbit +7.96/+11.77%,
  Current Chase +5.01/+7.01%; test-only.
- Wind V2 was rejected on resource cost (+34.47% Zephyr Orbit GPU p50, +18.98% process CPU). Selected V3 has exact geometry and targeted measurements vs #103: CPU −10.51%, wall −8.61%, Zephyr Orbit GPU p50 −9.68%, Sirocco Chase16 GPU p50 −10.81%, no confirmed rises in targeted test. It is visually more subdued; full release gate still required.
- Spark Needle targeted software GPU p50 +3.88%; no physical proof.
- Other source and combined resource checks remain independent acceptance
  gates; do not infer physical GPU loading, electrical power, or physical
  Windows/Apple acceptance from software Vulkan or synthetic frames.

## How to test
The Windows ZIP is unsigned. It includes the locked native x64 executable and
identical .scr; a `MathSaver.exe` alias is provided solely for the existing
backend comparison scripts. The included `profiles/` directories are synthetic
and separate from any existing profile. Example from the extracted directory:

```cmd
MathSaver.exe --window --profile "profiles\fire-ember"
MathSaver.exe --window --profile "profiles\spark-flint"
```

The dedicated DX12/Vulkan comparison scripts use separate synthetic profiles
and run only on explicit launch; they do not change clock/power settings.
Actual GPU/monitor and energy evaluation must be performed separately.

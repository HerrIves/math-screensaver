# R105–R114 combined owner test (not a release)

Base: #119 `087413883a4a3ab0f13009dd1208081a2f45606e`.

| Source | Exact revision | Scope |
|---|---|---|
| #121 R105 | `9f50f47e4939b6334f8075baea338343ce282c4f` | Tabbed Collections/Settings and lazy static previews |
| #122 R108 | `990e54e1801a634f5411ae8d55fb570b7176879f` | Background twinkle and festive glints |
| #123 R110 | `45600b2e6a53bcd1a219182b1c33b51e45fcee62` | Center diagnostic text vertically |
| #127 R113 | `95b64d0d6857a5cbbc7570e50e184b0924b45d24` | Auto interruption restores committed Orbit zoom |
| #124 R107 | `f98f2deedf83cd96987ac577cb7d4f52957d19de` | Auto 10s default, 5–60s control, Advanced order; included once via #127 |
| #120 R106 | `67b2359f788af5ff3ff65b0872a24c85f586c42d` | Space-only pause; included once via #124 |
| #125 R111 | `b467b1be721118f5846c2501219c921d84339b58` | Graphite B, restrained palette-specific accents |
| #126 R112 | `21cd89f23e2aeb828b1e43534e11709761730125` | Spark palette matching, stable emission colors |
| #129 R114 | `8799eafc64c1e6b8af4bf26dfb93786212030f84` | Old-profile projection and immutable compatibility journal |

All source PRs are independent draft candidates. Both owner-selected P2 corrections are included. Independent historical e9 reader/writer proof for R114 passed five synthetic shapes and malformed maximum generation; old binary did not know the new interval sidecar. Combined tests additionally exercise old-schema edit with interval preservation. See R114-PROFILE-COMPATIBILITY.md. Never use your real profile for this experimental bundle; preserve copies and use a separate --profile folder. This is unsigned, not a stable release, and no physical GPU/Apple/energy acceptance is claimed. Source resource gates are not waived and the exact combined gate remains mandatory. R109 additional electricity concepts are not included.

## Integration-only Windows native correction

Exact integration predecessor `1dc98f28bd4e98d2c4cde97b64cb36865680d985` passed 219 Rust tests and 39/39 old rendered pairs, but native Windows software DX12 test run 52400540007 exited 0xc00000fd. A separate exact unmodified normal Auto-adapter application run 52402783508 reproduced the main-thread stack overflow at startup on Microsoft Basic Render Driver (PE reserve 1 MiB). Explicit physical backend selection correctly rejected this CPU adapter in intermediate diagnostic run 52401983181; the guard is unchanged.

This correction replaces the large R112 fragment palette endpoint switch with the same constants in existing unused Comet uniform slots 8–13, only for enabled Needle/Flint palette matching. Slots 0–7 retain per-emission seeds, no buffer size, vertex count, pass, effect lifetime, interpolation, normal profile behavior or stack reserve is changed. Seed-dependent blend arithmetic remains in WGSL. Exact R112 source PR is unchanged. Local pinned Rust source tests pass; actual Mesa 25.0.7 software Vulkan matched debug builds: 192/192 static/motion frames across all 26 palettes, both Spark effects, material OFF and non-Spark ON; 603/603 Auto frames in three representative enabled Spark profiles, all byte-identical. Native Windows correction and release resource gate still need exact qualification. No physical watts claim.

### Cause-targeted second correction

Same-image native stage diagnosis 52404824797: exact #119 base passed default startup and actual Auto; exact #126 source and first correction `1fed9be10a4be105dc03894e0f5f6c6a996a7333` failed at steady core pipeline creation, after successful shader-module creation. Pinned wgpu-hal0.19.5 logging-only lab 52405720577 then proved Vertex vs HLSL + native FXC compiler succeeds; Fragment fs HLSL write succeeds, FXC native compiler call itself overflows main stack. No driver object creation or event loop is reached.

This second correction targets fragment compiler complexity: compute the same cool/hot colors once per active emission on the host when material/Garland matching Needle/Flint is enabled, duplicate Flint halves, store them in existing unused Comet Dust arrays and two reserved Spark pairs. Vertex passes exact slot index; fragment uses that same index and its original longitudinal heat mix and normalization. No new uniform bytes/texture/buffer/pass/geometry, no stack or backend guard change. Added focused reserved-slot test. Actual local Mesa25 software Vulkan matched debug builds: 192/192 static/motion frames plus 603/603 Auto frames byte-identical to requested predecessor visuals, including all 26 palette families, both Spark effects, material OFF and non-Spark ON. Native Windows default startup and exact resource qualification remain pending. No physical watts claim.

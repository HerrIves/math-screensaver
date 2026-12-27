# R69: Gold Satin and Gold Mirror native material experiments

Owner art direction: metallic gold thread with coherent reflections and bronze dark areas, not a new RGB preset. Two distinct selectable native variants: **Gold Satin** (soft broad warm reflection) and **Gold Mirror** (polished champagne-white highlights). Original Gold and all other original eight palettes remain unchanged. Exact branch base `5562a232a8160cc4a06b18bd6025cf508e1ab228` (PR #51 `feat/r65-native-palettes`). Experimental branch only, no Legacy or main/frozen changes.

## Material design and implementation

Primary references: [Filament's physically based materials](https://google.github.io/filament/main/materials.html) and [technical shading notes](https://google.github.io/filament/main/filament.html) describe colored reflected light for conductors, gold normal-incidence reflectance around (1, 0.85, 0.57), and broadening of specular reflection with increasing roughness. [PBRT 4e: Roughness Using Microfacet Theory](https://pbr-book.org/4ed/Reflection_Models/Roughness_Using_Microfacet_Theory) explains roughness-dependent specular reflection, including directional behavior of real surfaces. The approved art-direction board is a visual target, not a native capture or physically measured material.

Full environment maps/tube meshes/PBR lighting were considered and rejected: the existing thin optical ribbon already supplies projected normals and energy-preserving core/middle/outer Gaussian footprints. Use an inexpensive conductor-inspired virtual studio-key approximation, not a full Fresnel/microfacet BRDF or actual environment reflection. The existing camera projection drives the signed normal/key dot product; reuse spare ribbon uv.y, existing depth-dependent intensity and existing AA footprint. Strong key regions move coherently with camera rather than being attached to fixed arc indices. The sideways term is small, smoothly filtered by the existing optical footprint, and invariant when normal/side flip together. Gold Satin uses broad smooth warm reflection with bronze low-key body and subdued warm halo. Gold Mirror uses a darker bronze body and a tightly localized champagne-white reflected key smoothly blended into the core. No per-material textures or extra shader pass, buffer, vertex, geometry, draw, dependency, frame-rate or resolution change. No new per-pixel trig/exp; a uniform material branch, one conditional vertex dot and small arithmetic/smoothstep lobe in the fragment path. Potential shader branch/ALU overhead must still be measured; no resource acceptance claim.

Existing original palette enum order/labels/colors/serialization unchanged (indices 0–8). Append Gold Satin and Gold Mirror; `Params.geometry.w` material IDs 3/4; all original palette material ID0, tint.w remains solely Garland. Existing Settings swatches show selectable/persisted distinct color hints. Miniature projections remain informational UI traces colored from each palette; the main native ribbon uses the material optics. Existing Comet/Star/Christmas Star geometry and styling behavior retained, with selected palette tint as before. Existing R44 `strength*value<0.002` fragment discard kept exactly **before** material shading, preserving conservative oldest-history culling proof. This experiment's palette count is 11; integrated R72 will update common README counts for all material experiments together.

## Iteration and actual visual evidence

First iteration created directional bronze/gold contrast; actual native inspection and owner-direction feedback found it too dim and the Mirror champagne key insufficiently distinct. Refined Satin raises warm body/broad reflection and modest warm halo. Refined Mirror raises bronze body, narrows the longitudinal lobe and blends a strong pale champagne reflection rather than adding more amber. No change to stripe footprint or head width/geometry. Root accepted the refined visual direction. All iteration captures and source/binary hashes retained.

Exact native release binary SHA256: base `ae03840799ffa9b3685ed5e4acf02e44fd3152f4203137abe22d15b0b6313263`, first `fb80bf322196ce0b02943f0a8b2a0bdde63acb57c98d7cf52f80578cc6bd32b7`, final `45a1e8217ddd39e16725e70145b7d6be23a3c7f68888cf93ed0604eacad10b97`. Rust 1.101.0 locked release, Mesa llvmpipe Vulkan software adapter. Actual application capture entry, synthetic local profiles, same curve/camera/phase220/speed0.6/60Hz simulation. 1280×720 Trefoil Orbit1 (normal and focus), Center16, Chase3, Chase64, different Orbit curve Orbit1; actual Settings with each new palette, ordinary and Christmas Star and Comet. Two actual 120-frame Chase3 motion sequences for new materials at same phase/time and original Gold reference motion. Existing nine palettes at Orbit1 and Center64 (640×360).

**45 final candidate cases / 402 frames. All 144 frames across 25 shared original-palette cases pixel-identical to base, including all nine original 1×/64× fixtures and original Gold 120-frame tracking motion.** 258 new-material frames intentionally changed. Actual default, close/Chase, different curve and Settings images/motion inspected and delivered separately. Native RGB hash manifest retains original/first/final frames and measured luminance; gzip SHA256 `7bfa7188f12c4685b62b3be1dbe3daf538b857a3a54a18f0d37b689cffffeaba`.

Quantitative optical observation (actual focused 1280×720 Trefoil central scene x300–980/y90–660, head radius35 removed; Rec709 luminance; champagne region luma>75/255, B/R>0.70, G/R>0.83; visible old-support pixels luma>4 where old Gold luminance>8). These are actual image metrics, not physical colorimetry or performance measurements.

| Metric | Original Gold | First Satin | Refined Satin | First Mirror | Refined Mirror |
| --- | ---: | ---: | ---: | ---: | ---: |
| Total scene luminance relative to original | 100% | 59.2% | 74.6% | 47.6% | 53.0% |
| Visible old-support pixels | 100% | 79.4% | 90.0% | 64.7% | 74.0% |
| Champagne-white pixels outside head | 1 | 1 | 14 | 65 | 2,739 |
| Median relative luma on old support | 1.00 | 0.40 | 0.57 | 0.24 | 0.32 |

Lower average reflective-body luminance is intentional metallic art, not discarded geometry or quality cut to pass performance. Local bright polished highlights and dark bronze spans produce distinction from original largely uniform emissive gold. Old Gaussian support/discard and geometry unchanged; appearance and contrast differ. No physical Windows Iris Xe/Metal/display photometer or true screensaver/fullscreen acceptance claimed.

## Actual tests and deterministic work

Full locked release Rust suite run independently on both first and refined experiments: **137 passed, 0 failed, 1 ignored explicit performance benchmark** each; rustfmt check passed. Includes new ABI regression for append-only palette IDs and sole Garland flag, actual Settings swatch clicks/restart without changing curve/effect, all old palette assertions, narrow Settings access and actual GPU packed/indexed/ring readback/WGSL validation.

Actual non-timed SceneGpu prepare/count harness with the same exact optimized renderer and llvmpipe Vulkan for all three appearances (temporary scratch module only, excluded from production). Counts at phase220, 1280×720, Comet; all rows exactly identical Gold/Satin/Mirror. Vertices are submitted direct or reused indexed ribbon vertices; triangles and total draw calls include current path for each mode (total draw calls also include one ambient and one head draw). Each has 42 ambient and 47 head-effect quads additionally unchanged.

| Scenario | Ribbon quads | Ribbon vertices | Ribbon triangles | Ribbon draws | Total draws |
| --- | ---: | ---: | ---: | ---: | ---: |
| Trefoil Orbit1 | 7,660 | 45,960 | 15,320 | 1 | 3 |
| Trefoil Center16 | 5,409 | 32,454 | 10,818 | 2 | 4 |
| Trefoil Chase3 | 56,669 | 226,676 | 113,338 | 14 | 16 |
| Trefoil Chase64 | 21,850 | 87,400 | 43,700 | 16 | 18 |
| Orbit curve Orbit1 | 7,660 | 45,960 | 15,320 | 1 | 3 |

Raw count log SHA256 `6c7fc8a059ebc047364965a8ef5838f6a41bc28d369bbe914298bea486521782`. No timing benchmark was run here per coordinated exclusive-slot instruction. **Resource qualification pending R72 exact integrated paired calibrated resource assessment and required hosted gates.** Deterministic work equality does not prove zero resource growth. Do not merge or claim performance pass on this receipt. Independent Claude review requested. No private Library access links in repository.

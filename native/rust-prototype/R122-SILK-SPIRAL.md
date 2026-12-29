# R122 — Silk Spiral, exploratory recursive surface

Base: exact #139 `8c5d974f55dee4f36119f0ed8a814eda137b55c9`. Owner accepts existing Heighway Dragon and Recursive Nebula; their definitions and rendering must remain unchanged. This draft adds a separate final collection entry, not a replacement for any of the original fractals.

## Mathematics and visual concept

Two concept directions were explored with actual procedurally generated and depth-rasterized 3D math geometry: a Fibonacci-like recursive Romanesco cone and a rose/purple/gold/teal logarithmic silk shell. The latter was selected for the native prototype. The original owner reference was used only as visual inspiration; no source image is embedded or reproduced.

The rolled-strip geometry has radial law `r(t) = 0.865^t`, a continuously curved transverse coordinate and signed axial rise. Each child is a smaller copy transformed by a local orthonormal frame on the parent's outer lip, at scale `0.18 r(t)`. One root has 24 children, each with three grandchildren. The moving point follows the root toward the fourth child, then its actual child at the second anchor, then the innermost grandchild, using cubic tangent-aligned continuous connectors. Depth assistance follows smooth logarithmic local radius, bounded by existing 64× zoom. Larger ancestor surfaces dim, without popping, in deep tracking. The finite atlas contains 2,049 route points and 3 recursive levels; it is not infinite geometry. The displayed x/y/z are the old-reader-compatible root curve; the overlay names the actual expanded route.

## Performance design

Dedicated lazy same-pass indexed depth surface, immutable vertex/index buffer created only on selection and dropped when leaving. No new dependency, texture, pass, raymarch or resolution/FPS compromise. Only the traversed child and grandchild have increased tessellation; all other recursive ornaments remain bounded. Exactly 14,929 vertices and 74,760 indices before visibility culling. Conservative padded common-plane AABB culling of coherent strips; no per-frame mesh generation or uploads. Derivative attenuation of fine ridges. Short 360-phase exact trace, preserving original point effects; other figures still use their original renderer. New shape's fixed native surface uses its intrinsic palette, gently accented by current selected color.

## Compatibility

Stored schema is unchanged: exact canonical parametric x/y/z and range. Older readers can parse the root rather than interpret a new unknown enum; an older application without the new collection may use its existing fallback selection, and a synthetic local copy of the root can render the formula normally. The new implementation attaches its explicit expanded route only to a full exact canonical formula; renamed or edited copies compile to the ordinary root formula. No user profile was migrated or edited. Existing 13 collection entries and their order remain unchanged.

## Qualification

Draft only. Native actual screenshots and continuous captures, old-figure matched image parity, source tests, culling readback, mandatory paired hosted resource comparison and independent Claude review are required. No physical Windows/NVIDIA/Apple GPU energy acceptance claimed. New larger surface must be measured as new functionality against the old readable root; invalid comparisons must not be used to claim zero resource increase. Future deeper rolling-local transforms need separate review and evidence.

Startup/thumbnail follow-up: exact canonical preset now uses the same lazy built-in entry model. The gallery draws and caches a small analytic scroll thumbnail without generating full geometry; the selected route's projection is cached too. New regression exercises actual collection card and selection. Local pinned Rust release suite with fresh synthetic temporary profiles: 232 passed, one intentional ignored (including actual surface cull/uncull equality). Before this fix a prior local run collided with an old temporary test profile under reused PID; no old product source was changed to conceal that test environment problem.

# 29 December owner test feedback

Exact initial target: #130 `76af776bf32322bae649f20c45b3e19c324c7a10`.
Draft qualification only. Do not merge while mandatory gates or independent
Claude review are outstanding. The approved Graphite B appearance remains the
base; alternate glass concepts are separate and optional.

- [x] R115: remove “Match particles to palette”; effective matching on every
  render, including old false/absent preferences. Preserve the old stored
  value only for rollback; do not generate extension journals merely for this
  change. Synthetic legacy false/absent/true and normal compatible save
  regression.
- [x] R116: compact circular material preview swatches (same size as base
  colors; actual material sample, not a flat hue). Preserve all 26 palette
  identifiers, selection, keyboard focus and compact scrolling. Static atlas,
  lazy upload, no extra per-frame preview work.
- [x] R117: Track and Fade remain visible and interactive on Collections
  wherever they have room. Manual F and Auto hide semantics are unchanged.
- [x] R118: content-fit Settings/Collections panels, bounded by viewport and
  control clearance; no excessive empty bottom area or clipped links.

For each revision, record actual native before/after PNGs, locked tests and
resource-gate outcome. Physical Windows/macOS power qualification remains
separate. No modifications to the frozen product or #130 branch.

## Evidence and how to test the combined candidate

- R115: real old explicit matching ON and new old-profile missing preference
  are byte-identical with hidden UI in the same 1280×720 phase; new explicit
  ON and OFF/missing are also byte-identical. Original profiles remain
  unchanged on open; legacy stored preference does not control rendering.
- R116: 18 previews had original measured bounds 129.3×24 points; new actual
  textured swatches 20×20 points. Static atlas now 84×168 instead of 288×168.
  Full labels, compact scrolling and all 26 selections tested. The hidden
  native scene is byte-identical.
- R117: old Collections had no Track/Fade hit targets. New actual pointer
  Events at 1280×720 and 320×240 navigate Track → Center → Chase, Fade →
  hidden → show, preserving a draft. Compact panel leaves a separate rail
  when enough room exists. Ordinary closed and desktop Settings screenshots
  remain byte-identical.
- R118: old Settings had 176 points from last button center to panel bottom
  at 1920×1080; both tabs now fit contents (20–42 point center-to-bottom
  acceptance including 16-point frame padding and half of button height).
  Scroll behavior and safety bounds remain intact.
- All screenshots are actual native renders from pinned Rust 1.101.0 and
  software Vulkan (Mesa 25.0.7 llvmpipe), with synthetic profiles.
  They do not establish hardware GPU/energy acceptance. See PR receipts for
  exact CI outcomes and Windows build hashes.

Package is experimental and unsigned. Use a separate copied profile, not
your real profile or frozen stable. Previous R105–R114 functionality is
unchanged except for the four owner-approved menu corrections above.

## R119 follow-up (separate draft)

Move only Yellow Arrow and Garland together to one new bottom palette row.
Keep all other ordering, labels, swatch sizes and positions unchanged where
the existing width permits; don't introduce a new section or texture. The
original atlas indices are reused. Native 1920×1080 before/after screenshots
show all other 24 swatch regions pixel-identical and the closed 1280×720 scene
byte-identical. Real UI layout test fails on the previous row assignment and
passes on the new one. R115–R118 exact #135 test package remains unchanged.

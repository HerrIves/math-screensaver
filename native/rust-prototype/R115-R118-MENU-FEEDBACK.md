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
- [ ] R116: compact circular material preview swatches (same size as base
  colors; actual material sample, not a flat hue). Preserve all 26 palette
  identifiers, selection, keyboard focus and compact scrolling. Static atlas,
  lazy upload, no extra per-frame preview work.
- [ ] R117: Track and Fade remain visible and interactive on Collections
  wherever they have room. Manual F and Auto hide semantics are unchanged.
- [ ] R118: content-fit Settings/Collections panels, bounded by viewport and
  control clearance; no excessive empty bottom area or clipped links.

For each revision, record actual native before/after PNGs, locked tests and
resource-gate outcome. Physical Windows/macOS power qualification remains
separate. No modifications to the frozen product or #130 branch.

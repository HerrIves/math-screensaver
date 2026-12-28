# R114 — experimental profile downgrade compatibility

Historical e9e7aa2a accepts only planar Koch/Dragon and Sin-Cos Map in its
strict JSON schema. Current five new selections and the true
`match_particle_palette` option reject that *whole* file, before the
selected-formula fallback. Reproduction used the exact historical and #119
storage/curve modules, synthetic profiles only, and Rust 1.89.0; the
historical reader fails and refuses a save, but leaves original bytes intact.

## Compatibility contract

- Do not touch the frozen 1.0 profile. Keep the existing separate
  `profile-v1.1` directory and the same `.curves.lock` used by the older
  reader/writer. No write on merely opening/migrating an old profile.
- Canonical spatial Koch/Dragon selections use their existing planar
  selection aliases; the new application maps these aliases back to the
  spatial built-ins. An ambiguous local alias requires the full journal.
- Other new-only selections use the historical Trefoil fallback.
  New-only custom formulas are hidden from the old collection, not deleted.
  Known simple palette/effect labels are preserved; Water/Electric use Blue,
  Wind uses Silver, other new palette labels use Gold; new Spark uses Star.
  The old version cannot reproduce these new effects or trajectory geometry.
  Renamed simple aliases map to the corresponding historical labels.
- A new-only true `match_particle_palette` is absent from the legacy
  projection and retained with the full selection/collection in the journal.
- Publish the old-schema projection as an immutable, verified
  `curves-v1-*.json` generation; do not overwrite a prior incompatible
  canonical file or recovery generation. The old application already knows
  how to read and write these generations.
- The extension journal has committed and pending records. Stage full data,
  prior raw snapshot, and reserved generation identity atomically before
  publishing the old projection. A required marker must exist before
  projection publication. Publishing the generation is the commit boundary;
  the final journal rename drops the prior snapshot. Flush files and directory
  where supported; Windows publication uses write-through/no cross-volume copy.
  Never remove the original to repair compatibility. An explicit Save to a
  new file from a corrupt pre-extension original is still allowed to publish
  a new compatible generation and extension, without repairing the original.
  If that first recovery is interrupted before projection publication, retain
  a bounded exact-byte witness (hex, at most 2 MiB) of the corrupt regular
  original in the private journal, never in logs. Recover pending full data
  only when the original is still unreadable and exactly unchanged, with
  no conflicting valid generation. Clear the witness on commit. Changed,
  removed, oversized or inaccessible originals fail closed. No explicit
  recovery bypasses a present invalid extension. Invalid generation files
  never reserve counters; select the highest validated recovery generation,
  as in the older writer, and never overwrite unrelated files.
- After an interrupted staged save: if its exact matching projection exists,
  restore the full record; if not, and the previous raw snapshot is unchanged,
  recover pending full data for the next current save. If an older writer
  changed that snapshot in the meantime, refuse to guess. Keep both data
  sources and prevent normal or explicit recovery saves from overwriting them.
  Missing/corrupt journal or missing required marker after publication fails
  closed. This is intentionally a protective error, not silent downgrade.
- An older reader/writer can change and append compatible formulas, speed,
  display, palette and effect. On current reopen, preserve those changes,
  interleave hidden formulas at their original positions and restore a newer
  selection/effect/palette if the corresponding legacy fallback is unchanged.
  An older choice different from the fallback wins. Selecting the *same*
  fallback deliberately is indistinguishable from saving without changing
  it; current therefore restores the original new-only preference. Manual
  or incompatible concurrent modifications that cannot be reconciled fail
  closed. Existing last-window-wins semantics for settings in live concurrent
  windows are unchanged; custom formula merge behavior remains intact.
- Existing version history remains available, including original incompatible
  files. Old reader pruning of a verified old-readable generation does not
  remove the current committed extension. Journal corruption/missing files
  require a separate explicit recovery decision; no automatic deletion.
- Future persisted fields or enum/label additions must update the historical
  projection and rerun old-reader/writer roundtrip tests, not relax strict
  JSON validation. The explicit stable-compatible export still omits fractals
  and now also projects new-only fields/enum choices.

No GPU/renderer change, no new dependencies, no owner profile migrated.
Physical Windows and macOS filesystem acceptance remains pending.

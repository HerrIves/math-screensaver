# Open tasks

What still has to be done or confirmed. Finished work is recorded in [docs/history/](docs/history/).

## Open acceptance from R01–R45

The code for the R items exists; the check on real hardware is missing. Tests, cross-builds and software rendering do not close them. Details are in the [closed worklist](docs/history/worklist-r01-r45.md).

| ID | Still to be confirmed |
| --- | --- |
| R10, R28 | Windows: saving the profile and writing `diagnostics.log` after "access denied" (OS error 5) |
| R16 | Windows: cause of the Bitdefender quarantine after the Donate click |
| R21, R27 | Windows with two or more monitors: black secondary screens, choosing and remembering the screen |
| R22, R33 | Windows display: no periodic strobe of the picture or the lines |
| R37 | Load of the Intel Iris Xe, measured for the process |
| macOS | The native `.saver` host does not exist in this revision |

## Owner UI worklist — 2026-12-27 (R49–R56)

Owner decision: active shared Rust on Windows, macOS and Linux; Legacy frozen. One separate PR per item. Native before/after screenshots at identical phase, scene, resolution, scale and palette, plus tests and resource evidence; send each completed item's comparison to the owner. Ask Claude to review each exact PR independently before integration. Do not mix unrelated changes, merge unreviewed PRs, lower image quality/FPS/resolution or relax AGENTS.md resource rules. Record PR/head, review and evidence on each item. Coordinate shared files and pending Claude diagnostics PR #34; no overwriting other work. Before using the owner's local Docker, ask Claude whether it needs Docker; if free, tell it the intended usage and duration. Prefer cloud work when appropriate.

| ID | Owner request | Acceptance | State |
| --- | --- | --- | --- |
| R49 | Track Point and Fade Interface controls use the same active palette color as the rest of the screen. | Both control rings/icons adapt to palette, preserve state/hover/contrast, Fade remains discoverable when hidden. | Planned |
| R50 | Move palette selection into Settings directly below Point effect. | Remove old floating palette chooser; preserve all palette choices, keyboard/focus behavior, saved profile and accessibility; show before/after settings. | Planned |
| R51 | Add a compact unobtrusive formula syntax/help hint in My Formula. | Explain the syntax and mathematical functions actually supported by the current parser, with working examples; explicitly mark unsupported integral syntax, rather than invent support. If integral support is requested, separate requirement/PR. The editor remains usable and not cluttered. | Planned |
| R52 | Add a simple moving dot to each XY/XZ/YZ small projection. | Dot shows the same current curve phase/point using the corresponding projection; simplest cheap primitive, no trails/glow or duplicated expensive sampling; no added per-frame geometry reconstruction; verified across formulas/projections. | Planned |
| R53 | Fade control has 3 modes. | Default Auto: noncentral UI/overlays fade to approximately 50% when idle, restore 100% on mouse movement/click; next Fade click hides overlays completely, next restores 100%, next cycles Auto. Central figure unaffected. Fade control stays accessible but dimmed in complete-hide mode. Preserve F shortcut semantics per approved behavior and document the mode. Explicit mode 100% stays visible without auto-fading. Test mouse, click, mode order, idle timing, menus and persistence choice. | Planned |
| R54 | Replace Track Point icon's middle ring with a solid dot. | Center is a simple filled point, not hollow ring; rest of icon state and contrast preserved. | Planned |
| R55 | Ordinary Star should be smaller: size and particle brightness around the Comet, radial sparks still fly out in all directions. | Only ordinary Star adjusted; Comet and Christmas Star unchanged. Comparable apparent scale and particle brightness at normal/high zoom, smooth independent sparks, same quality; capture sequences as well as comparable frames. | Planned |
| R56 | Christmas Tree first in collection; start with Christmas Tree + multicolor Christmas/Garland palette by default. | Tree first in collection order and new/fresh profile default tree with Garland; preserve existing user's saved curve/palette (no reset). Legacy frozen untouched. Tests and fresh-profile screenshot. | Planned |

## Separate publication task

R57: owner requested public MathSaver repository. Audit full Git history/branches/tags, issues/PRs/attachments, Actions logs/artifacts and releases for secrets or non-public personal information, licensing and runner exposure BEFORE visibility change. The local self-hosted workflow currently requires private repository; no public/untrusted PR execution on owner machine. Do not publish until safe scope confirmed; no secret values in reports.

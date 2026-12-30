# Math Screensaver

A screensaver that draws mathematical curves as glowing threads of light. Every shape is a formula: pick one, turn it, follow the light along it, or write your own.

![A Christmas tree drawn by one formula in the animated Garland color](docs/images/christmas-tree.png)

MathSaver is a native Rust/wgpu program. Ordinary playback needs no browser, account or internet connection. This branch is a consolidated **release candidate for testing**, not a released or installed version. It retains the owner-tested #157 product (commit `921d03ca86e2522958efc05bf20fb42b232ce95a`) and the reviewed main resource gate.

## What it can do

- **Fourteen built-in shapes**, from a trefoil knot to a Christmas tree, each with its formula and three flat projections.
- **Your own formulas.** Type x(t), y(t) and z(t) and see the shape at once.
- **Fractal paths.** Heighway dragon and retained spatial presets use bounded exact mathematical trajectories in the same 3D viewport. The retired Koch snowflake and Spatial Levy C remain readable in personal saved formulas, but are no longer built-in collection choices.
- **26 palette and material choices**, from simple Amber, Teal, Blue, Violet, Pink, Lime, Ice and Lavender to animated neon, gold, silver, stardust, fire, water, wind and electricity materials, plus Yellow Arrow and Garland. Garland’s lights change like those on a tree. Old profiles using the retired Electric Fork or Electric Gap select Electric Corona; the next normal save updates the palette name without dropping saved formulas or other preferences.
- **Four moving-point effects:** Comet, Spark Needle, Spark Flint and Christmas Star (with gently changing diffraction rays). Particles match the chosen palette. Follow, Chase and Auto move smoothly through the scene.
- **Tree clock and New Year:** optional local-time display for the Christmas tree, enabled by default on Garland only; local New Year fireworks and greeting have separate time limits.
- **A short tour** on first start, a local opt-in diagnostic overlay, and Advanced test settings. You can show the tour again from Settings.

![Earlier native examples from the collection](docs/images/shapes.png)

Historical screenshots illustrate the visual style; the current collection and menu have since changed.

## Controls

| Action | Mouse or key |
|---|---|
| Turn the shape | Drag with the right mouse button |
| Zoom | Mouse wheel, `+` or `-` |
| Reset the view | Double-click |
| Orbit → Track → Chase → Auto → Orbit | `G` or the tracking reticle at the bottom left |
| Hide/show interface | `F` toggles figure-only; the eye cycles Auto fade, hidden and always visible |
| Pause/resume playback | `Space` (outside the editor/preview) |
| Swap a projection into the scene | Click a small XY/XZ/YZ projection |
| Choose, write or configure | Click the top-left curve/menu icon or formula; Collections and Settings are tabs |
| Leave | `Esc` |

| Tour | Collection and editor |
|---|---|
| ![First step of the tour](docs/images/tour.png) | ![Collection of shapes and the formula editor](docs/images/collection.png) |

## Run it

There is no published stable release from this candidate yet. Exact-revision owner TEST artifacts are produced by the candidate-only GitHub Actions workflow; check their status, hashes and platform limits before running them. To build locally you need [Rust](https://rustup.rs/), and on Windows also the Visual Studio C++ Build Tools. The pinned development compiler is Rust 1.101.0. Check out the exact candidate revision recorded in the corresponding test artifact before building.

```text
git clone https://github.com/HerrIves/math-screensaver
cd math-screensaver/native/rust-prototype
rustup toolchain install 1.101.0 --profile minimal
cargo +1.101.0 run --release --locked -- --window
```

Without `--window` it starts fullscreen. Windows TEST packages include matching EXE and SCR files. The MSVC build may require Microsoft Visual C++ runtime DLLs (including VCRUNTIME140.dll); it does not require .NET, WebView2, Rust or Python for playback. Confirm the exact package imports. Do not bypass security software or alter lock settings to run a test build.

| System | State |
|---|---|
| Windows 10/11 x64 | Native EXE/SCR TEST package; unsigned. Physical GPU, real monitor and system-host acceptance remain separate. |
| macOS ARM64 / Intel | Standalone Rust viewer `.app` TEST packaging jobs (ad-hoc signing, not notarized); check actual hosted results. A native system `.saver` is not implemented. |
| Linux x86-64 | Native executable TEST ZIP; X11/Wayland viewer, XScreenSaver host source. Native desktop/system integration and older distro support require separate verification. |

Windows, macOS and Linux are first-class targets for one shared Rust renderer and UI, with separate system integration for each platform. This is still a test version. It does not replace the lock screen: keep your system password and lock settings on.

## Archived Legacy fallback

Legacy development is frozen at [the owner-approved revision](https://github.com/HerrIves/math-screensaver/tree/9d0084b81c607d8f8f366fa85e6fa3487bd26c74). The web renderer, existing hosts and seven original shared shapes remain available as a read-only reference and fallback; they will receive no new features. Existing checks remain enabled. The archived browser source, hosts, scripts and historical documentation now live in [`legacy/`](legacy/); only their paths changed. The seven canonical shared files remain in root `collections/` because the native Rust build embeds them.

[Open the archived offline web preview](legacy/preview.html). Download the HTML and open it in a browser. It supports the seven shared formulas including Christmas tree/Garland, collection and editor, F to hide/show overlays, G to change camera, and the original system hosts. See [install notes](legacy/INSTALL.md) and [measurements](legacy/TESTS.md). The Rust-only Sin-Cos recurrence remains in the native collection. The preview is not a system lock.

## Your data

Settings and your own formulas stay in a folder on your computer. The program does not send telemetry or open pages automatically. **GitHub** and **Donate via PayPal** in Settings open their respective pages only when clicked. **Propose to collection** previews a single formula; a separate click on the issue-form button opens GitHub with the reviewed formula in the URL (or just its title if too long). No credentials or other profile data are included. Only you can submit the public issue on GitHub.

## Add a shape

A new Rust shape is one small file in [`native/rust-prototype/collections/`](native/rust-prototype/collections/). The seven original root shapes remain fixed for the archived Legacy preview:

```json
{
  "name": "Trefoil",
  "x": "sin(t)+2*sin(2*t)",
  "y": "cos(t)-2*cos(2*t)",
  "z": "-sin(3*t)",
  "from": "0",
  "to": "2*pi"
}
```

In the program, **Propose to collection** prepares a public GitHub issue draft. Review it and open the filled form to submit on GitHub, or choose **Export JSON** for the local file. See [CONTRIBUTING.md](CONTRIBUTING.md).

## In this repository

| Path | Contents |
|---|---|
| [`native/rust-prototype/`](native/rust-prototype/) | The program described here, with its [technical notes](native/rust-prototype/README.md) |
| [`collections/`](collections/) | Frozen original seven shapes, still embedded by both versions |
| [`native/rust-prototype/collections/`](native/rust-prototype/collections/) | Active Rust-only shape contributions |
| [`legacy/`](legacy/) | Archived Legacy fallback: [offline preview](legacy/preview.html), [historical install notes](legacy/INSTALL.md), [verification records](legacy/TESTS.md), archived native hosts and checks |
| [`requirements.md`](requirements.md) | Requirements |
| [R130 release candidate closure matrix](native/rust-prototype/R130-RELEASE-CANDIDATE.md) | Included, superseded and deferred changes; test evidence and qualification limits |

Some working notes are in Russian.

## License

[MIT](LICENSE). The libraries and fonts it uses keep their own licenses.


### Profile isolation and backward compatibility

The candidate continues to use the existing isolated `profile-v1.1/` directory for collection, selection, settings, recovery files, locks and diagnostics inside the normal MathSaver local data directory. On first use it may read the previous profile into memory, but it never writes to the original 1.0 file. A later explicit save or settings change saves only to the isolated directory. Existing isolated data takes priority; invalid data is reported without replacing it. The optional `--profile DIRECTORY` argument is for a separate, intentionally isolated directory; the live 1.0 path and its canonical aliases are rejected. On Windows, profile and recovery source/destination paths must resolve to ordinary local disks; UNC shares (including localhost administrative shares), network drives and device paths are rejected. Normal local paths, canonical verbatim disk paths and relative paths resolving locally are supported. First-use import uses the frozen 1.0 reader’s treatment of an invalid selected formula in the original file: it clears only that selection in memory and keeps valid formulas and settings. Malformed files or invalid collections still fail closed.

If an earlier test version already saved a fractal into the original profile, keep the full original directory and all recovery files as a backup. This build can read the prior data into its isolated profile. To produce a 1.0-compatible copy, explicitly run:

```text
MathSaver --export-stable-profile PATH/TO/OLD/curves.json PATH/TO/SEPARATE_FOLDER/compatible.json
```

On Windows use the existing EXE with that argument from PowerShell (quote both paths). Use a new destination file in a separate existing folder. The export validates the source, projects compatible formulas and settings, omits newer unsupported definitions and fractal formulas from the exported copy, and clears a selected fractal so 1.0 can choose a supported curve. The isolated candidate also maintains an extension journal for newer formula/material data; never discard that journal or recovery files. It never writes over the source, an existing destination, or a live default profile. Preserve the complete original bytes and isolated copy. Review the export and its source/recovery versions before making any separate, explicit restoration of your 1.0 profile. Do not copy a fractal-bearing file into 1.0.

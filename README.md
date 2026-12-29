# Math Screensaver

A screensaver that draws mathematical curves as glowing threads of light. Every shape is a formula: pick one, turn it, follow the light along it, or write your own.

![A Christmas tree drawn by one formula in the animated Garland color](docs/images/christmas-tree.png)

It is a small native program written in Rust. It needs no browser, account or internet connection.

## What it can do

- **Ten built-in shapes**, from a trefoil knot to a Christmas tree, each with its formula and three flat projections.
- **Your own formulas.** Type x(t), y(t) and z(t) and see the shape at once.
- **Fractal paths.** Heighway dragon and retained spatial presets use bounded exact mathematical trajectories in the same 3D viewport. The retired Koch snowflake and Spatial Levy C remain readable in personal saved formulas, but are no longer built-in collection choices.
- **Seventeen palette choices**, including the nine original colors and eight optional experimental optical materials (Neon Tube, Neon Arc, Gold Satin, Gold Mirror, Silver Mercury, Silver Chrome, Stardust Nebula and Stardust Trail). Garland’s lights change like those on a tree.
- **A moving point** with a Comet, Star, or Christmas Star effect with gently changing diffraction rays. The camera can follow it or fly along the curve.
- **A short tour** on the first start. You can show it again from Settings.

![Six shapes from the collection](docs/images/shapes.png)

## Controls

| Action | Mouse or key |
|---|---|
| Turn the shape | Drag with the right mouse button |
| Zoom | Mouse wheel, `+` or `-` |
| Reset the view | Double-click |
| Follow the moving point, then fly along the curve | `G` or the ring at the bottom left |
| Hide or show the menus | `F` or the eye at the bottom left |
| Choose or write a formula | Click the formula |
| Leave | `Esc` |

| Tour | Collection and editor |
|---|---|
| ![First step of the tour](docs/images/tour.png) | ![Collection of shapes and the formula editor](docs/images/collection.png) |

## Run it

There is no ready-made download yet. To build it you need [Rust](https://rustup.rs/), and on Windows also the Visual Studio C++ Build Tools.

```text
git clone https://github.com/HerrIves/math-screensaver
cd math-screensaver/native/rust-prototype
cargo run --release --locked -- --window
```

Without `--window` it starts in full screen. To use it as a Windows screensaver, build it with `cargo build --release --locked`, copy `math-saver-native.exe` from `target/release`, rename the copy to `MathSaver.scr`, right-click it and choose **Install**.

| System | State |
|---|---|
| Windows 10/11 x64 | Active native Rust target. Test builds run; unsigned binaries may be flagged. System-host acceptance remains separate. |
| macOS | Active native Rust target. Native `.saver` is not present at this revision; build and system integration must be verified on macOS. |
| Linux x86-64 | Active native Rust target. Builds and passes its tests; native desktop/host acceptance remains separate. |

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

Some working notes are in Russian.

## License

[MIT](LICENSE). The libraries and fonts it uses keep their own licenses.


### Experimental profile isolation (1.1 fractal builds)

The experimental build stores collection, selection, settings, recovery files, locks and diagnostics in `profile-v1.1/` inside the normal MathSaver local data directory. On first use it may read the previous profile into memory, but it never writes to the original 1.0 file. A later explicit save or settings change saves only to the isolated directory. Existing experimental data takes priority; invalid data is reported without replacing it. The optional `--profile DIRECTORY` argument is for a separate, intentionally isolated directory; the live 1.0 path and its canonical aliases are rejected. On Windows, profile and recovery source/destination paths must resolve to ordinary local disks; UNC shares (including localhost administrative shares), network drives and device paths are rejected. Normal local paths, canonical verbatim disk paths and relative paths resolving locally are supported. First-use import uses the frozen 1.0 reader’s treatment of an invalid selected formula in the original file: it clears only that selection in memory and keeps valid formulas and settings. Malformed files or invalid collections still fail closed.

If an earlier experimental version already saved a fractal into the original profile, keep the full original directory and all recovery files as a backup. This build can read the prior data into its isolated profile. To produce a 1.0-compatible copy, explicitly run:

```text
MathSaver --export-stable-profile PATH/TO/OLD/curves.json PATH/TO/SEPARATE_FOLDER/compatible.json
```

On Windows use the existing EXE with that argument from PowerShell (quote both paths). Use a new destination file in a separate existing folder. The export validates the source, retains compatible formulas and settings, omits only fractal formulas from the exported copy, and clears a selected fractal so 1.0 can choose a supported curve. It never writes over the source, an existing destination, or a live default profile. Preserve the complete original bytes and isolated 1.1 copy. Review the export and its source/recovery versions before making any separate, explicit restoration of your 1.0 profile. Do not copy a fractal-bearing file into 1.0.

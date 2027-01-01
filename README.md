# Math Screensaver

**Mathematical curves drawn as glowing threads of light.** Every shape is a formula. Pick one, fly along it, change what it is made of, or write your own.

**[Download 1.0.0](#download-mathsaver-100) · [Watch the New Year trailer ▶](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/MathSaver-Deep-Space-HNY-V12.mp4)**

![A star knot drawn in blue and violet neon light, with its formula and three flat projections](docs/images/hero.png)

A native program in Rust and wgpu for Windows, macOS and Linux. It needs no browser, account or internet connection.

## Download MathSaver 1.0.0

| Platform | Download | How to start |
|---|---|---|
| Windows 10/11 x64 | [Setup.exe](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/MathSaver-1.0.0-Windows-x64-Setup.exe) · [Standalone .scr](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/MathSaver-1.0.0-Windows-x64.scr) | Run Setup or double-click the standalone file. To use the standalone file as a system screensaver, right-click it and select **Install**. |
| macOS 11+ (Intel and Apple Silicon) | [Universal DMG](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/MathSaver-1.0.0-macos-universal.dmg) | Open the DMG and copy MathSaver to Applications. Runs in a window or full screen, not as a system `.saver`. |
| Linux x86-64 | [AppImage](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/MathSaver-1.0.0-linux-x64.AppImage) | Make the file executable and run it (requires glibc 2.39+). |

[All release files and portable ZIPs](https://github.com/HerrIves/math-screensaver/releases/tag/v1.0.0) · [SHA-256 checksums](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/SHA256SUMS.txt) · [Standalone SCR checksum](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/SHA256SUMS-standalone.txt)

The 47-second Full HD trailer includes an animated promotional New Year finale. [Original 42-second trailer](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/MathSaver-trailer-42s.mp4) · [New Year trailer checksum](https://github.com/HerrIves/math-screensaver/releases/download/v1.0.0/SHA256SUMS-trailer-v12.txt)

Windows files are unsigned; macOS builds are ad-hoc signed and not notarized. Your OS may show a security warning. Only run trusted files and keep your system security protections enabled.

## Materials

The same curve can be neon, molten metal, mercury, water, wind or an electric discharge. There are 26 colors and materials, and many of them move.

![Twelve materials on the same curve](docs/images/materials.jpg)

## Shapes

Fourteen shapes are built in: knots, a Christmas tree, fractal paths, attractors and a three-body orbit. Each one shows its formula and three flat projections. Here are twelve of them.

![Twelve of the built-in shapes](docs/images/shapes.jpg)

## Fly into the picture

The camera can circle the shape, follow the moving point, chase it along the thread, or change between these views by itself. Zoom in to see how each material moves.

![Four close views: a chase along a knot, a Gosper curve, fire and lightning](docs/images/views.jpg)

## More to try

- **Write a formula.** Type x(t), y(t) and z(t) and see the shape at once.
- **Change the point of light:** Comet, Spark Needle, Spark Flint or Christmas Star.
- **Take the tour.** It starts with the program the first time. You can open it again from Settings.

## Celebrate New Year 🎆

Choose **Christmas tree** and the **Garland** palette, and leave the scene running in its normal view (not the figure-only mode toggled by `F`). At **00:00 on January 1st, local time**, fireworks start automatically and last for one minute. The greeting stays until 00:00 on January 2nd.

The **Show clock** setting is optional for the celebration; the clock is on by default for Garland on a fresh profile and can stay visible year-round. Want to see the show before midnight? Select the tree and open **Settings → Advanced → Preview New Year**. It starts with a two-second countdown and does not change your system clock.

![The Christmas tree at midnight, with fireworks and a greeting](docs/images/new-year.png)

| Shapes and the formula editor | Point effects, colors and materials |
|---|---|
| ![Collection of shapes and the formula editor](docs/images/collection.png) | ![Settings with point effects and materials](docs/images/settings.png) |

The images are actual native development captures. The Settings screenshot shows the earlier development version label; the released app is 1.0.0.

## Controls

| Action | Mouse or key |
|---|---|
| Turn the shape | Drag with the right mouse button |
| Zoom | Mouse wheel, `+` or `-` |
| Reset the view | Double-click |
| Change the camera: Orbit, Track, Chase, Auto | `G` or the reticle at the bottom left |
| Hide or show the menus | `F` or the eye at the bottom left |
| Pause | `Space` |
| Move a projection into the scene | Click the small XY, XZ or YZ picture |
| Choose or write a formula, open Settings | Click the formula or the curve icon at the top left |
| Leave | `Esc` |

## Build from source

The downloads above do not require Rust. To build the released version yourself, install [Rust](https://rustup.rs/) and, on Windows, the Visual Studio C++ Build Tools and Windows SDK.

```text
git clone https://github.com/HerrIves/math-screensaver
cd math-screensaver
git checkout v1.0.0
cd native/rust-prototype
rustup toolchain install 1.101.0 --profile minimal
cargo +1.101.0 run --release --locked -- --window
```

Without `--window`, it starts in full screen. Windows supports the native system screensaver and embedded preview. The Linux viewer supports X11 and Wayland; XScreenSaver integration exists but real-desktop acceptance remains open. macOS currently provides a standalone Metal viewer, not a system screensaver. MathSaver does not replace the lock screen; keep your system password and lock settings on.

See the [technical notes](native/rust-prototype/README.md) for development and testing instructions.

## Your data

Settings and your own formulas stay in a folder on your computer. There is no automatic telemetry or networking. **GitHub** and **Donate via PayPal** in Settings open their pages when you click them.

**Propose to collection** shows your formula first. A second click opens a GitHub issue form in your browser. The URL sends the proposal title and, when short enough, the formula to GitHub; it may remain in browser history. For longer formulas, only the title is sent and you can copy the body yourself. Nothing is posted automatically: only you can submit the issue.

If you used the original frozen version 1.0 before this native release, see [Profiles and compatibility](docs/PROFILES.md).

## Add a shape

A shape is one small file in [`native/rust-prototype/collections/`](native/rust-prototype/collections/):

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

**Export JSON** in the program creates this file for you. [CONTRIBUTING.md](CONTRIBUTING.md) explains the next step.

## In this repository

| Path | Contents |
|---|---|
| [`native/rust-prototype/`](native/rust-prototype/) | The program, with its [technical notes](native/rust-prototype/README.md) |
| [`native/rust-prototype/collections/`](native/rust-prototype/collections/) | Shapes added for the Rust program |
| [`collections/`](collections/) | The seven original shapes. They are frozen, because the first version uses them too |
| [`legacy/`](legacy/) | The first version, which ran in a browser. It is archived and gets no new features. You can still open its [offline preview](legacy/preview.html) |
| [`requirements.md`](requirements.md) | Requirements |

Some working notes are in Russian.

## License

[MIT](LICENSE). The libraries and fonts it uses keep their own licenses.

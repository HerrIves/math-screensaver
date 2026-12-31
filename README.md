# Math Screensaver

**Mathematical curves drawn as glowing threads of light.** Every shape is a formula. Pick one, fly along it, change what it is made of, or write your own.

![A star knot drawn in blue and violet neon light, with its formula and three flat projections](docs/images/hero.png)

A native program in Rust and wgpu for Windows, macOS and Linux. It needs no browser, account or internet connection.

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
- **Wait for midnight.** The Christmas tree can show the local time. At New Year it gets fireworks and a greeting.
- **Take the tour.** It starts with the program the first time. You can open it again from Settings.

![The Christmas tree at midnight, with fireworks and a greeting](docs/images/new-year.png)

| Shapes and the formula editor | Point effects, colors and materials |
|---|---|
| ![Collection of shapes and the formula editor](docs/images/collection.png) | ![Settings with point effects and materials](docs/images/settings.png) |

The images are actual native development captures; the Settings image reflects the removal of the retired material.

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

## Run it

The current test candidate targets the first public release, version 1.0.0. There is no published release yet. Successful [TEST package builds](https://github.com/HerrIves/math-screensaver/actions/workflows/owner-native-platform-packages.yml) may offer downloadable artifacts; GitHub sign-in is required and artifacts expire. To build from source, use [Rust](https://rustup.rs/) 1.101.0 and the platform prerequisites listed in [Contributing](CONTRIBUTING.md#build-from-source).

```text
git clone https://github.com/HerrIves/math-screensaver
cd math-screensaver/native/rust-prototype
rustup toolchain install 1.101.0 --profile minimal
cargo +1.101.0 run --release --locked -- --window
```

To build the draft 1.0.0 candidate before it lands on `main`, run `git switch release/r130-specialized-candidate` in the cloned repository before running Cargo.

Without `--window` it starts in full screen.

To use it as a Windows screensaver, build it with `cargo +1.101.0 build --release --locked`. Copy `math-saver-native.exe` from `target/release`, rename the copy to `MathSaver.scr`, right-click it and choose **Install**.

| System | State |
|---|---|
| Windows 10/11 x64 | Program and screensaver file. The files are not signed, so Windows may show a warning. |
| macOS, Apple Silicon and Intel | Program in its own window or full screen. A system screensaver (`.saver`) does not exist yet. |
| Linux x86-64 | Program for X11 and Wayland. XScreenSaver support is in the code but still needs tests on real desktops. |

This is a test version. It does not replace the lock screen, so keep your system password and lock settings on.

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
| [`docs/`](docs/) | [Requirements](docs/requirements.md), [profile compatibility](docs/PROFILES.md) and images |
| [`ci/`](ci/) | Mandatory resource-regression checks |

Some working notes are in Russian.

Want to help? Start with [Contributing](CONTRIBUTING.md). Please report vulnerabilities privately using our [security guidance](SECURITY.md).

## License

[MIT](LICENSE). The libraries and fonts it uses keep their own licenses.

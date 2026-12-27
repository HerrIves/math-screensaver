# Math Screensaver

A screensaver that draws mathematical curves as glowing threads of light. Every shape is a formula: pick one, turn it, follow the light along it, or write your own.

![A Christmas tree drawn by one formula in the animated Garland color](docs/images/christmas-tree.png)

It is a small native program written in Rust. It needs no browser, account or internet connection.

## What it can do

- **Eight built-in shapes**, from a trefoil knot to a Christmas tree, each with its formula and three flat projections.
- **Your own formulas.** Type x(t), y(t) and z(t) and see the shape at once.
- **Six colors**, including Garland, whose lights change like those on a tree.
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
| Windows 10/11 x64 | Main target. Test builds run; they are not signed, so Windows or an antivirus may warn about them. |
| Linux x86-64 | Builds and passes its tests. Desktop use is little tested. |
| macOS | Not verified. There is no `.saver` bundle for this version yet. |

This is still a test version. It does not replace the lock screen: keep your system password and lock settings on.

## Legacy fallback

[Open the offline web preview](preview.html). Download the HTML and open it in a browser. It supports the seven shared formulas including Christmas tree/Garland, collection and editor, F to hide/show overlays, G to change camera, and the original system hosts. See [install notes](INSTALL.md) and [measurements](TESTS.md). The Rust-only Sin-Cos recurrence remains in the native collection. The preview is not a system lock.

## Your data

Settings and your own formulas stay in a folder on your computer. The program sends nothing. It opens a web page only when you click **GitHub** or **Donate via PayPal** in Settings.

## Add a shape

A shape is one small file in [`collections/`](collections/):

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

In the program, **Propose to collection** and then **Export JSON** create this file for you. See [CONTRIBUTING.md](CONTRIBUTING.md) for the next step.

## In this repository

| Path | Contents |
|---|---|
| [`native/rust-prototype/`](native/rust-prototype/) | The program described here, with its [technical notes](native/rust-prototype/README.md) |
| [`collections/`](collections/) | Shared shapes |
| [`preview.html`](preview.html), [`native/`](native/) | The supported Legacy fallback with seven shared shapes including Christmas tree and its system hosts: [install notes](INSTALL.md), [measurements](TESTS.md) |
| [`requirements.md`](requirements.md) | Requirements |

Some working notes are in Russian.

## License

[MIT](LICENSE). The libraries and fonts it uses keep their own licenses.

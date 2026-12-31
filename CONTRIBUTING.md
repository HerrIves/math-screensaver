# Contributing

New shapes, bug reports and fixes are welcome for the active Rust product on Windows, macOS and Linux. Legacy is frozen at [`9d0084b8`](https://github.com/HerrIves/math-screensaver/tree/9d0084b81c607d8f8f366fa85e6fa3487bd26c74) and retained as reference/fallback; do not propose new Legacy features or alter its runtime, shared root collection or tests. The archived files are grouped under `legacy/`; the seven root collection files are shared with Rust and remain frozen. What you contribute is published under the [MIT license](LICENSE) of this project.

## Quick start

Fork the public repository, clone **your fork**, and create a topic branch from the current target (normally `main`). External contributors do not need write access to this repository. Open a pull request against the target; the maintainer decides what can be merged. Do not push directly to `main`. Please be respectful, focus review on the work, and do not harass contributors.

## Add a shape

1. Try your formula in the program: click the formula, edit it and watch the result.
2. Choose **Propose to collection** and review the formula JSON and destination. Use **Open filled issue form** to open a public issue draft in your browser. Sign into GitHub if needed, review the title and body, then click Submit new issue yourself. The app does not post an issue or access your GitHub credentials. If the formula is too large for the URL or no form opens, copy the full issue body or export JSON instead.
3. Alternatively, **Export JSON** saves the formula in your Downloads folder for a pull request.
4. Put the file in `native/rust-prototype/collections/` with a short lowercase name, such as `my-shape.json`. Do not modify the seven frozen root collection files, even if an older export message suggests the root path.
5. Open a pull request with a picture of the shape.

Formulas can use `t`, `pi`, numbers, `+ - * / ^`, brackets, `sin`, `cos`, `abs` and `sqrt`.

Native-only fractals may use the typed definition `"fractal": {"kind":"koch-snowflake","depth":"5"}` or `"fractal": {"kind":"heighway-dragon","depth":"11"}` in place of parametric coordinates and recurrence fields (never combine types). Depth is an integer 1–6 for Koch or 1–12 for Dragon. Every vertex of the finite approximation is retained; no arbitrary recursion/evaluation. New shape files go only in the native collection.

From the repository root, keep the frozen Legacy collection check and run the actual Rust parser against both collection directories:

```text
node legacy/validate.cjs
cd native/rust-prototype
cargo +1.101.0 test --locked collection
```

## Build from source

Use Git, [rustup](https://rustup.rs/) and the platform build tools below. The release and CI compiler is Rust **1.101.0**; the crate's declared minimum is a separate, unverified compatibility claim.

- **Windows:** Visual Studio C++ Build Tools with the Desktop development with C++ workload and Windows SDK.
- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Ubuntu 24.04 Linux:** the build and headless Vulkan test prerequisites used by our CI (plus the standard C compiler/build tools):

  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends build-essential pkg-config libxkbcommon-dev libwayland-dev mesa-vulkan-drivers libvulkan1
  ```

  For a normal interactive run, also have a working X11 or Wayland session and your system's compatible graphics driver. Other distributions need equivalent packages. See [CI configuration](.github/workflows/collection.yml) for the exact Linux test setup; the current x64 TEST package requires glibc 2.39 or newer.

From the repository root:

```sh
rustup toolchain install 1.101.0 --profile minimal --component rustfmt
cd native/rust-prototype
cargo +1.101.0 run --release --locked -- --window
```

The first build downloads the locked dependencies. The running viewer needs no internet connection.

## Change the program

From `native/rust-prototype`:

```sh
cargo +1.101.0 fmt --check
cargo +1.101.0 test --locked -- --test-threads=1
```

The full Rust suite includes headless GPU tests. On Linux, CI selects the host Mesa software Vulkan ICD and sets the Vulkan test backend (see [the collection workflow](.github/workflows/collection.yml)). A machine without a compatible adapter may not pass the full GPU suite. Report what actually ran; a skipped or failed check is not a pass.

From the repository root, `node legacy/validate.cjs` requires Node.js and `python3 ci/test_perf_gate.py` requires Python 3 (CI uses Python 3.12 for Legacy tests). These are lightweight checks; the browser smoke tests use Playwright 1.66.1 as pinned in the workflow.

Follow [development rules and the mandatory paired resource gate](AGENTS.md). There must be no confirmed resource increase. State the exact compared revisions, checked modes, tests, and system in the pull request. Attach real before/after screenshots and motion evidence for graphics changes. Do not reduce image quality, resolution, or frame rate to pass the gate. The paired gate runs in GitHub Actions for pull requests; a first-time contributor's workflow may require maintainer approval. Keep the existing acceptance criteria. For a local equivalent measurement use the exact base and candidate revisions and actual target branch with the command in AGENTS.md; historical branch names are not substitutes for the current target.

## Report a problem

Open an issue with your system, graphics card and the steps that lead to the problem. Enable local diagnostics under **Settings → Advanced → Show diagnostics** and use the exact build revision. Save-error details appear under Details when a save fails. Remove usernames, private file paths, access tokens and other personal data from logs before posting publicly. See [Security](SECURITY.md) for private vulnerability reporting.

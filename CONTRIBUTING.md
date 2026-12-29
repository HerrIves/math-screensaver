# Contributing

New shapes, bug reports and fixes are welcome for the active Rust product on Windows, macOS and Linux. Legacy is frozen at [`9d0084b8`](https://github.com/HerrIves/math-screensaver/tree/9d0084b81c607d8f8f366fa85e6fa3487bd26c74) and retained as reference/fallback; do not propose new Legacy features or alter its runtime, shared root collection or tests. The archived files are grouped under `legacy/`; the seven root collection files are shared with Rust and remain frozen. What you contribute is published under the [MIT license](LICENSE) of this project.

## Add a shape

1. Try your formula in the program: click the formula, edit it and watch the result.
2. Choose **Propose to collection**, then **Export JSON**. The file is saved in your Downloads folder.
3. Put the file in `native/rust-prototype/collections/` with a short lowercase name, such as `my-shape.json`. Do not modify the seven frozen root collection files, even if an older export message suggests the root path.
4. Open a pull request with a picture of the shape.

Formulas can use `t`, `pi`, numbers, `+ - * / ^`, brackets, `sin`, `cos`, `abs` and `sqrt`.

From the repository root, keep the frozen Legacy collection check and run the actual Rust parser against both collection directories:

```text
node legacy/validate.cjs
cd native/rust-prototype
cargo test --locked collection
```

## Change the program

The program is in `native/rust-prototype`. Before you open a pull request, run:

```text
cargo fmt --check
cargo test --locked
```

Follow [development rules and the mandatory paired resource gate](AGENTS.md). There must be no confirmed resource increase. State the exact compared revisions, checked modes, tests, and system in the pull request. Attach real before/after screenshots and motion evidence for graphics changes. Do not reduce image quality, resolution, or frame rate to pass the gate.

## Report a problem

Open an issue with your system, graphics card and the steps that lead to the problem. Error details are in **Settings → Details**. Remove your user name from file paths before you post them.

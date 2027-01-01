# Contributing

New shapes, bug reports and fixes are welcome for the active Rust product on Windows, macOS and Linux. Legacy is frozen at [`9d0084b8`](https://github.com/HerrIves/math-screensaver/tree/9d0084b81c607d8f8f366fa85e6fa3487bd26c74) and retained as reference/fallback; do not propose new Legacy features or alter its runtime, shared root collection or tests. The archived files are grouped under `legacy/`; the seven root collection files are shared with Rust and remain frozen. What you contribute is published under the [MIT license](LICENSE) of this project.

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
cargo test --locked collection
```

## Change the program

The program is in `native/rust-prototype`. Before you open a pull request, run:

```text
cargo fmt --check
cargo test --locked
```

Follow the [development rules](AGENTS.md) and [mandatory release gate v2](ci/RELEASE-GATE-V2.md). Unchanged workloads must have no confirmed increase in warmed steady CPU, GPU or synchronized frame times; new or deliberately changed materials require an explicitly approved workload budget. Startup, memory and leak checks use the separate limits defined in the policy. State exact compared revisions, modes, tests and anonymized system/adapter details in the pull request. Physical measurements are optional; hosted results are not physical energy measurements. Attach real before/after screenshots and motion evidence for graphics changes. Do not reduce image quality, resolution or frame rate to pass the gate.

## Report a problem

Open an issue with your system, graphics card and the steps that lead to the problem. Enable local diagnostics under **Settings → Advanced → Show diagnostics** and use the exact build revision. Save-error details appear under Details when a save fails. Remove your user name from file paths before you post them.

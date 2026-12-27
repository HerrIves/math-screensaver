# Contributing

New shapes, bug reports and fixes are welcome. What you contribute is published under the [MIT license](LICENSE) of this project.

## Add a shape

1. Try your formula in the program: click the formula, edit it and watch the result.
2. Choose **Propose to collection**, then **Export JSON**. The file is saved in your Downloads folder.
3. Put the file in `collections/` with a short lowercase name, such as `my-shape.json`.
4. Open a pull request with a picture of the shape.

Formulas can use `t`, `pi`, numbers, `+ - * / ^`, brackets, `sin`, `cos`, `abs` and `sqrt`.

Check the file first. The second command runs the parser that the program uses; run it in `native/rust-prototype`:

```text
node validate.cjs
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

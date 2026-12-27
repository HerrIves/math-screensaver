# Documentation map

Each topic has one document; the others link to it.

## Current documents

| Topic | Document |
|---|---|
| What the program is, controls, state of each system | [README](../README.md) |
| Open tasks and what is not confirmed yet | [TODO](../TODO.md) |
| Development rules, resource gate, graphics evidence | [AGENTS](../AGENTS.md) |
| Adding a shape, changing the program, reporting a problem | [CONTRIBUTING](../CONTRIBUTING.md) |
| Product requirements | [Requirements](requirements.md) |
| How the program works, and ideas already rejected | [Architecture](architecture.md) |
| Running, building, packaging, behavior, benchmark scripts | [Native version](../native/rust-prototype/README.md) |

## Records

These describe a fixed date or revision. They are not rules and are not updated to later versions.

| Record | Content |
|---|---|
| [Worklist R01–R45](history/worklist-r01-r45.md) | Owner feedback of 26–27 December 2026 and what was done about it |
| [Verification log R01–R45](history/verification-log.md) | Test results and measurements for the same work |
| [Resource gate: R44 baseline](history/resource-gate-r44-baseline.md) | Failed hosted runs and the reason for the one-time baseline exception |
| [R48 render-pass experiment](../ci/experiments/R48-render-pass/README.md) | Rejected; conclusions and hashes |
| [Legacy installation](../legacy/INSTALL.md), [Legacy verification](../legacy/TESTS.md) | The frozen browser version |

The raw measurements (`PERFORMANCE-*`), the R48 raw data and patches, the local resource runner and four unused Legacy files were removed on 2026-12-27 by owner decision. They remain in the Git history, for example at [`8cf96eea`](https://github.com/HerrIves/math-screensaver/tree/8cf96eea261fd32f6e99601c833870150a7d3144).

Pictures for the documents are in [`images/`](images/).

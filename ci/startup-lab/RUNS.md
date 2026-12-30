# Laboratory runs for the one-pipeline patch

Never merge this branch. Times are UTC, 2026-12-30.

| Question | Run | Lab commit | Result |
|---|---|---|---|
| Where the first image grew, stages | [52776526980, linux (marks)](https://github.com/HerrIves/math-screensaver/actions/runs/52776526980/job/163354343102) | ae3939d | done |
| Startup, 11 paired rounds: main, 36db7f1, variants | [52776526980, linux (pairs)](https://github.com/HerrIves/math-screensaver/actions/runs/52776526980/job/163354343552) | ae3939d | first image +36..44 % before, +4..5 % with the patch |
| Same, version without specialization (921d03c) | [52778658765, linux (base157)](https://github.com/HerrIves/math-screensaver/actions/runs/52778658765/job/163361592955) | cc6137a | +37.0 % before, +4.7 % with the patch |
| Windows package test commands, no patch | [52778658765, windows](https://github.com/HerrIves/math-screensaver/actions/runs/52778658765/job/163361592356) | cc6137a | 227 passed; 13 passed, 3 of 3 |
| Windows package test commands, patch | [52778658765, windows (min)](https://github.com/HerrIves/math-screensaver/actions/runs/52778658765/job/163361592903) | cc6137a | 227 passed; 13 passed, 3 of 3 |
| First crash, all tests at once, two threads, patch | [52776526980, windows (min)](https://github.com/HerrIves/math-screensaver/actions/runs/52776526980/job/163354343559) | ae3939d | red: segmentation fault |
| Crash control, no patch | [52783843041, none 1](https://github.com/HerrIves/math-screensaver/actions/runs/52783843041/job/163379369361), [none 2](https://github.com/HerrIves/math-screensaver/actions/runs/52783843041/job/163379368791) | ce0e63a | access violation 10 of 10 |
| Crash control, patch | [52783843041, min 1](https://github.com/HerrIves/math-screensaver/actions/runs/52783843041/job/163379369424), [min 2](https://github.com/HerrIves/math-screensaver/actions/runs/52783843041/job/163379369154) | ce0e63a | access violation 10 of 10 |
| Crash control, other variant | [52783843041, all 1](https://github.com/HerrIves/math-screensaver/actions/runs/52783843041/job/163379369281), [all 2](https://github.com/HerrIves/math-screensaver/actions/runs/52783843041/job/163379369270) | ce0e63a | access violation 10 of 10 |
| Frame 56, second mapping of the copy | [52767665272](https://github.com/HerrIves/math-screensaver/actions/runs/52767665272) | f047075 | green |

A green mark on run 52783843041 means only that the control ran to its end. The tests in it crashed.
Run 52782238799 is a broken control script and proves nothing. Run 52778581732 was cancelled by the laboratory.

Not in GitHub: the Iris Xe measurements were made on a private computer.

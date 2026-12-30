# The two confirmed blockers of gate run 52792913148 (d9ed2ec)

Laboratory, never merge. Raw frame times are in the artifacts of both runs. Medians and tables are in `results/`.

| Question | Run | Lab commit |
|---|---|---|
| Exact gate process, parts of Tree Chase 3x wide, stages of the first image | [52799532867](https://github.com/HerrIves/math-screensaver/actions/runs/52799532867) | 2b1261e |
| Controls on six EPYC machines: constants in the vertex program, constant material | [52802590109](https://github.com/HerrIves/math-screensaver/actions/runs/52802590109) | 8324607 |

`gate-52792913148-frames.txt` compares the 20 base and 20 candidate runs of the gate itself, frame by frame.
"d9 shared" and all variants (vsconst, nokeep, both, constcore, d9split) are controls, not proposals.

## Capture control "plain": material 0 as a constant in the fragment part only

Run [52824350399](https://github.com/HerrIves/math-screensaver/actions/runs/52824350399), lab commit c559880, table `results/plain-six-machines.txt`.
The vertex text is the one of d9ed2ec. This is a control of the capture path. It is not a product change and not a pass of the resource gate.
It can draw material 0 only and has no way to change to another material.

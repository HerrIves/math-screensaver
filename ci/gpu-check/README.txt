Ribbon program check for PR 137
===============================
Compares three programs on the same prepared frames, off screen:
  original     the shader file before PR 137
  shared       the general program of PR 137
  specialized  the program for one material and camera mode
Limit, unchanged: at most 1 of 255, in at most 0.1% of the lit colour values.

Windows:      unpack the folder, start 1-TEST.cmd
Linux, macOS: bash check-gpu.sh
              (macOS: first  xattr -d com.apple.quarantine trial-tests)

It takes one to five minutes. No window opens and nothing is installed. Do not
use the computer meanwhile, so that the times are useful. Send results.txt.
It contains the names of the graphics cards, the driver and system versions and
the measurements. A software driver or a virtual card is named and does not count.

To rebuild the same program: branch claude/ribbon-gpu-check, workflow
"Ribbon check kit for real graphics cards". Its folder native/ is identical to
the revision in REVISION.txt; the workflow stops if it is not.

# macOS universal 1.0.0 distribution

This packaging-only workflow consumes **successful**, exact source run 52882575274
for revision f88cc7f5f2d016000332a795112957fd9f17be11 (1.0.0). It does not rebuild or
change the renderer. The workflow requires both original native jobs to have passed,
checks the pinned original run attempt, artifact IDs and SHA-256 digests, ZIP receipts,
native metadata, licenses and signatures,
and creates a disk image containing one Intel + Apple Silicon application.
The Intel job mounts the image, verifies its contents, copies it to a temporary
Applications directory and captures a Metal frame from that copy. The arm64 job
tests the same DMG. Neither hosted test claims physical hardware or Finder
interaction.

Download `MathSaver-1.0.0-macos-universal.dmg` and verify its SHA-256 against SHA256SUMS.txt, open the disk
image, drag MathSaver.app into Applications, eject the disk image, then open
MathSaver in Finder. Esc exits. This is a standalone animated viewer, not a macOS
system .saver or a replacement for the lock screen. It is ad-hoc signed, **not
Developer ID signed and not notarized**. macOS may block it; do not disable or
bypass protection. Developer ID signing and notarization require a separate
authorized identity and remain release tasks.

No changes to system or personal settings are made by this process. No secrets,
external dependencies, or credentials beyond the read-only workflow token are
required. Pin a new exact successful source run/attempt/revision and both artifact IDs/digests
for each new candidate. The original source package names and metadata retain
TEST as provenance, not as the published disk image designation.

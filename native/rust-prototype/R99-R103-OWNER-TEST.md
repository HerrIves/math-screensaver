# R99–R103 combined owner test (not a release)

This draft deliberately combines the owner's current experiments with the confirmed
Windows Track/Auto fix, for isolated evaluation only. No main, frozen Legacy,
or stable profile changes. No resource-gate waiver, release, or operating-system
acceptance. Keep antivirus protection on. Builds are unsigned.

## Exact source lineage
- Parent: exact delivered test #111 `987dbb600deeab0678742b7a4384c248094b0c1e`.
- R95 coalesced real Track clicks, #112 `bf095185f4f3e6f2cfead579db6c0634f70ba148`.
- R96 Windows Auto transition CRLF normalization, stacked #118 `8ff4d4bd8ec576e1d922587122912e9052c6aac2` (includes #112 once); strict missing-anchor test retained.
- R101 unified Menu #113 `830bdc18bf0ff4323c235d2a494dd6b0822f1cfd`.
- R103 diagnostics text beside graphs #114 `f097de0555f2c785bc9be1c8a6298545685f51cf`.
- R100 optional particle color #115 `18249eaa322a6e4fbd9aad72d19cf86d32a5c1fd`.
- R99 Electric Lightning/Corona #116 `058e95aec6d51ae0d94c94f339d168da719f53e1`.
- R102 new spatial trajectories #117 `fc54a053335fec52f44578d1bfa9b0573ae5abeb`.

Exact full source diffs independently reconstructed against #111 and checked against
each source snapshot. Only the two additions after the festive WGSL helper share
a base-coordinate insertion: both particle and electricity helpers are retained.
The optional Auto shader is generated from this combined steady shader, with
its unique attenuation anchor and normalized LF source. Integer effect modes,
stable palette IDs and old profile aliases are preserved; Electric IDs 16/17
precede Garland in Element swatches. Integration-only GPU regression exercises
both electrical materials and particle color OFF/ON using a real Auto transition.
No change to the steady geometry, quality, FPS, or renderer backend policy to win
a gate.

## How to evaluate
Start the test executable with a separate synthetic profile:
- `MathSaver.exe --window --profile profiles\electric-lightning`
- `MathSaver.exe --window --profile profiles\electric-corona`
- `MathSaver.exe --window --profile profiles\particle-on` (compare `particle-off`)
- `MathSaver.exe --window --profile profiles\recursive-nebula --curve "Recursive Nebula"`
- `MathSaver.exe --window --profile profiles\thomas-flow --curve "Thomas attractor"`
- `MathSaver.exe --window --profile profiles\three-body-orbit --curve "Three-body orbit"`

The one Menu opens Collection and Settings; "Match particles to palette" is
optional and OFF by default, preserving the original head/particle colors.
Enabled setting is a new profile field; keep old binaries on separate profiles.
Track button and G cycle Orbit → Center → Chase → Auto → Orbit. F and Fade are
unchanged. Diagnostic text is now to the right of graphs on ordinary wide
screens; compact windows retain the existing scrollable fallback. The overlay
remains transparent at rest, opens on hover.

Three new spatial curves are finite bounded-atlas experiments, not infinite
physical simulation. Recursive Nebula uses nested coils; Thomas attractor and
three-body orbit are distinct cyclic/numerical trajectories. The latter traces
one body, not three simultaneous heads. See R102-SPATIAL-TRAJECTORIES.md.

## Evidence/caveats
Source functional checks and actual native images were independently inspected.
The combined exact package and native/functional receipts will be recorded in
the integration PR. Prior #111 resource and material warnings remain (R94-OWNER-TEST.md).
R95 resource gate had a +144 KiB RSS signal; R96 paired resource gate remained
red (no confirmed increases, inconclusive/unreliable readings). Actual hosted
Windows software DX12 R96 no longer cancels Auto owing to CRLF, but optional
compile ~4.61s, first transition ~1.617s and observed dwell gaps
5.04/8.45/5.17s: physical-device speed not established.
R101 closed UI targeted CPU work decreased, but standard gate was red with
uncertainty. R100 ON/OFF software timing was inconclusive; original color
OFF matched 96/96 isolated images exactly. R103 diagnostics Off, Auto idle, manual Hide and compact host images matched exactly; standard gate red/inconclusive. R100 standard gate red confirmed first-image RSS increases for Center16/Chase16. R99 final V3 targeted software 4K Chase16 comparison versus Neon Arc had no confirmed CPU/GPU growth, roughly +1.2 MiB RSS, not physical energy evidence; full gate and additional native parity receipts still pending. R102 final native old modes 30/30 exact; Three-body Chase GPU about 16% heavier than older Dragon at differing geometry/zoom, not release-qualified. Electrical and new spatial curves remain experimental; no claim of zero physical power or CPU/GPU growth.
Only matched actual measurements can qualify a production release.

No owner PC, physical GPU, macOS Apple Metal, Docker or self-hosted runner used.
The normal product CI and resource gate remain unchanged and binding. No merge.

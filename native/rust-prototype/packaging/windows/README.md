# MathSaver 1.0.0 Windows x64 unsigned TEST setup

Packaging-only draft based on the exact approved native source revision
`84e8ec430e429bca9892d5a85e4f617500870df6`. No source, profile, legacy,
resource check or renderer changes.

## User installation

Run the unsigned `MathSaver-1.0.0-Windows-x64-Setup-TEST.exe` after verifying
its SHA-256 against the separate `SHA256SUMS.txt` / build receipt. The checksum
is an integrity record, **not an Authenticode signature**. Never disable
SmartScreen or endpoint protection; if Windows blocks the unsigned TEST build,
stop and report the warning. No certificate, account or purchase is required.

Setup installs for the current Windows user, without elevation, in
`%LOCALAPPDATA%\Programs\MathSaver`. Close MathSaver before updating. The Start
menu group MathSaver contains Preview (windowed), Settings and Uninstall.
No desktop autostart, automatic application launch, service or runtime download.
All app-owned bundled license notices are installed.

The unchecked optional task **Select MathSaver as this user's Windows screen
saver** writes only the documented
[SCRNSAVE.EXE string value](https://learn.microsoft.com/en-us/windows/win32/devnotes/scrnsave-exe)
in `HKCU\Control Panel\Desktop` with the full installed `.scr` path. It
does not enable the idle timer or change timeout, screen lock/password or
Group Policy. Users can use standard Windows Screen Saver Settings to adjust
their own timer/selection separately. Enterprise policy can override user
selection. The previous string selection, or absence, is retained in an
installer-only key, restored/removed on uninstall only if MathSaver is still
selected, then the installer-only value is removed. If another saver is selected,
uninstall leaves that setting untouched. Existing profile directories and
other user files are not part of setup or uninstall.

## Provenance and reproducibility

The standalone workflow downloads only the exact existing successful
[Windows package job](https://github.com/HerrIves/math-screensaver/actions/runs/52870668605)
artifact [18290592579](https://github.com/HerrIves/math-screensaver/actions/runs/52870668605/artifacts/18290592579)
(read-only Actions permission). Outer ZIP SHA256
`70dd6adfa5a784548c431cd12f8b12e13061917526951539dfb1880f3c81060b`;
inner native ZIP SHA256
`5d72817786a5729560e19d4bb08b2fe07de3aaa852626d51abfec63f1f84d909`.
The parser verifies both digests, the exact version/target/source SHA, executable
hashes, identical EXE/SCR, static CRT import receipt and x64 PE header, then
extracts only selected app-owned files. The build rechecks actual native
`--build-info` output and executable unsigned status. The artifact expires;
the approved inner ZIP can also be validated offline with
`python prepare_payload.py --package <exact.zip> --payload <new-directory>`.
A different approved source archive would require an explicit new pinned receipt,
not a quiet fallback build.

Official [Inno Setup 7.1.1 immutable release](https://github.com/jrsoftware/issrc/releases/tag/is-7_1_1),
verified tag/commit, x64 installer asset SHA256
`8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0`.
The workflow verifies the digest and valid Windows Authenticode publisher
Pyrsys B.V. before executing the tool on the disposable hosted build runner.
The vendor's [download verification instructions](https://jrsoftware.org/inno-setup/downloads/verify)
and [release license](https://github.com/jrsoftware/issrc/blob/is-7_1_1/license.txt)
document authenticity and permission to use/redistribute (including commercial
applications); no compiler binary is committed and its standard notices are
retained. Inno Setup is the build tool only, not a runtime dependency.

The generated `INSTALLER-BUILD-INFO.json` records actual tool and source
provenance, SHA-256 and Authenticode status. `smoke.ps1` runs only on disposable
GitHub-hosted Windows: real Setup install, installed binary hash/stamp/shortcut
verification, exact installed executable offscreen WARP rendering, opt-in and
default behavior, removal and restoration including a changed selection, and
profile/lock/timeout preservation. It does not claim that Windows actually
starts the installed saver on physical idle hardware. GUI/desktop acceptance
must be performed separately, with the user's authorization.

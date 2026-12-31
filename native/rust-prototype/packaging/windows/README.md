# MathSaver 1.0.0 Windows x64 unsigned setup

Packaging-only draft based on the exact approved native source revision
`f88cc7f5f2d016000332a795112957fd9f17be11`. No source, profile, legacy,
resource check or renderer changes.

## User installation

Run the unsigned `MathSaver-1.0.0-Windows-x64-Setup.exe` after verifying
its SHA-256 against the separate `SHA256SUMS.txt` / build receipt. The checksum
is an integrity record, **not an Authenticode signature**. Never disable
SmartScreen or endpoint protection; if Windows blocks the unsigned build,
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
uninstall leaves that setting untouched. Existing profiles are retained by default. An interactive uninstall offers
the unchecked **Delete all saved settings** checkbox. Continue and confirm
the standard uninstall prompt to delete this Windows user's local MathSaver
profile at %LOCALAPPDATA%\HerrIves\MathSaver\data (including its
profile-v1.1 subdirectory). Cancel, leave the box unchecked, or use silent
uninstall to keep it. In-place reinstall/update keeps settings. Deletion
only runs after the installed executable and screensaver have been removed;
the fixed local profile path and its ancestors must not be reparse points.
Directory reparse points within the profile are removed without traversing
their targets. Other directories and files outside the profile are retained.
If cleanup cannot complete safely, it is skipped/reported.

## Provenance and reproducibility

The standalone workflow downloads only the exact existing successful
[Windows package job](https://github.com/HerrIves/math-screensaver/actions/runs/52882575274)
artifact [18295153859](https://github.com/HerrIves/math-screensaver/actions/runs/52882575274/artifacts/18295153859)
(first attempt, read-only Actions permission). Outer ZIP SHA256
`7216e235f7015a19ec9d55c1c9220e682948d609420fc366794bc72f479c49a0`;
inner native ZIP SHA256
`6a5121e4add78130b065a5c7a1029e2b981f32d3028c22b18dca236bfb084720`.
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
profile/lock/timeout preservation. A separate QA-only build simulates unchecked,
confirmed and cancelled cleanup selections through the actual uninstaller
process, checks in-place reinstall, rejects a redirected profile root and
verifies files outside the profile (including a nested junction target) are
untouched. The production silent uninstaller has no test selection switch.
The QA binary is built under the temporary work directory, never released.
This verifies the event/helper, not the visible checkbox interaction. The test additionally checks a real distinct
8.3 alias only if the hosted filesystem returns an existing alias that resolves
back to the exact path; it explicitly skips that case when such an alias is not
available. It never changes filesystem short-name policy. It does not claim that Windows actually
starts the installed saver on physical idle hardware. GUI/desktop acceptance
must be performed separately, with the user's authorization.

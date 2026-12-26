# Math Screensaver 0.9 • experimental packages

The native hosts have not passed desktop acceptance. Test in a separate session. Keep the existing system lock, password and sleep policies enabled. This visualizer provides no authentication. Host-controlled idle sessions may intercept input before the scene receives it. Open preview.html for standalone editing. Local curves are stored per web profile and do not automatically synchronize between the browser and native hosts.

## Optional donations
Set `donation-url.txt` to the owner's approved exact `https://paypal.me/<name>` `https://www.paypal.com/qrcodes/p2pqrc/<id>`, or `https://www.paypal.com/donate/?hosted_button_id=<id>` link before running `python build.py`. Leave it blank to disable the Donate via PayPal button. On Windows the same file is copied beside `preview.html`, and the host opens only this configured link in the default browser. Do not edit the file in an installed package without rebuilding the preview, and do not disable the system lock. Browser preview supports the same explicit link; external navigation from Linux/macOS system saver hosts has not been validated.

## Windows x64
Requires the .NET 8 Desktop Runtime and Microsoft Edge WebView2 Runtime. Extract the entire ZIP into a permanent folder. The unsigned MathSaver.scr needs its adjacent DLLs, runtime files and preview.html. In PowerShell from that folder, test the configuration window with `Start-Process .\MathSaver.scr -ArgumentList /c`. Choose, edit and download curves in this window; the choice is remembered for the saver. In full screen (/s) and in the settings preview (/p), clicking the formula opens the same collection and editor when Windows permits interaction. Downloading a curve exports its JSON locally and never submits it automatically. Windows may intercept input in a locked or idle session; do not disable its lock to use the editor. Test full screen with /s: F toggles figure-only mode, G cycles camera tracking, and Esc exits, when the host permits keyboard input. Select Install from the context menu of MathSaver.scr if available, then select the saver in Windows settings. Keep the password-on-resume option. To remove, select your previous saver before deleting the extracted folder. The current build covers the primary monitor.

To rebuild from the project root, run python build.py, then:
```
dotnet publish native/windows/MathSaver.csproj -c Release -r win-x64 --self-contained false -o ../windows
```
Rename MathSaver.exe to MathSaver.scr in the output, keeping all other files and including the WebView2 NuGet LICENSE.txt and NOTICE.txt when distributing. [WebView2 integration reference](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.winforms.webview2.ensurecorewebview2async).

## Linux • Debian x86-64, X11
Install the local test package with `sudo apt install ./math-screensaver.deb`. Run `math-screensaver --window`, then `math-screensaver` for full screen. Exit with Esc. For an existing XScreenSaver installation, back up ~/.xscreensaver and append a program entry for /usr/bin/math-screensaver to the programs list in the same format as the existing entries. This host expects XSCREENSAVER_WINDOW for embedding. Verify the preview in XScreenSaver before selecting it. Do not replace the desktop locker. Wayland integration is untested. To revert, select the previous saver, remove that program entry and use `sudo apt remove math-screensaver`. Build with native/linux/package.sh from the repository root on Debian with gcc, Python 3, dpkg and the GTK3, GLib, X11 and WebKitGTK 4.1 runtime libraries.

## macOS • source only
Build on macOS with Python 3 and Xcode command line tools using native/macos/build.sh. It creates ../MathSaver.saver with an ad hoc signature for local testing. This is not a notarized distribution. Double-click the locally built bundle to request installation for your account if the OS permits. Keep system protections enabled. To uninstall, select another saver and remove only MathSaver.saver from ~/Library/Screen Savers. [Apple host lifecycle](https://developer.apple.com/documentation/screensaver/screensaverview/startanimation%28%29).

## Release checklist
For each desktop record OS/version, GPU, resolution, dependencies and package version. Verify installation, settings preview, activation by actual inactivity, manual interaction when available, Esc, wake, locked resume with authentication, and removal. Repeat idle transitions and check for surviving processes. Compare CPU, GPU, memory and power against idle at the same brightness. Stop testing if authentication or screen coverage is affected.

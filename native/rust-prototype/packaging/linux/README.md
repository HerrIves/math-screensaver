# Linux x64 portable release AppImage

This packages an already-built, SHA-256-verified Linux ZIP without changing
the executable or its version. The wrapper starts the viewer in a window
when clicked with no arguments, forwards explicit CLI arguments, and does not
install services, set autostart, change display locking or screensaver settings,
or need administrator access. The existing native XScreenSaver integration is
optional and not qualified on a real desktop.

## Starting
Download, open the file's Properties → Permissions and allow it to run as a
program, then double-click. Permissions and AppImage launch support depend on
your file manager. If necessary, mark executable with `chmod +x <file>` or
launch via `./<file> --appimage-extract-and-run` when FUSE is unavailable.
No protection or lock setting should be disabled. The original verified ZIP
remains available as a fallback. The executable is unsigned.

The current candidate requires x86_64 Linux with glibc 2.39 or newer (for
example Ubuntu 24.04 or Debian 13) and compatible desktop/Vulkan drivers;
older glibc distributions and physical GPU/desktop launches are not qualified.
No Mesa/driver, system libc, or FUSE library is bundled with the application.
No claim of a native desktop screensaver installation is made.

## Build
Use Python 3.11+, desktop-file-validate, the official AppImageTool 1.9.1 binary,
and the fixed Type-2 runtime release 20251108. The wrapper checks both SHA-256
digests before execution; it never downloads or executes a shell installer.
The workflow downloads the exact original native package artifact with read-only
permissions and checks its SHA-256 and executable's embedded build information.
For later releases provide a new exact source run, ZIP digest, version and full
revision through the separate workflow's manual inputs (available when that
workflow is on the default branch). The known candidate test artifact can expire;
a failed download is a failed check, not a pass.

Tool sources: [AppImageTool release](https://github.com/AppImage/appimagetool/releases/tag/1.9.1)
and [runtime release](https://github.com/AppImage/type2-runtime/releases/tag/20251108).
See RUNTIME-SOURCE.md and APPIMAGE-RUNTIME-LICENSE.txt.

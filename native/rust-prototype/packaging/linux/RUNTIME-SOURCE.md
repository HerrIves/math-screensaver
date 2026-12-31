# AppImage runtime, source and notices

The AppImage is prefixed by the unmodified upstream x86_64 type-2 runtime
release 20251108 (MIT; static third-party libraries are listed in
APPIMAGE-RUNTIME-LICENSE.txt). Its exact bytes are independently replaceable:
the application is a SquashFS filesystem appended to this executable, not linked
to those libraries.

- Runtime binary: https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
- Corresponding runtime source (including dependency build scripts and patches):
  https://github.com/AppImage/type2-runtime/tree/20251108
- Source archive: https://github.com/AppImage/type2-runtime/archive/refs/tags/20251108.tar.gz
- Upstream build instructions: https://github.com/AppImage/type2-runtime/blob/20251108/BUILD.md
- Builder (build-time only; not shipped): https://github.com/AppImage/appimagetool/tree/1.9.1

The runtime retains its upstream license and third-party source/license links.

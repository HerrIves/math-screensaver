#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
python3 legacy/build.py
out=$(mktemp -d)
app="$out/usr/lib/math-screensaver"
mkdir -p "$app" "$out/DEBIAN" "$out/usr/bin" "$out/usr/share/applications"
cc -O2 -Wall -Wl,-z,relro,-z,now -o "$app/math-screensaver" legacy/native/linux/main.c -l:libgtk-3.so.0 -l:libgdk-3.so.0 -l:libwebkit2gtk-4.1.so.0 -l:libgobject-2.0.so.0 -l:libglib-2.0.so.0 -l:libX11.so.6
cp legacy/preview.html "$app/"
ln -s ../lib/math-screensaver/math-screensaver "$out/usr/bin/math-screensaver"
cat > "$out/DEBIAN/control" <<META
Package: math-screensaver
Version: 0.9.0
Architecture: $(dpkg --print-architecture)
Maintainer: Math Screensaver <maintainer@example.invalid>
Depends: libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0, libx11-6
Description: Mathematical 3D curves for XScreenSaver and standalone viewing
META
cat > "$out/usr/share/applications/math-screensaver.desktop" <<META
[Desktop Entry]
Type=Application
Name=Math Screensaver
Exec=math-screensaver --window
Categories=Graphics;
Terminal=false
META
chmod 755 "$out"
dpkg-deb --root-owner-group --build "$out" "${1:-../math-screensaver.deb}"

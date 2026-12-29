#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
python3 legacy/build.py
dir=../MathSaver.saver/Contents
mkdir -p "$dir/MacOS" "$dir/Resources"
cp legacy/preview.html "$dir/Resources/"
cat > "$dir/Info.plist" <<META
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>MathSaver</string>
<key>CFBundleIdentifier</key><string>app.mathscreensaver.scene</string>
<key>CFBundleName</key><string>MathSaver</string>
<key>CFBundleVersion</key><string>9</string>
<key>CFBundleShortVersionString</key><string>0.9</string>
<key>CFBundlePackageType</key><string>BNDL</string>
<key>NSPrincipalClass</key><string>MathSaverView</string>
</dict></plist>
META
plutil -lint "$dir/Info.plist"
xcrun clang -arch arm64 -arch x86_64 -mmacosx-version-min=12.0 -fobjc-arc -bundle -framework Cocoa -framework ScreenSaver -framework WebKit legacy/native/macos/MathSaver.m -o "$dir/MacOS/MathSaver"
codesign --force --sign - ../MathSaver.saver
codesign --verify ../MathSaver.saver

#!/usr/bin/env bash
# Crée « JW Video Downloader.app », signée sans compte Apple, puis le .zip à distribuer.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="target/JW Video Downloader.app"
rm -rf "$app" target/icone.iconset
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/icone.iconset
cp target/release/jw-video-downloader "$app/Contents/MacOS/"
cp LICENSE assets/polices/LICENCE-Selawik.txt "$app/Contents/Resources/"
cp assets/logo.png target/icone.iconset/icon_256x256.png
for s in 16 32 128; do
  sips -z $s $s assets/logo.png --out "target/icone.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) assets/logo.png --out "target/icone.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns target/icone.iconset -o "$app/Contents/Resources/icone.icns"
cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>JW Video Downloader</string>
<key>CFBundleDisplayName</key><string>JW Video Downloader</string>
<key>CFBundleIdentifier</key><string>io.github.tst-jw.jw-video-downloader</string>
<key>CFBundleExecutable</key><string>jw-video-downloader</string>
<key>CFBundleIconFile</key><string>icone</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleDevelopmentRegion</key><string>fr</string>
<key>CFBundleLocalizations</key><array><string>fr</string><string>en</string><string>es</string><string>pt</string><string>de</string><string>it</string><string>nl</string></array>
<key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSHumanReadableCopyright</key><string>© 2026 tst-jw, licence MIT</string>
</dict></plist>
P
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
ditto -c -k --keepParent "$app" target/jw-video-downloader-macos-arm64.zip

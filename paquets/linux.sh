#!/usr/bin/env bash
# Crée l'AppImage à partir de target/release/jw-video-downloader. Usage : paquets/linux.sh appimagetool runtime
set -euo pipefail
cd "$(dirname "$0")/.."
name=jw-video-downloader
dir=target/AppDir
rm -rf "$dir"
mkdir -p "$dir/usr/bin" "$dir/usr/share/icons/hicolor/256x256/apps" "$dir/usr/share/licenses/$name"
cp "target/release/$name" "$dir/usr/bin/"
cp "paquets/$name.desktop" "$dir/"
cp assets/logo.png "$dir/$name.png"
cp "$dir/$name.png" "$dir/usr/share/icons/hicolor/256x256/apps/"
ln -s "$name.png" "$dir/.DirIcon"
cp LICENSE assets/polices/LICENCE-Selawik.txt "$dir/usr/share/licenses/$name/"
# Le programme n'utilise que les bibliothèques du système : rien d'autre à préparer avant de le lancer.
ln -s "usr/bin/$name" "$dir/AppRun"
ARCH=x86_64 "$1" --appimage-extract-and-run --no-appstream --runtime-file "$2" "$dir" "target/$name-linux-x86_64.AppImage"

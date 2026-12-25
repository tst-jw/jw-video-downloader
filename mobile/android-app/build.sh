#!/usr/bin/env bash
# Requires Java 17+, Android platform 35, build-tools 35+, and the two native .so files.
set -euo pipefail
: "${ANDROID_JAR:?}" "${BUILD_TOOLS:?}" "${NATIVE_LIBS:?}" "${OUT:?}" "${DEBUG_KEYSTORE:?}"
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/classes" "$tmp/dex" "$tmp/lib" "$tmp/assets"
cp "$here/../../LICENSE" "$tmp/assets/LICENSE.txt"
java -m jdk.compiler/com.sun.tools.javac.Main -source 8 -target 8 -bootclasspath "$ANDROID_JAR" -classpath "$ANDROID_JAR" -d "$tmp/classes" $(find "$here/java" -name '*.java')
"$BUILD_TOOLS/d8" --min-api 24 --lib "$ANDROID_JAR" --output "$tmp/dex" $(find "$tmp/classes" -name '*.class')
"$BUILD_TOOLS/aapt2" link -I "$ANDROID_JAR" --manifest "$here/AndroidManifest.xml" -A "$tmp/assets" -o "$tmp/unsigned.apk"
cp -r "$NATIVE_LIBS/arm64-v8a" "$NATIVE_LIBS/x86_64" "$tmp/lib/"
cp "$tmp/dex/classes.dex" "$tmp/classes.dex"
(cd "$tmp"; zip -q -0 unsigned.apk classes.dex lib/*/*.so)
"$BUILD_TOOLS/zipalign" -P 16 -f 4 "$tmp/unsigned.apk" "$tmp/aligned.apk"
"$BUILD_TOOLS/apksigner" sign --ks "$DEBUG_KEYSTORE" --ks-key-alias androiddebugkey --ks-pass pass:android --key-pass pass:android --out "$OUT" "$tmp/aligned.apk"
"$BUILD_TOOLS/apksigner" verify --verbose "$OUT"

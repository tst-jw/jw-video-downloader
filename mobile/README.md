# Mobile portability proposal (DEV)

This is a source-only draft based on desktop tag v4.20.0. The mobile prototypes were developed against 4.19.0; this branch identifies them as 4.20.0 DEV for compatibility testing, not as official releases. This does not claim desktop feature parity or upstream approval. All desktop source, release workflows and packaging remain unchanged.

## Scope
- Optional mobile experiment, not an upstream commitment. The maintainer's storage concern is acknowledged: no automatic whole-catalog download; use selected media, moderate quality and capacity checks. iOS reserves 256 MiB and preflights known file sizes before transfer or local duplication. Unknown-size downloads do not have a guaranteed byte cap.
- iOS Swift/Xcode prototype: catalog, download/library tools, recovery and local Whisper integration.
- Android Java prototype: catalog, library, metadata, native Rust helper and local Whisper integration.
- Native core and build patch are isolated to the mobile directory. The Android patch targets whisper-rs-sys 0.15.0 only.
- Existing upstream MIT notice is preserved; third-party Whisper license is included. No binaries, device identifiers, model files, signing identities or credentials are distributed.

## iOS build (developer preview)
Open ios/JWVideoDownloader.xcodeproj in a compatible Xcode. For physical iOS arm64, obtain the whisper.cpp source shipped with whisper-rs-sys 0.15.0 from its published crate, then run the equivalent of:
```sh
cmake -S "$WHISPER_SRC" -B "$BUILD_DIR" -G "Unix Makefiles" \
  -DCMAKE_SYSTEM_NAME=iOS -DCMAKE_OSX_SYSROOT=iphoneos \
  -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=16.0 \
  -DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_SHARED_LIBS=OFF -DWHISPER_BUILD_TESTS=OFF \
  -DWHISPER_BUILD_EXAMPLES=OFF -DWHISPER_BUILD_SERVER=OFF \
  -DGGML_NATIVE=OFF -DGGML_METAL=OFF -DGGML_OPENMP=OFF \
  -DGGML_BLAS=OFF -DGGML_ACCELERATE=OFF
cmake --build "$BUILD_DIR" --parallel 2 --target whisper
```
Copy the resulting libwhisper.a, libggml.a, libggml-cpu.a and libggml-base.a into ios/ThirdParty/Whisper/lib. Select your own development team and permitted bundle ID for device deployment. The existing verified device build used locally built libraries; this source-only checkout still needs an independent clean build.

## Android build (developer preview)
See android-app/build.sh for Java 17+, Android platform 35, build-tools, local debugging keystore and NATIVE_LIBS requirements. Build android-core/src/lib.rs as a Rust static library for aarch64-linux-android and x86_64-linux-android, then link android-core/jni/jni_bridge.c with the API 24 NDK compiler into each ABI's libjwvd_core.so. The JNI Whisper bridge and pinned Cargo lock are in android-app/whisper-native; apply patches/whisper-rs-sys-0.15.0.patch with git apply --unidiff-zero to a local copy of that published crate and configure Cargo's local patch override before cross compilation. Native library provisioning and an independent fresh-build recipe remain review tasks, not a turnkey release.

## Validation status
The previous mobile DEV builds passed physical-device checks on one iPhone and Android devices. Those results are not a certification of this new v4.20.0-based checkout. Review compatibility and rebuild both platforms before any release; test the target iPhone, signing and permissions separately. No production release automation is enabled.

## Follow-up
Review feature overlap with v4.20.0, decide whether to reuse the current desktop core instead of keeping the prototype core, document reproducible native builds and signing, add isolated mobile CI only after maintainer review, and verify feature parity and platform distribution.

### 4.20.0 DEV validation checkpoint
- Desktop `md5.rs`, `meta.rs`, and `subs.rs` are byte-identical to the copied core at v4.20.0.
- iOS arm64 Release build succeeded using the previously built Whisper static libraries; unsigned. Four Swift host QA suites passed, including storage, partial transfer, checksum, local vault, catalog metadata, DOCX and PDF. For `LocalToolsQA`, pass an existing writable output directory as its first argument.
- Android preview14 APK built and debug-signature verified; Rust core rebuilt for arm64 and x86_64. Eight Rust tests and Java policy checks passed. Previously built Whisper JNI libraries were reused, with the bridge sources unchanged except whitespace.
- Android 4.20.0 DEV: one Pixel 8a Android 15 physical matrix (21 checks) and three Android 15 ARM virtual matrices (3 metadata, 7 transfer, 8 external checks) passed. Complementary physical reruns remain open.
- iOS: the launch-screen configuration removes the compatibility-layout issue encountered in simulator QA; arm64 Release build and all three simulator UI tests passed after the fix. Physical validation of this corrected iOS build, full desktop parity, signed distribution and reproducible fresh native dependency builds remain open.

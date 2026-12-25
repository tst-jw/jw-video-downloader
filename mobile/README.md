# Mobile portability proposal (DEV)

This is a source-only draft based on desktop tag v4.20.0. The mobile prototypes were developed against 4.19.0; their version identifiers intentionally remain DEV/4.19.0. This does not claim desktop feature parity or upstream approval. All desktop source, release workflows and packaging remain unchanged.

## Scope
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

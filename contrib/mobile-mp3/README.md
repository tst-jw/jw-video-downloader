# Shared mobile MP3 encoder prototype

Small streaming C adapter for libmp3lame. No third-party sources or binaries included. Local Mac proof uses an existing libmp3lame installation; see upstream LGPL licensing and satisfy redistribution/relinking requirements before any mobile distribution. No network media acquisition. Callers must decode authorized local input to PCM16 mono or stereo, handle cancel/cleanup, write only a temporary file until successful completion, and persist the final output safely.

Test on a Mac with existing LAME, FFmpeg and ffprobe: `PATH=/opt/homebrew/bin:$PATH sh test.sh`. LAME_PREFIX may point to a compatible local development installation.

This prototype is **not wired into an Android or iOS UI**, and is not cross-compiled for either platform. No mobile runtime tests or iOS signature are claimed. It is intended for reuse by a JNI wrapper and Swift/Objective-C bridge after maintainers review licensing and packaging.

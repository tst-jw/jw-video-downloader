#!/bin/sh
set -eu
cd "$(dirname "$0")"
: "${LAME_PREFIX:=/opt/homebrew/opt/lame}"
: "${CC:=cc}"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
"$CC" -std=c11 -O2 -Wall -Wextra -Werror -I"$LAME_PREFIX/include" mp3_encoder.c test_encoder.c -L"$LAME_PREFIX/lib" -lmp3lame -lm -o "$TMP/test"
"$TMP/test" "$TMP"
for f in "$TMP"/*.mp3; do
  name=$(basename "$f")
  ch=${name%%ch-*}
  info=$(ffprobe -v error -show_entries stream=codec_name,codec_type,channels:format=duration -of json "$f")
  python3 -c 'import json,sys; j=json.loads(sys.argv[1]); assert len(j["streams"])==1; s=j["streams"][0]; assert s["codec_name"]=="mp3" and s["codec_type"]=="audio" and s["channels"]==int(sys.argv[2]); assert abs(float(j["format"]["duration"])-2)<0.15' "$info" "$ch"
  ffmpeg -nostdin -v error -i "$f" -f null -
  echo "$name: PASS decoded audio, duration, channel count"
done

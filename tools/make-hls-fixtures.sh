#!/usr/bin/env bash
# Generates synthetic HLS test channels (ffmpeg test patterns, no real content)
# into fixtures/hls/ch<N>/index.m3u8 and serves them on :8089.
# The Android emulator reaches the host at http://10.0.2.2:8089/ch<N>/index.m3u8.
# Usage: tools/make-hls-fixtures.sh [--serve | --android-smoke | --cadence]
# Each channel is a VOD playlist that ends. For runs longer than its media,
# serve them as endless live streams: tools/mock-server.py --loop (see
# docs/testing.md, "Fixture streams").
#
# --cadence makes, instead, the frame-rate fixtures of docs/testing.md
# ("Cadence fixtures") in fixtures/hls/cadence/<name>/: 1080p at 25, 29.97,
# 50 and 59.94 frames/s and 1080i at 25 and 29.97 (top field first), each
# 4096 pictures (fields when interlaced) carrying the frame counter, flash
# and beep of tools/frame-counter.py, and fixtures/hls/cadence/playlist.m3u
# naming each as HLS and as progressive MPEG-TS (mock-server.py's
# /progressive/). The 50p and interlaced streams carry no colour
# description, as most live streams; the others are tagged BT.709.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/fixtures/hls"
mkdir -p "$dir"
if [ "${1:-}" = "--cadence" ]; then
  out="$dir/cadence"
  mkdir -p "$out"
  playlist="#EXTM3U"
  # name, pictures (fields when interlaced) per second, interlaced, BT.709 tags
  while read -r name rate interlaced tagged; do
    frames=4096
    gop=$(python3 -c "from fractions import Fraction as F; print(round(2 * F('$rate')))")
    video_options=(-c:v libx264 -preset veryfast -b:v 4M -maxrate 6M -bufsize 8M -sc_threshold 0 -pix_fmt yuv420p)
    graph_options=(--rate "$rate" --label "$name")
    if [ "$interlaced" = 1 ]; then
      frames=2048
      gop=$((gop / 2))
      graph_options+=(--interlaced)
      video_options+=(-flags +ildct+ilme -field_order tt)
    fi
    if [ "$tagged" = 1 ]; then
      # In the stream itself (VUI): primaries, transfer and matrix BT.709.
      video_options+=(-bsf:v h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1)
    fi
    rm -rf "${out:?}/$name"
    mkdir -p "$out/$name"
    ffmpeg -nostdin -loglevel error -y \
      -f lavfi -i "$(python3 "$root/tools/frame-counter.py" graph "${graph_options[@]}")" \
      -frames:v "$frames" "${video_options[@]}" -g "$gop" -keyint_min "$gop" \
      -c:a aac -b:a 128k -shortest \
      -f hls -hls_time 2 -hls_playlist_type vod \
      -hls_segment_filename "$out/$name/seg%03d.ts" "$out/$name/index.m3u8"
    playlist+=$'\n'"#EXTINF:-1 group-title=\"Cadence HLS\",$name HLS"$'\n'"http://10.0.2.2:8089/cadence/$name/index.m3u8"
    playlist+=$'\n'"#EXTINF:-1 group-title=\"Cadence TS\",$name TS"$'\n'"http://10.0.2.2:8089/progressive/cadence/$name.ts"
    echo "made cadence/$name"
  done <<'TABLE'
1080p25 25 0 1
1080p29.97 30000/1001 0 1
1080p50 50 0 0
1080p59.94 60000/1001 0 1
1080i25 50 1 0
1080i29.97 60000/1001 1 0
TABLE
  printf '%s\n' "$playlist" > "$out/playlist.m3u"
  exit 0
fi
patterns=(testsrc2 smptebars rgbtestsrc)
duration=30
video_options=(-c:v libx264 -preset veryfast -g 50 -pix_fmt yuv420p)
if [ "${1:-}" = "--android-smoke" ]; then
  # The shared live transport concatenates TS bytes. Encode one continuous
  # timeline for the full smoke journey, including its 180-second refresh wait.
  duration=300
  video_options+=(-b:v 600k -maxrate 700k -bufsize 1200k)
fi
for n in 0 1 2; do
  out="$dir/ch$n"
  if [ "$duration" = 30 ] && [ -f "$out/index.m3u8" ]; then
    continue
  fi
  mkdir -p "$out"
  ffmpeg -loglevel error -y \
    -f lavfi -i "${patterns[$n]}=size=1280x720:rate=25" \
    -f lavfi -i "sine=frequency=$((440 + n * 220)):sample_rate=48000" \
    -t "$duration" "${video_options[@]}" \
    -c:a aac -b:a 96k \
    -f hls -hls_time 2 -hls_playlist_type vod \
    -hls_segment_filename "$out/seg%03d.ts" "$out/index.m3u8"
  echo "made ch$n (${patterns[$n]})"
done
if [ "${1:-}" = "--serve" ]; then
  exec python3 -m http.server 8089 --bind 0.0.0.0 --directory "$dir"
fi

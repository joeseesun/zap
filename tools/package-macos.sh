#!/usr/bin/env bash
# [INPUT]: NSH、锁定的播放运行时、transcribe.cpp 运行时、静态 FFmpeg 和 art/icon 中的图标。
# [OUTPUT]: 自包含且通过本地签名检查的 Zap.app（内置 libmpv、transcribe.cpp 与静态 ffmpeg）。
# [POS]: 本地安装和发布签名前共用的 macOS 组包入口。
# [PROTOCOL]: Update this header on change, then check AGENTS.md
# The macOS app, self-contained: NSH's release runner as an ad hoc signed
# .app (nsh package --target macos), linked against Patina's pinned libmpv
# runtime (tools/mpv-runtime-unix: LGPL-only FFmpeg linked into one
# libmpv.2.dylib, macOS 14 or newer), which tools/bundle-macos.py copies into
# Contents/Frameworks and signs again. Runs on any Apple silicon Mac with
# that macOS; not notarized (tools/ci/package-macos.sh does that when
# signing credentials exist).
# PATINA_MPV_RUNTIME_MANIFEST and PATINA_MPV_RUNTIME_ARCHIVE substitute a
# locally built runtime candidate, still verified by hash.
# Usage: tools/package-macos.sh [output directory, default target/package]
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=tools/ci/locked-build-env.sh
source "$root/tools/ci/locked-build-env.sh"
nsh=${NSH:-$root/../nsh-patina/target/release/nsh}
out=$(mkdir -p "${1:-$root/target/package}" && cd "${1:-$root/target/package}" && pwd)
runtime="$root/target/mpv-runtime-macos"
fetch=(--platform macos --destination "$runtime")
[ -z "${PATINA_MPV_RUNTIME_MANIFEST:-}" ] || fetch+=(--manifest "$PATINA_MPV_RUNTIME_MANIFEST")
if [ -z "${PATINA_MPV_RUNTIME_ARCHIVE:-}" ] && [ -z "${PATINA_MPV_RUNTIME_MANIFEST:-}" ]; then
  PATINA_MPV_RUNTIME_ARCHIVE=$(python3 "$root/tools/ci/native_candidates.py" macos)
fi
[ -z "${PATINA_MPV_RUNTIME_ARCHIVE:-}" ] || fetch+=(--archive "$PATINA_MPV_RUNTIME_ARCHIVE")
python3 "$root/tools/mpv-runtime-unix/runtime.py" fetch "${fetch[@]}"
# The app's build script asks pkg-config where libmpv is: the runtime first,
# ahead of any Homebrew mpv on the machine.
export PKG_CONFIG_PATH="$runtime/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
test "$(cd "$(pkg-config --variable=libdir mpv)" && pwd -P)" = "$(cd "$runtime/lib" && pwd -P)"
rm -rf "$out/Zap.app" "$out/Patina.app"
# The runtime's libmpv is @rpath/libmpv.2.dylib. NSH builds and runs a helper
# that links it while packaging, and that helper has no rpath; let dyld find
# the runtime there. (Set here, not inherited: macOS drops DYLD_* variables
# when it starts a protected program such as bash. The bundled app gets its
# own rpath, @executable_path/../Frameworks, from tools/bundle-macos.py.)
export DYLD_FALLBACK_LIBRARY_PATH="$runtime/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
(cd "$root/crates/iptv-app" && PATINA_UPDATE_PACKAGE=dmg "$nsh" package --target macos -o "$out" .)
unset DYLD_FALLBACK_LIBRARY_PATH
if command -v cargo-about >/dev/null 2>&1; then
  bash "$root/tools/ci/notices.sh"
  cp -R "$root/target/notices" "$out/Zap.app/Contents/Resources/notices"
elif [ "${ZAP_ALLOW_LOCAL_WITHOUT_CARGO_ABOUT:-0}" = "1" ]; then
  echo "note: cargo-about not installed; bundling LICENSE + THIRD_PARTY_NOTICES.md for local dev build" >&2
else
  bash "$root/tools/ci/notices.sh"
  cp -R "$root/target/notices" "$out/Zap.app/Contents/Resources/notices"
fi
cp "$root/LICENSE" "$out/Zap.app/Contents/Resources/LICENSE"
cp "$root/THIRD_PARTY_NOTICES.md" "$out/Zap.app/Contents/Resources/THIRD_PARTY_NOTICES.md"
cp "$root/crates/iptv-app/fonts/OFL.txt" "$out/Zap.app/Contents/Resources/OFL.txt"
cp "$root/tools/earshot-live.py" "$out/Zap.app/Contents/Resources/earshot-live.py"
chmod +x "$out/Zap.app/Contents/Resources/earshot-live.py"
# 新系统会给单独的旧式 ICNS 加底板。由系统从原图裁出一层圆角。
resources="$out/Zap.app/Contents/Resources"
if [[ $(xcodebuild -version | awk 'NR == 1 {print int($2)}') -ge 26 ]]; then
  xcrun actool "$root/art/icon/AppIcon.icon" --compile "$resources" \
    --platform macosx --minimum-deployment-target 14.0 --target-device mac \
    --app-icon AppIcon --output-partial-info-plist "$out/AppIcon.plist"
  test -s "$resources/Assets.car" && test -s "$resources/AppIcon.icns" || {
    echo "error: missing compiled Zap icon" >&2
    exit 1
  }
  plutil -replace CFBundleIconName -string AppIcon "$out/Zap.app/Contents/Info.plist"
fi
cp "$root/art/icon/zap-logo-master.png" "$resources/AppIconEmber.png"
cp "$root/art/icon/zap-logo-crimson.png" "$out/Zap.app/Contents/Resources/AppIconCrimson.png"
python3 "$root/tools/ci/macos-sparkle.py" "$out/Zap.app"
python3 -I "$root/tools/bundle-macos.py" --runtime "$runtime" "$out/Zap.app"
# Bundle prebuilt transcribe.cpp v0.6.0 macOS Metal runtime for pure-Rust native
# Cohere Transcribe 2.0 Nano Q8_0 live transcription (loaded via dlopen at runtime).
transcribe_runtime="$root/target/transcribe-runtime-macos"
if [ ! -f "$transcribe_runtime/libtranscribe.dylib" ]; then
  mkdir -p "$transcribe_runtime"
  if [ -f "$HOME/Library/Application Support/Zap/runtime/transcribe/libtranscribe.dylib" ]; then
    cp -R "$HOME/Library/Application Support/Zap/runtime/transcribe/." "$transcribe_runtime/"
  else
    curl -fsSL "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-macos-arm64-metal.tar.gz" \
      | tar -xzf - --strip-components=1 -C "$transcribe_runtime"
  fi
fi
if [ -f "$transcribe_runtime/libtranscribe.dylib" ]; then
  mkdir -p "$out/Zap.app/Contents/Frameworks/transcribe" "$out/Zap.app/Contents/Resources/notices/transcribe-cpp"
  cp "$transcribe_runtime"/*.dylib "$out/Zap.app/Contents/Frameworks/transcribe/"
  [ -f "$transcribe_runtime/contract.json" ] && cp "$transcribe_runtime/contract.json" "$out/Zap.app/Contents/Resources/notices/transcribe-cpp/contract.json"
  if [ -d "$transcribe_runtime/licenses" ]; then
    cp -R "$transcribe_runtime/licenses/." "$out/Zap.app/Contents/Resources/notices/transcribe-cpp/"
  fi
  for lib in "$out/Zap.app/Contents/Frameworks/transcribe"/*.dylib; do
    codesign --force --sign - "$lib"
  done
  codesign --force --sign - "$out/Zap.app"
fi
# Bundle pinned self-contained static FFmpeg (GPLv3, zero non-system dylibs) into
# Contents/MacOS/ffmpeg so live captions and 24-band FFT spectrum work out of the box
# without requiring `brew install ffmpeg`.
ffmpeg_runtime="$root/target/ffmpeg-runtime-macos"
python3 "$root/tools/fetch-ffmpeg.py" --platform macos-arm64 --dest "$ffmpeg_runtime"
cp "$ffmpeg_runtime/ffmpeg" "$out/Zap.app/Contents/MacOS/ffmpeg"
chmod 755 "$out/Zap.app/Contents/MacOS/ffmpeg"
mkdir -p "$out/Zap.app/Contents/Resources/notices/ffmpeg"
cp -R "$ffmpeg_runtime/notices/." "$out/Zap.app/Contents/Resources/notices/ffmpeg/"
codesign --force --sign - "$out/Zap.app/Contents/MacOS/ffmpeg"
codesign --force --sign - "$out/Zap.app"
if command -v cargo-about >/dev/null 2>&1 || [ "${ZAP_ALLOW_LOCAL_WITHOUT_CARGO_ABOUT:-0}" != "1" ]; then
  if [ -d "$out/Zap.app/Contents/Resources/notices/mpv-runtime" ]; then
    python3 "$root/tools/ci/check-notices.py" "$out/Zap.app" mpv-runtime/components.json
  fi
  # Homebrew libraries, if the executable still links any, keep their notices
  # and source records (tools/ci/native-sources.py).
  if [ -d "$out/Zap.app/Contents/Resources/notices/native" ]; then
    python3 "$root/tools/ci/check-notices.py" "$out/Zap.app" native/components.json
    python3 "$root/tools/ci/check-notices.py" "$out/Zap.app" native/sources.json
  fi
fi
codesign --verify --deep --strict "$out/Zap.app"
echo "$out/Zap.app"

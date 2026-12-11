#!/usr/bin/env bash
# Build, Developer ID sign, Apple Notarize, staple, and package Zap macOS DMG (Apple Silicon arm64).
# Usage: scripts/release-macos-notarized.sh [--skip-build] [--skip-notarize]
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
TEAM_ID="BRCU3DPFH4"
NOTARY_PROFILE="${ZAP_NOTARY_PROFILE:-notary}"
OUT_DIR="$ROOT/target/release-notarized"
STAGE_APP="$OUT_DIR/stage/Zap.app"
SKIP_BUILD=0
SKIP_NOTARIZE=0

for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=1 ;;
    --skip-notarize) SKIP_NOTARIZE=1 ;;
    *) echo "Unknown arg: $arg" >&2; exit 2 ;;
  esac
done

SIGN_IDENTITY=$(security find-identity -v -p codesigning | grep "Developer ID Application" | grep "$TEAM_ID" | head -1 | sed 's/.*"\(.*\)".*/\1/')
[[ -n "$SIGN_IDENTITY" ]] || { echo "error: Developer ID Application cert for team $TEAM_ID not found" >&2; exit 1; }

if [[ $SKIP_BUILD -eq 0 ]]; then
  echo "==> Building Release Zap.app ..."
  CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 ZAP_ALLOW_LOCAL_WITHOUT_CARGO_ABOUT=1 \
    bash "$ROOT/tools/package-macos.sh" "$ROOT/target/package-local"
fi

SRC_APP="$ROOT/target/package-local/Zap.app"
[[ -d "$SRC_APP" ]] || { echo "error: $SRC_APP not found" >&2; exit 1; }

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR/stage"
ditto "$SRC_APP" "$STAGE_APP"
xattr -rc "$STAGE_APP"

echo "==> Inside-out Hardened Runtime Signing with $SIGN_IDENTITY ..."
# 1. Sign every Mach-O binary & dylib inside Contents/
find "$STAGE_APP/Contents" -type f \( -name '*.dylib' -o -perm -111 \) -print0 |
  while IFS= read -r -d '' binary; do
    if file "$binary" | grep -q 'Mach-O'; then
      codesign --force --options runtime --timestamp --preserve-metadata=entitlements --sign "$SIGN_IDENTITY" "$binary"
    fi
  done

# 2. Seal nested bundles (.app, .xpc, .framework) deepest-first
python3 - "$STAGE_APP" "$SIGN_IDENTITY" <<'PY'
from pathlib import Path
import subprocess
import sys

app, identity = Path(sys.argv[1]), sys.argv[2]
bundles = [
    p for p in (app / "Contents").rglob("*")
    if p.is_dir() and not p.is_symlink() and p.suffix in (".app", ".xpc", ".framework")
]
for bundle in sorted(bundles, key=lambda p: len(p.parts), reverse=True):
    subprocess.run(
        [
            "codesign", "--force", "--options", "runtime", "--timestamp",
            "--preserve-metadata=entitlements", "--sign", identity, str(bundle),
        ],
        check=True,
    )
PY

# 3. Sign main app bundle
codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$STAGE_APP"
codesign --verify --deep --strict --verbose=2 "$STAGE_APP"

VERSION=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$STAGE_APP/Contents/Info.plist")
DMG="$OUT_DIR/Zap-v${VERSION}-macos-arm64.dmg"

echo "==> Creating $DMG ..."
if command -v create-dmg >/dev/null 2>&1; then
  create-dmg \
    --volname "Zap" \
    --window-size 600 400 \
    --icon-size 110 \
    --icon "Zap.app" 160 190 \
    --app-drop-link 440 190 \
    --no-internet-enable \
    "$DMG" "$STAGE_APP" || {
      rm -f "$DMG"
      mkdir -p "$OUT_DIR/dmg-src"
      ditto "$STAGE_APP" "$OUT_DIR/dmg-src/Zap.app"
      ln -s /Applications "$OUT_DIR/dmg-src/Applications"
      hdiutil create -volname "Zap" -srcfolder "$OUT_DIR/dmg-src" -ov -format UDZO "$DMG"
    }
else
  mkdir -p "$OUT_DIR/dmg-src"
  ditto "$STAGE_APP" "$OUT_DIR/dmg-src/Zap.app"
  ln -s /Applications "$OUT_DIR/dmg-src/Applications"
  hdiutil create -volname "Zap" -srcfolder "$OUT_DIR/dmg-src" -ov -format UDZO "$DMG"
fi

codesign --force --sign "$SIGN_IDENTITY" --timestamp "$DMG"

if [[ $SKIP_NOTARIZE -eq 0 ]]; then
  echo "==> Submitting $DMG to Apple Notary Service (profile: $NOTARY_PROFILE) ..."
  xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
  echo "==> Stapling notarization ticket ..."
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$DMG"
  spctl -a -t open --context context:primary-signature -vv "$DMG"
fi

shasum -a 256 "$DMG" | awk '{print $1 "  " FILENAME}' FILENAME="$(basename "$DMG")" > "$DMG.sha256"
echo "==> Done: $DMG ($(du -h "$DMG" | cut -f1))"
cat "$DMG.sha256"

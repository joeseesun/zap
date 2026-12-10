#!/usr/bin/env bash
# 本地构建并安装 Zap.app 到 /Applications/Zap.app（参考 Rockshot scripts/install_local.sh）
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
NSH_DIR="$ROOT/../nsh-patina"
OUT_DIR="$ROOT/target/package-local"

if [ -z "${NSH:-}" ]; then
  NSH_TARGET=$(cargo metadata --manifest-path "$NSH_DIR/Cargo.toml" --no-deps --format-version 1 | python3 -c "import sys,json; print(json.load(sys.stdin)['target_directory'])")
  NSH_BIN="$NSH_TARGET/release/nsh"
else
  NSH_BIN="$NSH"
fi

if [ ! -x "$NSH_BIN" ]; then
  echo "==> Building pinned nsh CLI from ../nsh-patina ..."
  (cd "$NSH_DIR" && CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo build --release -p nsh-cli)
fi

echo "==> Packaging Zap.app ..."
CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 ZAP_ALLOW_LOCAL_WITHOUT_CARGO_ABOUT=1 NSH="$NSH_BIN" bash "$ROOT/tools/package-macos.sh" "$OUT_DIR"

echo "==> Installing Zap.app to /Applications/Zap.app ..."
rm -rf /Applications/Zap.app
cp -R "$OUT_DIR/Zap.app" /Applications/Zap.app

echo "==> Launching Zap.app ..."
open -a /Applications/Zap.app
echo "Done: /Applications/Zap.app"

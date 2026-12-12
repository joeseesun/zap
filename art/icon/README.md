# Zap app icons, banner and splash

## macOS

`AppIcon.icon/Assets/Ember.png` is the original orange lightning artwork.
`AppIcon.icon/icon.json` scales and centers the orange face under the system mask.
Keep the pale rim and transparent margins outside the mask.
With Xcode 26 or later, `tools/package-macos.sh` compiles the document to
`Assets.car` and `AppIcon.icns` before signing and sets `CFBundleIconName`.

`zap-logo-master.png` is the 1024×1024 macOS rendering of that document,
including transparent system spacing. Refresh it from the compiled app
using `NSWorkspace.icon(forFile:)` when the artwork changes. The Dock uses
it when switching back from `zap-logo-crimson.png`. NSH uses the same
rendering as its fallback. Sync it with

    uv run --no-project --with pillow python -I tools/make-icons.py --only macos

## Other targets

`glyph.svg` supplies the vector mark. `banner.svg` supplies the Android TV
banner. The startup splash uses `splash.svg` directly. `variants/` holds
alternate artwork.

The Android themed icon is a VectorDrawable converted from `glyph.svg`, so
keep that file to rectangles, circles, paths and groups whose transform is
`translate(...) scale(...)`.

Linux uses `icon-linux.png` with a 480 px tile on a 512 px canvas
for the hicolor icon theme's `512x512/apps` directory. The installed
Windows application uses `icon.ico` with a 1008 px tile on a 1024 px canvas,
rendered directly at seven sizes. Rebuild it with `--only windows`. NSH's
Windows development host uses the Linux PNG. Rebuild both assets with
`--only linux-windows`.

iOS packages use `crates/iptv-app/icon-ios.png`, an opaque 1024×1024 tile
with no inset or corner mask; iPadOS supplies the mask. The desktop icon's
transparent margins must not be used for iOS. Rebuild only this asset with
`--only ios`. The release preparation script selects it with
`--icon icon-ios.png`.

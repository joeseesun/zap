# tools/
> L2 | Parent: ../AGENTS.md

- make-icons.py — 同步 macOS 回退位图，生成其他平台图标与横幅。
- package-macos.sh — 编译 AppIcon.icon，嵌入静态 FFmpeg 与 transcribe.cpp，组装并验签 Zap.app。
- bundle-macos.py — 嵌入动态库，修正加载路径并签名。
- bootstrap.sh — 准备 macOS 与 Linux 工具链。
- bootstrap.ps1 — 准备 Windows 工具链。
- build-windows.ps1 — 编译 Windows 应用。
- package-windows.ps1 — 嵌入静态 FFmpeg 与 transcribe.cpp，组装 Windows 发布包。
- bump-version.py — 同步工作区与平台版本。
- test_version.py — 验证版本同步。
- check.sh — 执行本机检查计划。
- check-ios-simulator-entitlements.sh — 核对模拟器签名权限。
- earshot-live.py — 读取音频并生成实时双语字幕。
- fetch-ffmpeg.py — 下载、SHA-256 校验并生成各端静态 FFmpeg 及其合规声明。
- fetch-fonts.sh — 下载项目字体。
- fetch-mpv-windows.ps1 — 下载锁定的 Windows 播放库。
- fetch-mpvkit.sh — 下载 Apple 播放库。
- frame-counter.py — 生成和读取帧计数。
- make-hls-fixtures.sh — 生成 HLS 测试流。
- make-iptv-fixtures.py — 生成播放列表和节目单。
- make-track-fixtures.sh — 生成多轨测试素材。
- mock-live-cuts.py — 模拟直播断流。
- mock-server.py — 提供本地 IPTV 测试服务。
- mock-xtream.py — 模拟 Xtream 面板。
- burst.sh — 发送连续方向键并采集日志。
- perf-android-cadence.sh — 测量 Android 帧间隔。
- perf-android.sh — 采集 Android 性能数据。
- preview-guide-windows.py — 用隔离数据预览节目单。
- soak-live-faults.py — 执行播放器断流耐久测试。
- sync-host.sh — 同步宿主文件。
- test-playback-origins.py — 提供两个播放测试源。
- ui-shot.py — 在 Linux 截取页面和应用画面。
- wasm-test.mjs — 在 Node 中运行 Rust Wasm 测试。
- ci/ — 构建、校验和签名步骤。
- mpv-runtime/、mpv-runtime-ios/、mpv-runtime-unix/ — 锁定各端播放库。
- apple-airplay-probe/ — 探测 AirPlay。
- performance/ — 性能测试资源。

[PROTOCOL]: Update this header on change, then check AGENTS.md

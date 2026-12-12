# Changelog

All notable changes to **Zap (闪电台)** are documented here.

## [0.2.4-beta.3] - 2026-12-12

### 新增与体验升级 / Highlights
- **桌面端全平台内置静态 FFmpeg（零外部依赖）**：macOS（FFmpeg 9.1 GPLv3 arm64）、Windows（Gyan.dev FFmpeg 6.1.1-essentials GPLv3 x64）与 Linux（FFmpeg 7.0.2 GPLv3 x64）安装包统一内置 SHA-256 锁定、零非系统动态库依赖的静态 `ffmpeg` 与完整合规声明（`notices/ffmpeg/NOTICE.txt`），安装即用实时双语字幕与 24 段 FFT 频谱，彻底告别 `brew install ffmpeg` / `winget` 手动安装。
- **Android TV / 平板原生音频直采（零 `ffmpeg` 依赖、零 APK 体积增量）**：在 Media3 播放器 `DelayedAudioSink` 接入 `CaptionAudioTap` + 16 kHz 单声道 s16le 实时重采样器并通过 JNI 直送 Rust 字幕管线，免打包 `ffmpeg` 二进制且不触发 Android 10+ W^X 限制；电视端首次安装默认静默不弹窗打扰，配置云端 ASR 后即享实时双语字幕与频谱。
- **运行时内置路径加固**：纯 Rust `NativeCaptionDaemon` 与 Python 兜底引擎 `earshot-live.py` 均优先解析应用内置 `ffmpeg`，并校验可执行权限。

## [0.2.4-beta.2] - 2026-12-11

### 新增与体验升级 / Highlights
- **发现页音视频播放全面统一**：发现页电台复用与「闪电电台」一致的全舞台播放器（旋转黑胶唱盘、唱臂、官方台标、120fps GPU 氛围可视化、实时滚动双语字幕），底部播控坞完整提供 `上一台 / 暂停·播放 / 下一台`、双语字幕开关与模式、可视化切换、静音与一键订阅；发现页视频下方同步补齐 `上一频道 / 下一频道` 快捷切台。
- **Android TV / 平板 10 英尺大屏发现页**：支持遥控器与触控浏览全球开放目录（`iptv-org` / `IPRD` / `Radio Browser`）、在线测活、一键试看与批量订阅导入；修复首次启动自动导入内置 177 套电视与电台源。
- **Windows 实时双语字幕全面可用**：支持原生 `transcribe.dll` 本地识别、内置 `earshot-live.py` 并修复 Windows `PATH` 识别，保存云端 ASR 配置后自动生效；双语字幕模式全语种常驻可用，按实际识别文本智能触发翻译。
- **桌面浅色模式与 macOS 新图标适配**：完善设置页浅色主题视觉、macOS 窗口红绿灯同步与新系统 `AppIcon.icon` 图标遮罩编译。

## [0.2.4-beta.1] - 2026-12-11

### 新增与重磅升级 / Highlights
- **120fps Metal / WGPU 全舞台 GPU 声场可视化**：基于原生 WGSL 片段着色器零拷贝渲染 4 种艺术声场（`流体丝带`、`声场波纹`、`建筑点阵`、`利萨如声迹`），内置 2D 光学阅读保护区确保歌词清晰可读；黑胶唱片改为静态矢量 + GPU 旋转，彻底消除 CPU 帧渲染瓶颈。
- **免费离线实时双语字幕**：支持一键后台下载 `Cohere Transcribe 2.0 Nano Q8_0`（503 MB，Metal 硬件加速，14 语种），中文频道默认静默不启字幕（避免叠字并提速 3.5 秒切台），外语频道自动开启双语字幕；全屏播放条实时字幕开关移至 CC 图标右侧。
- **多维智能频道排序**：告别默认字母序，按「实测可达速度 → 4K/1080p 画质 → 收藏偏好 → 中文/母语亲和 → 台标与实时 EPG 完整度」自动排序。
- **极简浅色 / 深色双主题与品牌字标**：采用高克制黑白极简体系 + 定制几何矢量 `Zap` 字标 + 炽焰橙/朱砂红双图标实时热切换；移除侧边栏低频「添加播放列表」按钮并收纳至播放列表下拉框底部。
- **简化二态真全屏交互**：首页预览双击或点全屏按钮直达系统全屏，全屏下双击或点退出直返首页。
- **全球开放目录发现与缓存**：聚合 iptv-org / IPRD / Radio Browser / Radiolise 全球公开源，内置 24 小时本地缓存（后台可配置 `6h / 24h / 3d / 7d`，断网自动回退旧缓存）与异步并发验活。
- **首个 Apple 公证正式安装包**：macOS Apple Silicon 版经 Apple Developer ID 签名与公证装订，开箱即用。

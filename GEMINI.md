# Zap（闪电台）— 跨平台开源电视直播、全球电台与实时字幕翻译播放器

Rust 2024 + NSH 0.9 + libmpv + SQLCipher + iptv-radio + iptv-captions。
Zap 基于开源项目 [Patina IPTV](https://github.com/teng-lin/patina-iptv)（AGPL-3.0-only）演进，融合 [乔木电台 qiaomu-radio](https://github.com/joeseesun/qiaomu-radio)（GPL-3.0-or-later）与 [Earshot](https://github.com/rjwittams/earshot)（Apache-2.0）的实时转写与双语字幕翻译管线。`LICENSE` 保持 `AGPL-3.0-only`，所有上游版权与致谢完整保留于 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

<identity>
产品名称: Zap（中文名：闪电台）。
Bundle ID / App ID: ai.qiaomu.zap。
URL scheme: zap://。
Bonjour 局域网同步服务: _zap-sync._udp。
备份后缀: .zapbackup（读取兼容 .patinabackup）。
数据目录: macOS/iOS ~/Library/Application Support/Zap · Linux ~/.local/share/zap · Windows %LOCALAPPDATA%\Zap · Android 应用私有 files 目录。
更新与发布源: https://github.com/joeseesun/zap/releases · 官网规划 https://zap.qiaomu.ai。
上游追踪: git remote `upstream` -> https://github.com/teng-lin/patina-iptv.git。
</identity>

<directory>
crates/iptv-core/ - 便携核心领域模型（节目单、播放、录制、家长控制、能力矩阵，wasm32 安全）
crates/iptv-radio/ - 闪电直播 & 闪电电台便携引擎：109 个实测 4K/1080p/HD 视频直播源 + 68 个中文/全球精选电台（全量 `tvg-language` + `url-tvg="https://epg.pw/xmltv/epg_CN.xml.gz"` 公开 EPG）、全球开放目录协议（`iptv-org` 含频道级 UA/Referer、`IPRD` 每日测活电台、`Radio Browser` 50,000+ 库）、本机口味排序与 `#EXTM3U` 导出（wasm32 安全）
crates/iptv-captions/ - Earshot 实时转写与双语字幕翻译便携引擎：Cohere Transcribe 2.0 Nano GGUF Q8_0（`handy-computer/cohere-transcribe-2.0-nano-gguf`）与 ONNX Q4、Firefox Translations (Bergamot) 模型清单、16 kHz 静音/VAD 实时切片、14 语种自动识别、英语中转路由与双语滚动字幕状态机（wasm32 安全）
crates/iptv-net/ - 安全 HTTP/HLS 中继与录制拉流适配器（PublicResolver 拦截 LAN/回环/元数据 SSRF，并兼容 Clash/Surge/Mihomo 域名 TUN Fake-IP 198.18.0.0/15）
crates/iptv-providers/ - M3U/M3U8、Xtream Codes、Stalker 协议解析（sans-IO，wasm32 安全）
crates/iptv-epg/ - XMLTV EPG 解析与快照
crates/iptv-guide/ - 节目单索引与回看调度
crates/iptv-presentation/ - 纯呈现状态机与 11 语种消息目录（src/i18n/messages.tsv）
crates/iptv-runtime/ - 异步运行时、SQLCipher 存储调度、更新发现与模块重导出（radio / captions）
crates/iptv-player-mpv/ - 桌面端 libmpv 渲染与画中画适配器（默认 Chrome 131 UA 兼容防盗链源，保留 patina-relay-guard-v1 校验）
crates/iptv-cast/ - Chromecast 与 AirPlay 投屏中继
crates/iptv-sync/ - 局域网设备同步与二维码配对（_zap-sync._udp）
crates/iptv-app/ - NSH 多端主应用界面：原生 macOS 一体无黑条标题栏（`TitleBarStyle::Hidden` + `Sidebar` 毛玻璃）、首装 3 阶段启动动画与日常秒开分流（`shell/startup_view.rs`）、单屏极简 Onboarding 与 Cohere Q8 错峰后台预下载开关（含 `huggingface.co` → `hf-mirror.com` 镜像回退与侧栏进度胶囊）、烈焰闪电（默认）/ 绯红折纸（内置可替换）3D 图标与 Ember/Crimson 双主题色板（Obsidian 深色 / 暖纸浅色）、三栏式 Discover 发现页（为你推荐本地口味排序、官方台标 `logos.json`、标签清洗、图标批量验活与防跳动自动排序、静谧 28×28 图标订阅、匿名 SHA-256 众包健康度聚合）、频道栏一键并发测活与自动排序（`guide/grid/desktop.rs`）、SubCast 风格 AI 模型配置面板（ASR / LLM / TTS + OpenRouter 实时拉取模型与场景首选模型路由 `screens/settings_view/ai_models_card.rs`）、24 段峰值保持 FFT 电台舞台（`guide/grid/radio_stage.rs`）与纯 Rust `transcribe.cpp`（Metal/CPU）实时字幕引擎
crates/iptv-web/ - WebAssembly 电视端入口
crates/iptv-tui/ - 终端界面调试入口
services/health-telemetry/ - Cloudflare Workers + D1 + KV 匿名流媒体健康度众包聚合后端（`https://zap-health-telemetry.vista8.workers.dev`，仅存 URL SHA-256 与投票延迟，零 PII）
hosts/android/ - Android TV 与 Android 平板/手机宿主（applicationId: ai.qiaomu.zap）
hosts/tizen/ + hosts/tizen-nsh/ - Samsung Tizen TV 宿主
art/icon/ - 烈焰闪电 macOS 原图与系统遮罩（AppIcon.icon）、Dock 回退图（zap-logo-master.png）与绯红折纸 3D 可替换图标母版（zap-logo-crimson.png）及精简矢量标记（glyph.svg / splash.svg）
docs/spec/ - 跨平台身份、能力对齐与电台/字幕架构契约（CROSS_PLATFORM.md）
scripts/ - 本机构建与安装脚本（install_local.sh）
tools/ - CI 校验、libmpv 锁定运行时与静态 FFmpeg 拉取（fetch-ffmpeg.py）、多端打包脚本（package-macos.sh / package-windows.ps1 / make-icons.py）与桌面端常驻热加载 `Qwen3-ASR-0.6B-8bit` 单流双路 3.5s 预读 HLS+PCM 实时字幕与 24 段 FFT 频谱守护引擎（earshot-live.py）
</directory>

<config>
Cargo.toml - Rust 2024 工作区清单，同级依赖 ../nsh-patina（commit 锁定于 nsh.rev）
crates/iptv-app/nsh.json - NSH 应用清单（name: Zap, id: ai.qiaomu.zap, schemes: ["zap"]）
crates/iptv-presentation/src/i18n/messages.tsv - 11 语种界面词条单一事实源（受 catalog_lint 强约束）
THIRD_PARTY_NOTICES.md - 上游 Patina、乔木电台、Earshot、NSH 与第三方组件授权声明
</config>

[PROTOCOL]: Update this header on change, then check ../AGENTS.md

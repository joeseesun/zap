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
crates/iptv-radio/ - 闪电直播 & 闪电电台便携引擎：109 个实测 4K/1080p/HD 视频直播源（融合 vbskycn/iptv、Free-TV/IPTV、fanmingming/live、iptv-org 与 qiaomu-iptv，按央视与卫视 / 电影与武侠 / 动漫与少儿 / 纪录片与旅行 / 欧美英语 / 日韩频道 / 欧洲频道清晰分组）+ 68 个中文/全球精选电台（共 177 台，全量显式 `tvg-language` 语种标注）、本机口味排序与 `#EXTM3U` 一键合集导出（wasm32 安全）
crates/iptv-captions/ - Earshot 实时转写与双语字幕翻译便携引擎：Cohere Transcribe 2 ONNX Q4 与 Firefox Translations (Bergamot) 模型清单、16 kHz 静音/VAD 实时切片、14 语种自动识别、英语中转路由与双语滚动字幕状态机（wasm32 安全）
crates/iptv-net/ - 安全 HTTP/HLS 中继与录制拉流适配器（PublicResolver 拦截 LAN/回环/元数据 SSRF，并兼容 Clash/Surge/Mihomo 域名 TUN Fake-IP 198.18.0.0/15）
crates/iptv-providers/ - M3U/M3U8、Xtream Codes、Stalker 协议解析（sans-IO，wasm32 安全）
crates/iptv-epg/ - XMLTV EPG 解析与快照
crates/iptv-guide/ - 节目单索引与回看调度
crates/iptv-presentation/ - 纯呈现状态机与 11 语种消息目录（src/i18n/messages.tsv）
crates/iptv-runtime/ - 异步运行时、SQLCipher 存储调度、更新发现与模块重导出（radio / captions）
crates/iptv-player-mpv/ - 桌面端 libmpv 渲染与画中画适配器（保留 patina-relay-guard-v1 校验）
crates/iptv-cast/ - Chromecast 与 AirPlay 投屏中继
crates/iptv-sync/ - 局域网设备同步与二维码配对（_zap-sync._udp）
crates/iptv-app/ - NSH 多端主应用界面（Rockshot 风格三段式 GPU 启动动画 `shell/startup_view.rs` + Liquid Glass 品牌 Logo、YouTube × Netflix × 爱奇艺风格左侧清晰中文导航栏含「添加频道源」直达入口 + 顶部搜索栏 + 无边框 16:9 影院海报墙与右上角语种徽标 `guide/grid/cards.rs` + 无遮挡 Hero 影院舞台 `guide/header.rs`、电视视频与电台音频彻底分离浏览、24 段实时 CAVA FFT 音频电平动效 + 播放/暂停/上下台控台与 4 行滚动转写舞台 `guide/grid/radio_stage.rs` + 全屏音频可视化舞台、完整独立全窗口设置页含一键「+ 添加播放列表」按钮 `screens/settings_view/view.rs`、基于常驻热加载 `Qwen3-ASR-0.6B-8bit` 守护进程的实时字幕：中文频道自动单语中文转写，外语频道自动双语对照翻译）
crates/iptv-web/ - WebAssembly 电视端入口
crates/iptv-tui/ - 终端界面调试入口
hosts/android/ - Android TV 与 Android 平板/手机宿主（applicationId: ai.qiaomu.zap）
hosts/tizen/ + hosts/tizen-nsh/ - Samsung Tizen TV 宿主
art/icon/ - 闪电台矢量母版（glyph.svg / splash.svg / banner.svg），经 tools/make-icons.py 生成全平台图标
docs/spec/ - 跨平台身份、能力对齐与电台/字幕架构契约（CROSS_PLATFORM.md）
scripts/ - 本机构建与安装脚本（install_local.sh）
tools/ - CI 校验、libmpv 锁定运行时拉取、多端打包脚本（package-macos.sh / make-icons.py）与桌面端常驻热加载 `Qwen3-ASR-0.6B-8bit` 单流双路 3.5s 预读 HLS+PCM 实时字幕与 24 段 FFT 频谱守护引擎（earshot-live.py）
</directory>

<config>
Cargo.toml - Rust 2024 工作区清单，同级依赖 ../nsh-patina（commit 锁定于 nsh.rev）
crates/iptv-app/nsh.json - NSH 应用清单（name: Zap, id: ai.qiaomu.zap, schemes: ["zap"]）
crates/iptv-presentation/src/i18n/messages.tsv - 11 语种界面词条单一事实源（受 catalog_lint 强约束）
THIRD_PARTY_NOTICES.md - 上游 Patina、乔木电台、Earshot、NSH 与第三方组件授权声明
</config>

[PROTOCOL]: Update this header on change, then check ../AGENTS.md

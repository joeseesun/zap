# Zap（闪电台）跨平台约定与多端契约

> 父级: `/GEMINI.md` · 工作区总纲: `../AGENTS.md`

Zap 采用 **单仓多端（Rust 2024 + NSH）** 架构，所有平台共享同一套便携核心（`iptv-core`、`iptv-presentation`、`iptv-providers`、`iptv-radio`、`iptv-captions`、`iptv-runtime`）与同一份跨端契约。改动下列任一约定时，必须先更新本文件再改实现。

---

## 1. 身份、路径与协议

| 项 | macOS | Windows | Linux | Android TV / 平板手机 | iPadOS（未来含 iPhone） | Samsung Tizen TV |
| --- | --- | --- | --- | --- | --- | --- |
| 应用名 | Zap（闪电台） | Zap | Zap | Zap | Zap | Zap |
| 应用标识 | Bundle ID `ai.qiaomu.zap` | App ID `ai.qiaomu.zap` | Desktop ID `ai.qiaomu.zap` | `applicationId = ai.qiaomu.zap` | Bundle ID `ai.qiaomu.zap` | Tizen App ID |
| 数据目录 | `~/Library/Application Support/Zap` | `%LOCALAPPDATA%\Zap` | `~/.local/share/zap` | 应用私有 `filesDir` | App Container `Application Support/Zap` | IndexedDB |
| URL Scheme | `zap://` | `zap://` | `zap://` | `zap://` | `zap://` | — |
| 局域网同步 mDNS | `_zap-sync._udp.local.` | `_zap-sync._udp.local.` | `_zap-sync._udp.local.` | `_zap-sync._udp.local.` | `_zap-sync._udp.local.` | — |
| 备份文件 | `Zap.zapbackup`（读取兼容 `.patinabackup`） | 同左 | 同左 | 同左 | 同左 | — |
| 投屏环境变量 | `ZAP_CAST_RELAY_PORT`（兼容 `PATINA_*`） | 同左 | 同左 | — | — | — |
| 更新与发布源 | `github.com/joeseesun/zap/releases` | 同左 | 同左 | 同左 | App Store / TestFlight | 手动 `.wgt` |
| 本地模型缓存目录 | `<DataDir>/models/earshot/` | `<DataDir>\models\earshot\` | `<DataDir>/models/earshot/` | `<filesDir>/models/earshot/` | `<DataDir>/models/earshot/` | 仅远端/禁用 |

---

## 2. 多端能力矩阵

| 能力模块 | macOS | Linux | Windows | Android TV | Android 平板/手机 | iPadOS | Tizen TV | 未来规划（iPhone / tvOS） |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 直播电视（M3U / Xtream / Stalker） | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | 规划中 |
| XMLTV EPG 节目单与回看 | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | 规划中 |
| 点播电影与剧集（VOD） | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — | 规划中 |
| 多画面（Multiview） | 最多 4 路 | 最多 4 路 | 最多 4 路 | 最多 2 路 | 最多 2 路 | 最多 4 路 | — | tvOS 2–4 路 |
| 画中画（PiP）与多窗口 | ✅ | ✅ | ✅ | — | ✅ | ✅ | — | iOS ✅ |
| 投屏（Chromecast / AirPlay） | 两者皆支持 | 两者皆支持 | 两者皆支持 | — | 两者皆支持 | AirPlay | — | AirPlay |
| 本地直播录制 | ✅ | ✅ | ✅ | ✅ | ✅ | 仅前台 | — | — |
| SQLCipher 加密库与二维码同步 | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | 非加密 | ✅ |
| **闪电电台（`iptv-radio`）** | ✅ 便携引擎就绪 | ✅ 便携引擎就绪 | ✅ 便携引擎就绪 | ✅ 便携引擎就绪 | ✅ 便携引擎就绪 | ✅ 便携引擎就绪 | ✅ wasm32 就绪 | ✅ 共享引擎 |
| **Earshot 实时转写与双语字幕（`iptv-captions`）** | 核心引擎就绪（桌面端首期接入音频分路与 ONNX/Bergamot） | 核心引擎就绪 | 核心引擎就绪 | 规划中（轻量模型/局域网代理） | 规划中 | 规划中 | 仅外部字幕 | 规划中 |

---

## 3. 闪电电台契约（`crates/iptv-radio`）

移植自 **乔木电台（`joeseesun/qiaomu-radio`）**，所有平台共用纯 Rust 便携实现（零平台依赖，`wasm32-unknown-unknown` 编译通过）：

- **7 大场景频道（`RadioMood`）**：`recommend`（为你推荐）、`focus`（专注）、`unwind`（松弛）、`jazz`（爵士）、`classical`（古典）、`energy`（能量）、`world`（世界音乐）。
- **目录与回退策略**：
  1. 优先查询 Radio Browser 公共 HTTPS 镜像（`de1` / `nl1` / `fi1.api.radio-browser.info/json/stations/search`），仅接收 `https://` 且 `lastcheckok == 1` 的在线流并按 `id + stream_url` 双重去重；
  2. 目录不可达且无额外筛选条件时，回退 `https://radio.qiaomu.ai/api/stations`；
  3. 离线或冷启动时内置广电官方 HTTPS 精选台单（`china_curated_stations` 央广/北京音乐/交通/CRI 等 + `global_curated_stations` FIP / Radio Paradise / KEXP / NTS / Radio Swiss Jazz / Classic FM / WQXR / BBC 6 Music 等）。
- **本机口味推荐（`TasteProfile`）**：
  - 全部留在本机，零上报；记录喜欢（最多 6 个标签权重 `+1`，范围 `[-6, 8]`）、跳过（最多保留 40 个，标签 `-0.5`）与收听历史（最多 80 条，最近 8 条施加 `-4.0` 惩罚避免重复）；
  - 排序公式：`affinity + 0.12 * log10(max(1, clicks)) + 0.08 * log10(max(1, votes)) + jitter * 1.6 - recent_penalty`。
- **与电视直播管线桥接**：`iptv_radio::render_curated_pack_m3u()` 输出标准 `#EXTM3U`（带 `radio="true"` 与分场景 `group-title`），可直接被 `iptv-providers::m3u::parse_m3u` 解析导入，复用 Zap 全部换台、收藏、AirPlay/Chromecast 投屏与录制能力。

---

## 4. Earshot 实时转写与双语字幕翻译契约（`crates/iptv-captions`）

借鉴并适配 **Earshot（`rjwittams/earshot`，Apache-2.0）** 的本地化语音识别与离线翻译架构：

- **本地 ASR 模型**：
  - 默认：`rjwittams/cohere-transcribe-2-nano-onnx-q4`（Cohere Transcribe 2.0 Nano ONNX Q4，约 290 MB，覆盖 14+ 语种）
  - 高精度可选：`rjwittams/cohere-transcribe-2-onnx-q4`
- **本地神经翻译（MT）**：
  - 使用 Mozilla Firefox Translations / Bergamot（`rjwittams/firefox-translations-models` int8 Marian 模型，单方向约 15–20 MB，CPU 运行不与 GPU 抢 ASR 算力）；
  - 路由策略：`translation_route(from, to)` 在源/目标包含英语时单跳直译，非英语语言对自动经由英语两跳中转（`from -> en -> to`）。
- **实时音频切片与字幕状态机**：
  - 统一输入 `16 kHz` 单声道 `f32` PCM；
  - `LiveAudioWindow` + `SilenceDetector` 实现 Earshot 风格的静音边界提交（默认 `speech_rms_threshold = 0.012`，`commit_silence_sec = 0.75s`，`max_window_sec = 15.0s`）与实时尾窗快照；
  - `split_sentences` 支持中日泰无空格文本（`is_unspaced_text`）与拉丁语系词边界切分，`guess_language` 自动识别 14 种广播常用语言；
  - `LiveCaptionState` 维护滚动双语字幕队列与 `TranslationCache`（已定稿句子仅翻译一次），支持 `Bilingual` / `TranslatedOnly` / `SourceOnly` 三种显示模式，通过 `AsrEngine` 与 `TranslatorEngine` trait 解耦底层推理后端（后续在桌面端接入 `ort` 原生 ONNX Runtime / Apple Speech / Bergamot / 自定义 LLM 翻译预设）。

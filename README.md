<div align="center">

<img src="art/icon/banner.svg" width="760" alt="Zap 闪电台 — 跨平台开源电视直播与全球电台播放器" />

# 闪电台 · Zap

**闪电换台，视听随行。**  
*Live TV, Global Radio & On-Device Live Captions — one zap away.*

**中文** | [English](#english)

<p>
  <a href="https://github.com/joeseesun/zap/releases"><img alt="GitHub Releases" src="https://img.shields.io/github/v/release/joeseesun/zap?label=Releases&style=flat-square&color=111827" /></a>
  <img alt="多端支持" src="https://img.shields.io/badge/Platforms-macOS%20%7C%20Linux%20%7C%20Windows%20%7C%20Android%20TV%20%7C%20iPad%20%7C%20Tizen-0F766E?style=flat-square" />
  <img alt="技术栈" src="https://img.shields.io/badge/Built%20with-Rust%20%2B%20NSH%20%2B%20libmpv-1E293B?style=flat-square" />
  <a href="LICENSE"><img alt="开源协议" src="https://img.shields.io/badge/License-AGPL--3.0--only-475569?style=flat-square" /></a>
</p>

<p>
  <a href="#核心能力速览">核心能力</a> ·
  <a href="#闪电电台与实时双语字幕">电台与字幕翻译</a> ·
  <a href="#多端支持与本地构建">多端与构建</a> ·
  <a href="#与上游开源项目的关系">开源谱系</a> ·
  <a href="#隐私与安全边界">隐私安全</a> ·
  <a href="#english">English</a>
</p>

</div>

---

## 这是什么

**闪电台（Zap）** 是一款**开源、本机优先、单仓多端**的跨平台视听客户端，使用 **Rust + Native Shell (NSH) + libmpv + SQLCipher** 构建，覆盖 **macOS、Linux、Windows、Android TV、Android 手机/平板、iPad 与 Samsung Tizen TV**。

它将三类高频视听需求整合进同一个干净克制的播放器里：

1. **TiviMate 级电视直播与点播体验**：支持 M3U / Xtream Codes / Stalker、XMLTV EPG 节目单、回看、多画面同屏、画中画、Chromecast / AirPlay 投屏与本地直播录制；
2. **原生融合乔木电台（`crates/iptv-radio`）**：内置 7 大场景电台频道（为你推荐 / 专注 / 松弛 / 爵士 / 古典 / 能量 / 世界音乐）、全球 Radio Browser 目录、广电官方中文与全球精选冷启动台单，以及纯本机口味排序；
3. **Earshot 架构实时转写与双语字幕翻译引擎（`crates/iptv-captions`）**：面向外语新闻台、海外播客与国际电台，适配 Earshot 的 Cohere Transcribe 2 ONNX Q4 + Firefox Translations（Bergamot）本机离线转写与英语中转翻译管线。

> Zap 本身不提供任何未授权电视频道或侵权影视内容；电视直播需由你自行导入合法的 IPTV 播放列表或账号，内置电台仅包含开放广播目录（Radio Browser）与广电机构公开 HTTPS 直播流。

---

## 核心能力速览

| 模块 | 你能直接得到什么 |
| --- | --- |
| **多源直播与点播** | 支持 M3U（链接或本地文件）、Xtream Codes、Stalker 门户，多播放列表统一浏览；电影与剧集按分类浏览、检索、续播与自动下一集 |
| **XMLTV 节目单与回看** | 支持明文与 Gzip XMLTV EPG、频道自动匹配、按频道手选节目单、提供商支持的时移回看（Catch-up） |
| **沉浸观看与多路同屏** | 直播画面浮层节目单、侧栏频道列表、桌面/iPad 最多 4 路多画面（Android 2 路）、画中画、多窗口、音轨/字幕/画幅比例调节 |
| **跨设备投屏与同步** | 支持 Chromecast / Google TV 与 AirPlay 投屏及「切回本机播放」；局域网 `_zap-sync._udp` 与二维码免账号同步播放列表、收藏与历史 |
| **独立后台录制与家长控制** | 从播控栏或节目单直接录制当前节目，独立于窗口生命周期；PIN 码保护频道/分组/点播与设置项，支持一次性恢复码 |
| **闪电电台（`iptv-radio`）** | 移植自[乔木电台](https://github.com/joeseesun/qiaomu-radio)：7 大场景频道、Radio Browser 镜像与 `radio.qiaomu.ai` 备用目录、广电中文与全球精选台单、本机口味评分、标准 `#EXTM3U` 无缝桥接 |
| **实时转写与双语字幕（`iptv-captions`）** | 借鉴 [Earshot](https://github.com/rjwittams/earshot)：Cohere Transcribe 2 Nano ONNX Q4 + Mozilla Firefox Translations（Bergamot）模型清单、16 kHz 静音/VAD 切片、14 语种自动识别与双语滚动字幕状态机 |
| **11 语种界面与默认加密** | 内置简体中文、繁体中文、English、日本語、한국어 等 11 种界面语言；桌面/Android/iPad 本地数据与凭据均由 SQLCipher 加密，支持 `.zapbackup` 整库备份（兼容导入旧 `.patinabackup`） |

---

## 闪电电台与实时双语字幕

### 1. `crates/iptv-radio`（闪电电台便携引擎）
- 零平台依赖、通过 `wasm32-unknown-unknown` 编译，全端共享；
- 内置广电官方公开 HTTPS 台单（央广中国之声、经济之声、北京音乐/交通广播、CRI 南海之声、FIP、Radio Paradise、KEXP、NTS、Radio Swiss Jazz、Classic FM、WQXR、BBC Radio 6 Music 等）；
- 通过 `iptv_radio::render_curated_pack_m3u()` 直接导出带 `radio="true"` 与分场景分组的标准 `#EXTM3U`，无缝享受 Zap 的收藏、换台、投屏与录制能力。

### 2. `crates/iptv-captions`（Earshot 实时转写与字幕翻译引擎）
- 零平台依赖、通过 `wasm32-unknown-unknown` 编译；
- 内置 `rjwittams/cohere-transcribe-2-nano-onnx-q4` 与 `rjwittams/firefox-translations-models` 模型目录解析、英语中转两跳路由（如 `ja -> en -> zh`）、16 kHz 静音/VAD 切片、中日泰无空格分句、14 语种自动检测与增量翻译缓存；
- 通过 `AsrEngine` / `TranslatorEngine` trait 解耦推理后端，支持桌面端按需接入本地 ONNX Runtime / Bergamot / Apple Speech 或自定义翻译模型。

详细跨端身份、能力矩阵与演进契约见 [docs/spec/CROSS_PLATFORM.md](docs/spec/CROSS_PLATFORM.md)。

---

## 多端支持与本地构建

### 前置依赖

1. **Rust 工具链**：`rust-toolchain.toml` 锁定的 `1.99.1`（含 `clippy`、`rustfmt`、`wasm32-unknown-unknown`）。
2. **锁定版 NSH 检出**：与 `zap/` 同级放置 `../nsh-patina`，检出 `nsh.rev` 指定提交：
   ```bash
   git clone --filter=blob:none https://github.com/longbridge/nsh.git ../nsh-patina
   git -C ../nsh-patina checkout "$(tr -d '[:space:]' < nsh.rev)"
   ```
3. **macOS 本地运行与打包**：
   ```bash
   # 拉取锁定版 libmpv 运行时、构建自包含 Zap.app 并安装到 /Applications/Zap.app
   chmod +x scripts/install_local.sh
   ./scripts/install_local.sh
   ```

### 常用验证命令

```bash
# 核心便携 crate 单测与 wasm32 检查
cargo test -p iptv-core -p iptv-presentation -p iptv-radio -p iptv-captions
cargo check -p iptv-core -p iptv-presentation -p iptv-radio -p iptv-captions --target wasm32-unknown-unknown

# 应用架构护栏与 11 语种翻译目录检查（macOS 需指向锁定 libmpv）
python3 tools/mpv-runtime-unix/runtime.py fetch --platform macos --destination target/mpv-runtime-macos
LIBRARY_PATH="$PWD/target/mpv-runtime-macos/lib" \
DYLD_FALLBACK_LIBRARY_PATH="$PWD/target/mpv-runtime-macos/lib" \
cargo test -p iptv-app --features test-support --test app -- architecture:: catalog_lint::
```

---

## 与上游开源项目的关系

Zap（闪电台）严格遵守 **GNU AGPLv3（`AGPL-3.0-only`）** 开源协议，完整保留上游 Git 历史、版权声明与开源致谢（详见 [LICENSE](LICENSE) 与 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）：

| 上游 / 灵感来源 | 协议 | 与 Zap 的关系 |
| --- | --- | --- |
| **[Patina IPTV](https://github.com/teng-lin/patina-iptv)** | `AGPL-3.0-only` | Zap 的上游起点。我们保留 `upstream` remote 追踪上游演进，并独立演化为由 **向阳乔木（[@joeseesun](https://github.com/joeseesun)）** 维护的多端品牌 **Zap（闪电台）**（独立 Bundle ID `ai.qiaomu.zap`、原创闪电图标、独立发布渠道 `joeseesun/zap` 与跨端产品规格）。 |
| **[乔木电台 qiaomu-radio](https://github.com/joeseesun/qiaomu-radio)** | `GPL-3.0-or-later` | 将场景电台频道、全球 Radio Browser + `radio.qiaomu.ai` 目录策略、广电中英精选冷启动台单与本机口味推荐模型移植为纯 Rust 便携 crate `crates/iptv-radio`。 |
| **[Earshot](https://github.com/rjwittams/earshot)** | `Apache-2.0` | 借鉴其 Cohere Transcribe 2 ONNX Q4 本地语音识别与 Firefox Translations（Bergamot）离线翻译管线设计，构建便携实时字幕引擎 `crates/iptv-captions`。 |

---

## 隐私与安全边界

- **100% 本机优先，零账号、零遥测**：播放列表、账号凭据、收藏、历史与电台口味权重仅保存在本机（桌面/Android/iPad 经 SQLCipher 加密），不上传云端。
- **HTTPS 默认传输**：电台目录与流媒体严格过滤不安全源；本地字幕转写与翻译模型按需缓存在本机 `<ZapDataDir>/models/earshot/`，音视频流无需上传第三方服务器。
- 完整安全模型见 [docs/security.md](docs/security.md) 与 [SECURITY.md](SECURITY.md)。

---

## 关于向阳乔木

由 **向阳乔木（Joe / 乔向阳）** 持续维护与迭代，把前沿 AI 与跨平台视听/效率工具打磨成真正顺手的日常产品。

- 个人主页：[qiaomu.ai](https://qiaomu.ai)
- 乔木博客：[blog.qiaomu.ai](https://blog.qiaomu.ai)
- 乔木推荐与作品集：[tuijian.qiaomu.ai](https://tuijian.qiaomu.ai/)
- 播客：《Next Token｜词元之外》[nexttoken.tv](https://nexttoken.tv)
- X (Twitter)：[@vista8](https://x.com/vista8)
- GitHub：[@joeseesun](https://github.com/joeseesun)

---

<a id="english"></a>

# English

**Zap (闪电台)** is an open-source, local-first, cross-platform **Live TV (IPTV), Global Radio & On-Device Live Captions** player built in **Rust + Native Shell (NSH) + libmpv + SQLCipher** for **macOS, Linux, Windows, Android TV, Android tablets/phones, iPad, and Samsung Tizen TV**.

### Highlights

- **Full Cross-Platform IPTV Player**: M3U, Xtream Codes, Stalker portals, XMLTV EPG guide, catch-up TV, VOD movies & series, live recording, multiview (up to 4 tiles on desktop/iPad), PiP, Chromecast & AirPlay casting, parental PIN controls, SQLCipher encrypted storage, and LAN/QR device sync (`_zap-sync._udp`).
- **Integrated Global & Chinese Radio (`crates/iptv-radio`)**: Ported from [Qiaomu Radio](https://github.com/joeseesun/qiaomu-radio) — 7 mood channels (*For You, Focus, Unwind, Jazz, Classical, Energy, World*), Radio Browser mirrors + `radio.qiaomu.ai` fallback, broadcaster-owned curated Chinese & global HTTPS cold-start stations, local `TasteProfile` ranking, and `#EXTM3U` export.
- **Earshot-Inspired On-Device Live Captions & Translation (`crates/iptv-captions`)**: Adapts [Earshot](https://github.com/rjwittams/earshot)'s Cohere Transcribe 2 Nano ONNX Q4 + Mozilla Firefox Translations (Bergamot) pipeline — 16 kHz silence/VAD live windowing, 14-language detection, English-pivot MT routing, incremental sentence translation cache, and rolling bilingual caption overlay state.

### Open-Source Genealogy & License

Zap is licensed under **GNU AGPL-3.0-only** ([LICENSE](LICENSE)). It evolved from **[Patina IPTV](https://github.com/teng-lin/patina-iptv)** (`AGPL-3.0-only`), integrates **[Qiaomu Radio](https://github.com/joeseesun/qiaomu-radio)** (`GPL-3.0-or-later`), and adapts live captioning design from **[Earshot](https://github.com/rjwittams/earshot)** (`Apache-2.0`). Full attributions live in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

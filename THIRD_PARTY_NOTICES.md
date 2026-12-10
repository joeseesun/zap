# Third-Party Notices & Open-Source Attribution

Zap（闪电台）is free and open-source software licensed under the **GNU Affero General Public License v3.0 only (`AGPL-3.0-only`)**. See [LICENSE](LICENSE) for the full license text.

This project stands on the shoulders of the following open-source projects and preserves all upstream copyright and license obligations.

---

## 1. Patina IPTV (Upstream Foundation)

- **Repository**: <https://github.com/teng-lin/patina-iptv>
- **License**: GNU Affero General Public License v3.0 only (`AGPL-3.0-only`)
- **Relationship**: Zap began as an independent evolution of Patina IPTV (`teng-lin/patina-iptv`), preserving its complete Git history, `AGPL-3.0-only` license, Rust + NSH multi-platform architecture, SQLCipher encrypted catalog, libmpv player integration, EPG/VOD/recording/casting subsystems, and architectural tests. Zap rebrands the application identity (`Zap` / `ai.qiaomu.zap`), replaces visual artwork with original Zap assets, points release/update channels to `joeseesun/zap`, and extends the workspace with integrated global radio (`iptv-radio`) and live transcription/translation (`iptv-captions`).

## 2. Qiaomu Radio（乔木电台）

- **Repository**: <https://github.com/joeseesun/qiaomu-radio>
- **Author**: 向阳乔木 (Joe / `@joeseesun`)
- **License**: GNU General Public License v3.0 or later (`GPL-3.0-or-later`, compatible with `AGPL-3.0-only` under GPLv3/AGPLv3 §13)
- **Usage**: `crates/iptv-radio` ports Qiaomu Radio's 7 scene/mood channels, Radio Browser + `radio.qiaomu.ai` directory protocol, broadcaster-owned Chinese & Global curated cold-start station list, and local `TasteProfile` ranking algorithm into portable Rust.

## 3. Earshot, Cohere Transcribe & Firefox Translations (Bergamot)

- **Earshot Repository**: <https://github.com/rjwittams/earshot> · <https://huggingface.co/spaces/rjwittams/earshot>
- **License**: Apache License 2.0 (`Apache-2.0`, compatible with `AGPL-3.0-only`)
- **Usage**: `crates/iptv-captions` adapts Earshot's on-device live speech-to-text & incremental translation pipeline design (16 kHz silence/VAD live windowing, sentence boundary splitting, 14-language automatic detection, English-pivot Bergamot translation routing, and HuggingFace model registry manifests for `rjwittams/cohere-transcribe-2-nano-onnx-q4` and `rjwittams/firefox-translations-models`).
- **Mozilla Firefox Translations / Bergamot**: Models published by Mozilla under MPL-2.0 / Creative Commons terms; downloaded on-demand by users at runtime rather than bundled in source control.

## 4. Native Shell (NSH)

- **Repository**: <https://github.com/longbridge/nsh>
- **License**: Apache License 2.0 (`Apache-2.0`)
- **Usage**: Cross-platform native UI shell pinned in `nsh.rev`.

## 5. Bundled Runtime & Libraries

- **libmpv / FFmpeg**: Pinned LGPL-only desktop/iOS runtime fetched via `tools/mpv-runtime-unix` and `tools/mpv-runtime`, carrying full per-component notices and source references inside every packaged artifact (`notices/mpv-runtime/`).
- **SQLCipher / SQLite**: Embedded encrypted database engine (`crates/iptv-store-sqlite`, `crates/iptv-sqlcipher-init`).
- **Fonts**: Bundled OFL fonts documented in `crates/iptv-app/fonts/OFL.txt`.

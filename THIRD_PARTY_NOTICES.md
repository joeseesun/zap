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

## 3. Earshot, Cohere Transcribe, transcribe.cpp & Firefox Translations (Bergamot)

- **Earshot Repository**: <https://github.com/rjwittams/earshot> · <https://huggingface.co/spaces/rjwittams/earshot>
- **License**: Apache License 2.0 (`Apache-2.0`, compatible with `AGPL-3.0-only`)
- **Usage**: `crates/iptv-captions` adapts Earshot's on-device live speech-to-text & incremental translation pipeline design (16 kHz silence/VAD live windowing, sentence boundary splitting, 14-language automatic detection, English-pivot Bergamot translation routing, and HuggingFace model registry manifests).
- **Cohere Transcribe 2.0 Nano**: <https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano> (GGUF quantizations at <https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf>), licensed under `Apache-2.0`. Downloaded on-demand into the user data directory rather than checked into source control.
- **transcribe.cpp & ggml**: <https://github.com/handy-computer/transcribe.cpp>, licensed under the `MIT` License (compatible with `AGPL-3.0-only`). Prebuilt native runtime (`libtranscribe` + `libggml*`) is dynamically loaded by Zap's pure-Rust caption engine and bundled with its full license notices (`notices/transcribe-cpp/`).
- **Mozilla Firefox Translations / Bergamot**: Models published by Mozilla under MPL-2.0 / Creative Commons terms; downloaded on-demand by users at runtime rather than bundled in source control.

## 4. Native Shell (NSH)

- **Repository**: <https://github.com/longbridge/nsh>
- **License**: Apache License 2.0 (`Apache-2.0`)
- **Usage**: Cross-platform native UI shell pinned in `nsh.rev`.

## 5. Bundled Runtime & Libraries

- **libmpv / FFmpeg**: Pinned LGPL-only desktop/iOS runtime fetched via `tools/mpv-runtime-unix` and `tools/mpv-runtime`, carrying full per-component notices and source references inside every packaged artifact (`notices/mpv-runtime/`).
- **Bundled Static FFmpeg CLI**: Pinned self-contained static `ffmpeg` executable fetched via `tools/fetch-ffmpeg.py` (macOS arm64: FFmpeg 9.1 by Martin Riedl; Windows x64: Gyan.dev FFmpeg 6.1.1-essentials via `eugeneware/ffmpeg-static`; Linux x64: John Van Sickle FFmpeg 7.0.2 via `eugeneware/ffmpeg-static`), licensed under `GPL-3.0-or-later` (compatible with `AGPL-3.0-only` under GPLv3/AGPLv3 §13, built without `--enable-nonfree`), invoked solely for live caption 16 kHz PCM extraction and local HLS sync teeing, and shipped with its full notice and upstream source reference (`notices/ffmpeg/NOTICE.txt`). Android TV / tablet builds capture live PCM directly from Media3 (`CaptionAudioTap`) with zero bundled `ffmpeg` executable.
- **SQLCipher / SQLite**: Embedded encrypted database engine (`crates/iptv-store-sqlite`, `crates/iptv-sqlcipher-init`).
- **Fonts**: Bundled OFL fonts documented in `crates/iptv-app/fonts/OFL.txt`.

## 6. Lucide player icons

The primary playback controls use paths from <https://github.com/lucide-icons/lucide>.

ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

Maximize and minimize derive from Feather, under the MIT License.

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

# iptv-radio/
> L2 | Parent: ../../GEMINI.md

Member list
Cargo.toml: portable Rust crate manifest, depends on serde/serde_json/url, wasm32-safe
src/lib.rs: crate entry and public API re-exports for Zap Radio
src/model.rs: RadioMood (7 moods), RadioStation, DirectoryFilter, HistoryEntry, Chinese/English genre and region labels
src/curated.rs: broadcaster-owned HTTPS cold-start stations (Chinese FM + Global curated streams from qiaomu-radio)
src/taste.rs: TasteProfile local recommendation scorer (affinity, popularity, recent penalty, like/skip/play mutations)
src/directory.rs: Radio Browser & radio.qiaomu.ai URL builders, JSON response parsers, deduplication, and music diversity selector
src/discover.rs: iptv-org/api (channels+streams+blocklist preserving UA/Referer), iprd-org/iprd (validation-results.json + country M3U), and Radio Browser unified DiscoverItem catalog & #EXTM3U exporter
src/m3u.rs: standards-compliant #EXTM3U generator for importing Zap Radio channels directly into Zap Live TV/Radio playlists
examples/export_m3u.rs: CLI helper printing the curated Chinese FM + 6 mood channels as #EXTM3U to stdout

[PROTOCOL]: Update this header on change, then check GEMINI.md

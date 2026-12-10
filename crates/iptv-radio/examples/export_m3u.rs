// [INPUT]: depends on `iptv_radio::render_curated_pack_m3u`.
// [OUTPUT]: prints Zap Radio's curated Chinese FM + 6 mood channels as `#EXTM3U` to stdout.
// [POS]: developer & starter playlist generator example for `iptv-radio`.
// [PROTOCOL]: Update this header on change, then check ../GEMINI.md

fn main() {
    print!("{}", iptv_radio::render_curated_pack_m3u());
}

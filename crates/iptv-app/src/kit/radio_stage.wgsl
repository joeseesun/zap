struct Uniforms {
    b0: vec4f,
    b1: vec4f,
    b2: vec4f,
    b3: vec4f,
    b4: vec4f,
    b5: vec4f,
    energy: vec4f,
    accent: vec4f,
    station: vec4f,
    params: vec4f,
}

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;

fn band_at(i: i32) -> f32 {
    let idx = clamp(i, 0, 23);
    let grp = idx / 4;
    let lane = idx - grp * 4;
    var v = uniforms.b0;
    if (grp == 1) { v = uniforms.b1; }
    else if (grp == 2) { v = uniforms.b2; }
    else if (grp == 3) { v = uniforms.b3; }
    else if (grp == 4) { v = uniforms.b4; }
    else if (grp == 5) { v = uniforms.b5; }
    if (lane == 0) { return v.x; }
    if (lane == 1) { return v.y; }
    if (lane == 2) { return v.z; }
    return v.w;
}

// Smooth cubic-Hermite interpolation across all 24 real-time FFT spectrum bands.
fn sample_spectrum(x: f32) -> f32 {
    let fx = clamp(x, 0.0, 1.0) * 23.0;
    let i = i32(floor(fx));
    let f = fract(fx);
    let s = f * f * (3.0 - 2.0 * f);
    let a = band_at(i);
    let b = band_at(i + 1);
    return mix(a, b, s);
}

// Interleaved Gradient Noise micro-dither (eliminates dark gradient banding).
fn ign_dither(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))) - 0.5;
}

// Optical Readability Sanctuary: keeps the right-upper lyrics corridor calm (1.0 outside, ~0.20 inside).
fn sanctuary_attenuation(uv: vec2f, anchor: vec2f) -> f32 {
    if (anchor.x > 0.40) {
        let center_d = length((uv - vec2f(0.50, 0.44)) * vec2f(1.0, 1.35));
        return mix(0.28, 1.0, smoothstep(0.14, 0.34, center_d));
    }
    let lyric_d = length((uv - vec2f(0.68, 0.42)) * vec2f(1.25, 2.05));
    return mix(0.20, 1.0, smoothstep(0.18, 0.44, lyric_d));
}

// Mode 0: Volumetric 5-Layer SiriWave Silk Aurora across full acoustic horizon.
fn render_silk_aurora(
    uv: vec2f,
    t: f32,
    light: f32,
    play: f32,
    accent: vec3f,
    station: vec3f,
    ink: vec3f,
    anchor: vec2f,
) -> vec4f {
    let bass = uniforms.energy.x;
    let mid = uniforms.energy.y;
    let treble = uniforms.energy.z;
    let peak = uniforms.energy.w;

    let base_y = select(0.76, 0.72, anchor.x < 0.40);
    let edge_win = pow(sin(clamp(uv.x, 0.0, 1.0) * PI), 1.65);
    let spec = sample_spectrum(uv.x);
    let amp_scale = mix(0.014, 0.088 + 0.068 * peak, play) * edge_win;
    let motion_t = t * mix(0.35, 1.35, play);

    let w1 = sin(uv.x * 7.5 + motion_t * 1.35) * (0.55 + 0.65 * spec)
           + 0.30 * sin(uv.x * 14.0 - motion_t * 2.10 + bass * 2.0);
    let w2 = sin(uv.x * 5.2 - motion_t * 1.05 + 1.2) * (0.50 + 0.55 * sample_spectrum(1.0 - uv.x))
           + 0.25 * cos(uv.x * 11.2 + motion_t * 1.75);
    let w3 = cos(uv.x * 9.8 + motion_t * 0.88 + 2.4) * (0.45 + 0.50 * mid);
    let w4 = sin(uv.x * 3.8 + motion_t * 0.62 + 0.6) * (0.65 + 0.50 * bass);
    let w5 = cos(uv.x * 13.5 - motion_t * 1.55 + 3.1) * (0.35 + 0.55 * treble);

    let y1 = base_y - w1 * amp_scale;
    let y2 = base_y + 0.016 - w2 * amp_scale * 0.84;
    let y3 = base_y - 0.014 - w3 * amp_scale * 0.72;
    let y4 = base_y + 0.032 - w4 * amp_scale * 0.96;
    let y5 = base_y - 0.026 - w5 * amp_scale * 0.58;

    let d1 = abs(uv.y - y1);
    let d2 = abs(uv.y - y2);
    let d3 = abs(uv.y - y3);
    let d4 = abs(uv.y - y4);
    let d5 = abs(uv.y - y5);

    let core1 = exp(-d1 * 185.0);
    let veil1 = exp(-d1 * 18.0) * 0.32;
    let core2 = exp(-d2 * 155.0) * 0.82;
    let veil2 = exp(-d2 * 14.0) * 0.24;
    let core3 = exp(-d3 * 135.0) * 0.64;
    let veil3 = exp(-d3 * 12.0) * 0.16;
    let core4 = exp(-d4 * 120.0) * 0.45;
    let veil4 = exp(-d4 * 10.0) * 0.18;
    let core5 = exp(-d5 * 195.0) * 0.55;

    let under = smoothstep(y1 + 0.22, y1, uv.y) * smoothstep(y1 - 0.01, y1 + 0.008, uv.y) * edge_win;

    let gold = vec3f(0.98, 0.74, 0.28);
    let c1 = mix(accent, gold, clamp(treble * 0.45 + 0.15 * sin(uv.x * 5.0 + motion_t), 0.0, 0.55));
    let c2 = mix(station, accent, 0.58);
    let c3 = mix(ink, accent, 0.42);
    let c4 = mix(accent, station, 0.52);

    var col = vec3f(0.0);
    let w_main = (core1 + veil1) * edge_win;
    let w_sec = (core2 + veil2) * edge_win;
    let w_ter = (core3 + veil3 + core5) * edge_win;
    let w_base = (core4 + veil4 + under * 0.22) * edge_win;

    col += c1 * w_main;
    col += c2 * w_sec;
    col += c3 * w_ter;
    col += c4 * w_base;
    var alpha = clamp(w_main * 0.92 + w_sec * 0.72 + w_ter * 0.54 + w_base * 0.50, 0.0, 1.0);

    if (light < 0.5) {
        col += vec3f(1.0, 0.96, 0.92) * (core1 * 0.48 + core2 * 0.24) * edge_win;
    } else {
        alpha *= 0.78;
    }

    let safe_col = col / max(alpha, 0.001);
    return vec4f(clamp(safe_col, vec3f(0.0), vec3f(1.0)), alpha);
}

// Mode 1: Vinyl-Anchored 360° Polar Cymatic Sonic Halo + Acoustic Bass Shockwaves.
fn render_sonic_halo(
    uv: vec2f,
    t: f32,
    light: f32,
    play: f32,
    accent: vec3f,
    station: vec3f,
    ink: vec3f,
    anchor: vec2f,
) -> vec4f {
    let aspect = nsh.size.x / max(nsh.size.y, 1.0);
    let p = vec2f((uv.x - anchor.x) * aspect, uv.y - anchor.y);
    let r = length(p);
    let angle = atan2(p.y, p.x);
    let norm_a = fract((angle + PI) / TAU);
    let sym_a = 1.0 - abs(norm_a * 2.0 - 1.0);
    let spec = sample_spectrum(sym_a);

    let bass = uniforms.energy.x;
    let mid = uniforms.energy.y;
    let peak = uniforms.energy.w;
    let mt = t * mix(0.28, 1.25, play);

    let outer_mask = smoothstep(0.11, 0.17, r) * (1.0 - smoothstep(0.55, 0.95, r));

    let h1 = (sin(angle * 4.0 + mt * 1.4) * 0.5 + cos(angle * 7.0 - mt * 1.8) * 0.5) * (0.012 + 0.032 * spec) * play;
    let h2 = (cos(angle * 6.0 - mt * 1.1) * 0.6 + sin(angle * 3.0 + mt * 0.9) * 0.4) * (0.010 + 0.026 * mid) * play;
    let h3 = sin(angle * 10.0 + mt * 2.2) * (0.006 + 0.016 * spec) * play;

    let r1 = 0.205 + bass * 0.036 * play + h1;
    let r2 = 0.275 + mid * 0.044 * play + h2;
    let r3 = 0.355 + peak * 0.052 * play + h3;

    let ring1 = exp(-abs(r - r1) * 145.0) + exp(-abs(r - r1) * 22.0) * 0.24;
    let ring2 = exp(-abs(r - r2) * 120.0) * 0.72 + exp(-abs(r - r2) * 16.0) * 0.18;
    let ring3 = exp(-abs(r - r3) * 105.0) * 0.48 + exp(-abs(r - r3) * 14.0) * 0.12;

    let pulse_a = fract(t * 0.26);
    let pulse_b = fract(t * 0.26 + 0.5);
    let rp_a = 0.17 + pulse_a * 0.62;
    let rp_b = 0.17 + pulse_b * 0.62;
    let sonar_a = exp(-abs(r - rp_a) * 90.0) * (1.0 - pulse_a) * (0.35 + 0.65 * bass) * play;
    let sonar_b = exp(-abs(r - rp_b) * 90.0) * (1.0 - pulse_b) * (0.30 + 0.55 * mid) * play;

    let tick_wave = smoothstep(0.86, 0.98, cos(angle * 72.0));
    let tick_ring = smoothstep(0.010, 0.0, abs(r - 0.184)) * tick_wave * (0.20 + 0.55 * spec);

    var col = accent * (ring1 + sonar_a)
            + mix(station, accent, 0.55) * (ring2 + sonar_b)
            + mix(ink, accent, 0.40) * (ring3 + tick_ring);

    var alpha = clamp((ring1 + ring2 * 0.75 + ring3 * 0.55 + sonar_a * 0.8 + sonar_b * 0.65 + tick_ring) * outer_mask, 0.0, 1.0);
    if (light > 0.5) {
        alpha *= 0.72;
    } else {
        col += vec3f(1.0, 0.96, 0.90) * exp(-abs(r - r1) * 210.0) * 0.45 * outer_mask;
    }

    let safe_col = col / max(alpha, 0.001);
    return vec4f(clamp(safe_col, vec3f(0.0), vec3f(1.0)), alpha);
}

// Mode 2: Braun / Teenage Engineering OP-1 Precision Architectural Dot-Matrix Horizon.
// Fine geometric pitch, smooth Gaussian acoustic contour, vertical luminosity & radius taper,
// floating peak-hold brand dots, and subtle radial glow without harsh blocky cutoffs.
fn render_braun_matrix(
    uv: vec2f,
    t: f32,
    light: f32,
    play: f32,
    accent: vec3f,
    station: vec3f,
    ink: vec3f,
) -> vec4f {
    let spacing = 10.5;
    let pos = uv * nsh.size;
    let cell_id = floor(pos / spacing);
    let cell_uv = (fract(pos / spacing) - 0.5) * spacing;
    let total_cols = max(floor(nsh.size.x / spacing), 1.0);
    let total_rows = max(floor(nsh.size.y / spacing), 1.0);

    let nx = (cell_id.x + 0.5) / total_cols;
    let row_from_bottom = (total_rows - 1.0) - cell_id.y;
    let ny_bottom = (row_from_bottom + 0.5) / total_rows;

    // Gentle acoustic gallery margins (fades smoothly to zero near left & right edges).
    let edge_win = pow(sin(clamp(nx, 0.0, 1.0) * PI), 1.25);

    // Restrict architectural perforation grid cleanly to the lower horizon so upper lyrics stay pure.
    let grid_zone = 1.0 - smoothstep(0.30, 0.44, ny_bottom);
    if (grid_zone < 0.005) {
        return vec4f(0.0);
    }

    // Smooth symmetric + real-time 24-band FFT contour with gentle multi-octave harmonic flow.
    let spec_c = sample_spectrum(nx);
    let spec_l = sample_spectrum(clamp(nx - 0.035, 0.0, 1.0));
    let spec_r = sample_spectrum(clamp(nx + 0.035, 0.0, 1.0));
    let smooth_spec = spec_c * 0.52 + (spec_l + spec_r) * 0.24;

    let mt = t * mix(0.28, 1.45, play);
    let harmonic = 0.022 * sin(nx * 11.0 - mt * 1.4) + 0.014 * cos(nx * 19.0 + mt * 1.1);
    let idle_h = (0.042 + 0.014 * sin(nx * 6.0 + t * 0.7)) * edge_win;
    let live_h = (0.068 + 0.265 * pow(clamp(smooth_spec, 0.0, 1.0), 0.92) + harmonic * play) * edge_win;
    let wave_h = clamp(mix(idle_h, live_h, play), 0.0, 0.38);

    // Floating gravity peak-hold cap hovering 1.5–3.2 rows above the active acoustic contour.
    let peak_boost = (0.024 + 0.036 * uniforms.energy.w + 0.012 * abs(sin(nx * 8.5 - mt * 0.9))) * play;
    let peak_h = clamp(wave_h + peak_boost * edge_win, 0.0, 0.41);

    let dist = length(cell_uv);
    let row_step = 1.0 / max(total_rows, 1.0);

    // Smooth vertical fill (tapers softly at the crest instead of a jagged binary step).
    let fill = 1.0 - smoothstep(wave_h - row_step * 0.65, wave_h + row_step * 0.55, ny_bottom);
    let height_ratio = clamp(ny_bottom / max(wave_h, 0.001), 0.0, 1.0);
    let crest = smoothstep(0.62, 1.0, height_ratio) * fill;

    // Crisp single-row floating peak dot above active energy columns.
    let peak_dot = (1.0 - smoothstep(0.0, row_step * 0.95, abs(ny_bottom - peak_h)))
                 * smoothstep(0.055, 0.11, wave_h)
                 * play;

    // Architectural dot radius progression: whisper micro-dot -> scaled active dot -> crisp peak jewel.
    let active_r = mix(1.65, 2.55, pow(height_ratio, 0.7) * 0.65 + 0.35);
    let radius = mix(1.05, active_r, fill);
    let final_r = max(radius, mix(1.05, 2.70, peak_dot));
    let aa = 1.0 - smoothstep(final_r - 0.55, final_r + 0.45, dist);

    // Subtle soft radial halo around active crest & peak dots in Dark mode only (Vercel Light stays razor crisp).
    let halo = exp(-dist * dist * 0.095) * max(crest * 0.42, peak_dot * 0.68) * (1.0 - light) * grid_zone;

    // Opacity layers: whisper-quiet unlit matrix, graduated ink body, luminous brand crest & peak.
    let unlit_alpha = mix(0.055, 0.045, light) * grid_zone * edge_win * (1.0 - ny_bottom * 1.4);
    let body_alpha = mix(0.24, 0.78, pow(height_ratio, 0.75)) * fill * grid_zone;
    let peak_alpha = 0.95 * peak_dot * grid_zone;

    // Monochrome Braun/Vercel body + brand accent exclusively at crest & floating peak dots.
    let warm_ink = mix(ink, mix(ink, station, 0.25), 0.35);
    let body_col = mix(warm_ink, accent, crest * 0.82);

    var dot_alpha = max(unlit_alpha, max(body_alpha, peak_alpha));
    var dot_col = ink;
    if (fill > 0.04) {
        dot_col = mix(ink, body_col, clamp(fill * 1.15, 0.0, 1.0));
    }
    if (peak_dot > 0.12) {
        dot_col = mix(dot_col, accent, clamp(peak_dot * 1.2, 0.0, 1.0));
    }

    let final_a = clamp(aa * dot_alpha + halo * 0.48, 0.0, 1.0);
    let final_rgb = mix(accent, dot_col, clamp(aa * dot_alpha / max(final_a, 0.001), 0.0, 1.0));
    return vec4f(clamp(final_rgb, vec3f(0.0), vec3f(1.0)), final_a);
}

fn shade(uv: vec2f) -> vec4f {
    let t = nsh.time;
    let accent = uniforms.accent.rgb;
    let play = clamp(uniforms.accent.w, 0.0, 1.0);
    let station = uniforms.station.rgb;
    let mode = i32(round(uniforms.params.x));
    let light = clamp(uniforms.params.y, 0.0, 1.0);
    let anchor = uniforms.params.zw;

    let dark_base = vec3f(0.043, 0.039, 0.051);
    let light_base = vec3f(0.980, 0.980, 0.980);
    let base = mix(dark_base, light_base, light);
    let ink = mix(vec3f(0.95, 0.95, 0.96), vec3f(0.09, 0.09, 0.10), light);

    let aspect = nsh.size.x / max(nsh.size.y, 1.0);
    let d_anchor = length(vec2f((uv.x - anchor.x) * aspect, uv.y - anchor.y));
    let glow_pulse = 1.0 + 0.16 * uniforms.energy.x * play + 0.05 * sin(t * 0.9);
    let aura_primary = exp(-d_anchor * d_anchor * (2.6 / glow_pulse));
    let d_corner = length(vec2f((uv.x - 0.84) * aspect, uv.y - 0.84));
    let aura_secondary = exp(-d_corner * d_corner * 2.8);

    let aura_strength = mix(0.20, 0.055, light);
    var bg = base;
    bg = mix(bg, mix(accent, station, 0.35), aura_primary * aura_strength);
    bg = mix(bg, accent, aura_secondary * aura_strength * 0.45);

    var viz = vec4f(0.0);
    if (mode == 0) {
        viz = render_silk_aurora(uv, t, light, play, accent, station, ink, anchor);
    } else if (mode == 1) {
        viz = render_sonic_halo(uv, t, light, play, accent, station, ink, anchor);
    } else {
        viz = render_braun_matrix(uv, t, light, play, accent, station, ink);
    }

    let sanctuary = sanctuary_attenuation(uv, anchor);
    let final_alpha = clamp(viz.a * sanctuary, 0.0, 0.95);
    var rgb_out = mix(bg, viz.rgb, final_alpha);

    let dither = ign_dither(uv * nsh.size * nsh.scale) * (1.2 / 255.0);
    rgb_out = clamp(rgb_out + vec3f(dither), vec3f(0.0), vec3f(1.0));

    return vec4f(rgb_out, 1.0);
}

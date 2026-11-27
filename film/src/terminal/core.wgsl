// TERMINAL COLLECTIVE's core: the uniforms, the text buffer, the shapes,
// the CRT's picture and the materials. Each scene is its own file,
// scene_NN.wgsl, defining:
//   fn map_NN(p: vec3<f32>) -> vec2<f32>   distance, material id
//   fn look_NN() -> Look                   camera, lights, haze, transitions
//   fn screen_NN(k: i32) -> Screen         where screen k is and what it shows
//   fn decal_NN(p, m) -> vec4<f32>         printing on a surface (colour, coverage)
// and the module defines `art(k, uv, px) -> f32`, the picture of a screen
// whose grid is 200 + k (the film's scenes have none: mod.rs gives them a
// dark one).
// T is the shot's seconds, B its beats, BAR its bars, LEN its length.
// Units are metres; y is up.
//
// Materials (the second component of a map), colours from REFERENCES.md:
//   1 DEC cream   2 DEC dark-brown bezel   3 light keycap (LK201)
//   4 dark keycap (VT100)   5 brushed aluminium   6 black plastic
//   7 desk laminate   8 floor   9 wall   10 canary paper   11 black badge
//   12 IBM pearl white   13 IBM bezel black   14 chrome   15 lit red LED
//   16 Tek hood   17 PET off-white   18 key well black   19 PET red key
//   20 LK201 grey key   21 ADM-3A cover   22 ADM-3A base blue
//   23 ADM-3A key   24 PET cyan key   25 Teletype cream   26 Teletype stand
//   27 Teletype key   28 Model M grey key   29 Model M pearl key
//   30 3278 cream key   31 3278 charcoal key   32 red rocker
//   33 blue toggle   34 Tek bezel   35 lit green LED   36 PET key (light)
//   37 Tek key   38 Model M case   39 printed paper tape
//   40 + k: the glass of screen k (k < 10, so 40..49)
//   52 night sky   53 binders   54 rack panel   55 rust tweed
//   56 lamp bulb   57 painted metal   58 brass   59 smoked plastic   60 books

struct U {
    res: vec2<f32>,
    out: vec2<f32>,
    t: f32,
    len: f32,
    scene: f32,
    bpm: f32,
    // the shot before and after: which transition each end makes
    fx_in: f32,
    fx_out: f32,
    pad0: f32,
    pad1: f32,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> txt: array<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return fullscreen(i);
}

var<private> T: f32;
var<private> B: f32;
var<private> BAR: f32;
var<private> LEN: f32;
// The eye, and how wide a pixel is a metre away (set by the march): what
// fades detail finer than a pixel.
var<private> EYE: vec3<f32>;
var<private> PIX: f32 = 0.001;
// Lights a scene's look() may turn (the dub stage's): the night sky's glow
// and the lamp bulb's. The film leaves them at 1.
var<private> SKY: vec3<f32> = vec3<f32>(1.0);
var<private> BULB: vec3<f32> = vec3<f32>(1.0);

fn clock() {
    T = u.t;
    LEN = u.len;
    B = u.t * u.bpm / 60.0;
    BAR = B / 4.0;
}

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;

// The text buffer's layout (tty.rs).
const FONT_WORDS: u32 = 192u;
const MAX_COLS: u32 = 112u;
const GRID_WORDS: u32 = 4484u;
const NO_CURSOR: u32 = 0xFFFFu;

struct Look {
    eye: vec3<f32>,
    at: vec3<f32>,
    fov: f32,
    roll: f32,
    // depth of field: the distance in focus and how wide the lens is
    focus: f32,
    aperture: f32,
    // the key light (a window, a lamp): direction toward it and colour
    key: vec3<f32>,
    key_col: vec3<f32>,
    // the room's ambient and its haze
    amb: vec3<f32>,
    haze: f32,
    // the main glow: a screen's light filling the room and making rays
    glow_pos: vec3<f32>,
    glow_dir: vec3<f32>,
    glow_col: vec3<f32>,
    exposure: f32,
};

fn look_default(eye: vec3<f32>, at: vec3<f32>) -> Look {
    return Look(eye, at, 0.9, 0.0, length(at - eye), 0.0,
        normalize(vec3<f32>(-0.5, 0.7, 0.3)), vec3<f32>(0.5, 0.6, 0.85) * 0.6,
        vec3<f32>(0.012, 0.014, 0.02), 0.35,
        vec3<f32>(0.0, 0.3, 0.0), vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0), 1.0);
}

// A screen: its centre, outward normal and up, half its width and height
// (of the lit raster), the phosphor's colour, which text grid it shows, how
// curved the glass is, and how bright (0 is a dark tube).
struct Screen {
    c: vec3<f32>,
    n: vec3<f32>,
    up: vec3<f32>,
    half: vec2<f32>,
    phos: vec3<f32>,
    grid: i32,
    curve: f32,
    power: f32,
};

// Phosphors, as light (linear, bright).
const P1: vec3<f32> = vec3<f32>(0.25, 1.0, 0.32);
const P3: vec3<f32> = vec3<f32>(1.0, 0.58, 0.12);
const P4: vec3<f32> = vec3<f32>(0.82, 0.88, 1.0);
const P39: vec3<f32> = vec3<f32>(0.32, 1.0, 0.45);

// ---------- shapes ----------

fn rot2(a: f32) -> mat2x2<f32> { let c = cos(a); let s = sin(a); return mat2x2<f32>(c, s, -s, c); }
fn sd_box(p: vec3<f32>, b: vec3<f32>) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0);
}
fn sd_rbox(p: vec3<f32>, b: vec3<f32>, r: f32) -> f32 { return sd_box(p, b - vec3<f32>(r)) - r; }
fn sd_box2(p: vec2<f32>, b: vec2<f32>) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}
fn sd_sphere(p: vec3<f32>, r: f32) -> f32 { return length(p) - r; }
// A cylinder along y: radius r, half height h.
fn sd_cyl(p: vec3<f32>, r: f32, h: f32) -> f32 {
    let d = abs(vec2<f32>(length(p.xz), p.y)) - vec2<f32>(r, h);
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0)));
}
fn sd_torus(p: vec3<f32>, R: f32, r: f32) -> f32 { return length(vec2<f32>(length(p.xz) - R, p.y)) - r; }
fn sd_capsule(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - r;
}
// A prism along x: the 2D polygon of a side profile (y, z) given as the
// intersection of half planes is too general; profiles here are made of
// boxes cut by planes instead.
fn plane_cut(p: vec3<f32>, n: vec3<f32>, d: f32) -> f32 { return dot(p, normalize(n)) - d; }
// The profile (in yz) extruded along x by half width w, with rounded
// vertical edges r.
fn extrude(p: vec3<f32>, d2: f32, w: f32, r: f32) -> f32 {
    let q = vec2<f32>(d2 + r, abs(p.x) - w + r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}
fn smax(a: f32, b: f32, k: f32) -> f32 { return -smin(-a, -b, k); }
fn U2(d: f32, m: f32) -> vec2<f32> { return vec2<f32>(d, m); }
fn un(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> { return select(b, a, a.x < b.x); }

fn hash(p: vec3<f32>) -> f32 { return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453); }
fn hash1(x: f32) -> f32 { return fract(sin(x * 127.1) * 43758.5453); }
fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash(i), hash(i + vec3<f32>(1.0, 0.0, 0.0)), f.x), mix(hash(i + vec3<f32>(0.0, 1.0, 0.0)), hash(i + vec3<f32>(1.0, 1.0, 0.0)), f.x), f.y);
    let b = mix(mix(hash(i + vec3<f32>(0.0, 0.0, 1.0)), hash(i + vec3<f32>(1.0, 0.0, 1.0)), f.x), mix(hash(i + vec3<f32>(0.0, 1.0, 1.0)), hash(i + vec3<f32>(1.0, 1.0, 1.0)), f.x), f.y);
    return mix(a, b, f.z);
}

// ---------- the text ----------

// Whether dot (x, y) of character `ch` is lit (5 x 9 dots, y down).
fn glyph_dot(ch: u32, x: i32, y: i32) -> f32 {
    if (x < 0 || x > 4 || y < 0 || y > 8 || ch < 32u || ch > 127u) { return 0.0; }
    let bit = u32(y * 5 + x);
    let w = txt[(ch - 32u) * 2u + bit / 32u];
    return f32((w >> (bit % 32u)) & 1u);
}

fn grid_base(g: i32) -> u32 { return FONT_WORDS + u32(clamp(g, 0, 19)) * GRID_WORDS; }
fn grid_size(g: i32) -> vec2<i32> {
    let b = grid_base(g);
    return vec2<i32>(i32(max(txt[b], 1u)), i32(max(txt[b + 1u], 1u)));
}
fn grid_cell(g: i32, col: i32, row: i32) -> u32 {
    let s = grid_size(g);
    if (col < 0 || row < 0 || col >= s.x || row >= s.y) { return 32u; }
    return txt[grid_base(g) + 4u + u32(row) * MAX_COLS + u32(col)];
}

// How lit the text's dot `d` (in dots: 6 a column, 11 a row) of grid g is,
// and how freshly written (0..1, 1 just now). The cursor is a blinking
// block, reverse video inverts its cell.
fn text_dot(g: i32, d: vec2<i32>) -> vec2<f32> {
    let col = d.x / 6;
    let row = d.y / 11;
    let dx = d.x - col * 6;
    let dy = d.y - row * 11;
    let cell = grid_cell(g, col, row);
    let ch = cell & 0xFFu;
    let attr = (cell >> 8u) & 0xFFu;
    var lit = glyph_dot(ch, dx, dy - 1);
    if ((attr & 2u) != 0u) { lit = 1.0 - lit; }
    if ((attr & 4u) != 0u) { lit *= 0.45; }
    let b = grid_base(g);
    let cur = txt[b + 2u];
    if (cur != NO_CURSOR && i32(cur) == col && i32(txt[b + 3u]) == row) {
        // a block cursor, on for the first half of every beat
        if (fract(B) < 0.5) { lit = 1.0 - lit * 0.8; }
    }
    let stamp = f32(cell >> 16u) * 0.01;
    let hot = select(0.0, exp(-max(T - stamp, 0.0) * 6.0), ch > 32u && stamp > 0.0);
    var bold = 1.0;
    if ((attr & 1u) != 0u) { bold = 1.35; }
    return vec2<f32>(lit * bold, hot * lit);
}

// The raster's light at uv (0..1 across the lit area, y down): the text as
// phosphor dots on scan lines, each dot a soft smear along its line.
fn crt_text(g: i32, uv: vec2<f32>) -> f32 {
    let s = grid_size(g);
    let dots = vec2<f32>(f32(s.x * 6), f32(s.y * 11));
    let d = uv * dots;
    let id = vec2<i32>(floor(d));
    let f = fract(d) - 0.5;
    var acc = 0.0;
    var hot = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let l = text_dot(g, id + vec2<i32>(i, j));
            if (l.x <= 0.0) { continue; }
            let o = f - vec2<f32>(f32(i), f32(j));
            // wide along the line, narrow across it: a scan line
            let w = exp(-(o.x * o.x) * 2.2 - (o.y * o.y) * 7.0);
            acc += l.x * w;
            hot += l.y * w;
        }
    }
    return acc * (1.0 + 1.6 * hot);
}

// Big letters for titles: grid g's text drawn as a block at size `cell`
// (uv in cells), no scan lines. Returns the dot's coverage, soft edged.
fn big_text(g: i32, uv: vec2<f32>) -> f32 {
    let d = uv * vec2<f32>(6.0, 11.0);
    let id = vec2<i32>(floor(d));
    let f = fract(d) - 0.5;
    let l = text_dot(g, id).x;
    return l * (1.0 - smoothstep(0.32, 0.5, max(abs(f.x), abs(f.y))));
}

// ---------- the screen ----------

// The light screen k gives off at point p on its glass, seen along rd.
// The glass is curved; the raster is bent to it (barrel) and its corners
// rounded; the tube's own faint glow fills the dark.
fn crt_light(s: Screen, p: vec3<f32>) -> vec3<f32> {
    let rt = normalize(cross(s.up, s.n));
    let q = p - s.c;
    var xy = vec2<f32>(dot(q, rt), dot(q, s.up)) / s.half;
    // barrel: the raster bows out toward the corners
    xy *= 1.0 + s.curve * (xy.yx * xy.yx) * 0.12;
    let uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    let edge = sd_box2(xy, vec2<f32>(0.94, 0.92)) ;
    let mask = 1.0 - smoothstep(-0.04, 0.02, edge);
    // a faint raster: the scan lines lit by the tube's own background
    // a screen a scene draws itself (grid 200 + k: `art`) keeps its scan
    // lines in text slot k's size
    let rows = f32(grid_size(select(s.grid, s.grid - 200, s.grid >= 200)).y * 11);
    // scan lines finer than about two pixels would shimmer: they fade
    let line = 2.0 * s.half.y / rows;
    let fine = smoothstep(1.5, 3.0, line / max(PIX * length(p - EYE), 1e-6));
    let scan = 0.65 + 0.35 * cos(uv.y * rows * TAU) * fine;
    // the margin round the text: the text area is 0.9 of the raster
    let tuv = (uv - 0.05) / 0.9;
    var text = 0.0;
    if (s.grid >= 200) {
        // drawn by the scene (`art`: the slot, uv, and a pixel's size in uv)
        text = art(s.grid - 200, uv, PIX * length(p - EYE) / (2.0 * s.half.y));
    } else if (s.grid == 100) {
        // a storage tube: what has been drawn on it, and its flood
        text = tek_art(uv) + 0.06;
    } else if (all(tuv >= vec2<f32>(0.0)) && all(tuv <= vec2<f32>(1.0))) {
        text = crt_text(s.grid, tuv);
    }
    // a slow hum bar rolling up the picture, and a touch of noise
    let hum = 1.0 + 0.06 * sin(uv.y * 6.0 + T * 3.1);
    let snow = hash(vec3<f32>(floor(uv * 400.0), floor(T * 60.0))) * 0.012;
    let lit = (text * 1.6 + 0.018 * scan + snow) * hum * mask;
    // the glass's own grey where nothing lights it
    return s.phos * lit * s.power;
}

// ---------- materials ----------

struct Mat { albedo: vec3<f32>, metal: f32, rough: f32, glow: vec3<f32>, clear: f32 };

fn plastic(c: vec3<f32>, p: vec3<f32>, rough: f32) -> Mat {
    // a fine molded texture and a little dirt in the low places
    let g = noise3(p * 900.0) * 0.03 + noise3(p * 40.0) * 0.04;
    return Mat(c * (0.96 + g), 0.0, rough, vec3<f32>(0.0), 0.3);
}

fn material_base(m: f32, p: vec3<f32>) -> Mat {
    let id = i32(m + 0.5);
    switch id {
        case 1: { return plastic(vec3<f32>(0.74, 0.69, 0.52), p, 0.5); }
        case 2: { return plastic(vec3<f32>(0.058, 0.045, 0.041), p, 0.45); }
        case 3: { return plastic(vec3<f32>(0.69, 0.67, 0.63), p, 0.42); }
        case 4: { return plastic(vec3<f32>(0.048, 0.042, 0.037), p, 0.38); }
        case 5: {
            let brush = noise3(vec3<f32>(p.x * 6.0, p.y * 900.0, p.z * 900.0)) * 0.06;
            return Mat(vec3<f32>(0.62, 0.62, 0.6) + brush, 1.0, 0.3, vec3<f32>(0.0), 0.0);
        }
        case 6: { return plastic(vec3<f32>(0.02, 0.02, 0.022), p, 0.35); }
        case 7: {
            // a dark wood-grain laminate desk
            let grain = noise3(vec3<f32>(p.x * 3.0, p.y * 3.0, p.z * 60.0)) * 0.5 + noise3(p * vec3<f32>(8.0, 8.0, 200.0)) * 0.2;
            return Mat(vec3<f32>(0.13, 0.075, 0.042) * (0.7 + grain), 0.0, 0.28, vec3<f32>(0.0), 0.6);
        }
        case 8: {
            // vinyl tiles, 30 cm, two tones laid in a check, waxed
            let cell = floor(p.xz / 0.305);
            let chk = abs(cell.x + cell.y) % 2.0;
            let grout = step(0.988, max(fract(p.x / 0.305), fract(p.z / 0.305)));
            let c = mix(vec3<f32>(0.42, 0.4, 0.36), vec3<f32>(0.2, 0.2, 0.19), chk) * (0.88 + noise3(p * 14.0) * 0.2);
            return Mat(c * (1.0 - grout * 0.4), 0.0, 0.3, vec3<f32>(0.0), 0.62);
        }
        // the walls' warm grey paint
        case 9: { return Mat(vec3<f32>(0.3, 0.29, 0.27) * (0.93 + noise3(p * 40.0) * 0.1), 0.0, 0.85, vec3<f32>(0.0), 0.0); }
        // the Teletype's canary paper: smooth and matte
        case 10: { return Mat(vec3<f32>(0.86, 0.79, 0.5) * (0.98 + noise3(p * 30.0) * 0.03), 0.0, 0.95, vec3<f32>(0.0), 0.0); }
        case 11: { return plastic(vec3<f32>(0.008, 0.008, 0.008), p, 0.25); }
        case 12: { return plastic(vec3<f32>(0.69, 0.63, 0.51), p, 0.5); }
        case 13: { return plastic(vec3<f32>(0.017, 0.018, 0.019), p, 0.4); }
        case 14: { return Mat(vec3<f32>(0.95), 1.0, 0.08, vec3<f32>(0.0), 0.0); }
        case 15: { return Mat(vec3<f32>(0.1), 0.0, 0.3, vec3<f32>(0.9, 0.06, 0.02), 0.0); }
        case 16: { return plastic(vec3<f32>(0.67, 0.63, 0.54), p, 0.45); }
        case 17: { return plastic(vec3<f32>(0.78, 0.78, 0.70), p, 0.32); }
        case 18: { return plastic(vec3<f32>(0.011, 0.011, 0.014), p, 0.4); }
        case 19: { return plastic(vec3<f32>(0.43, 0.04, 0.03), p, 0.35); }
        case 20: { return plastic(vec3<f32>(0.33, 0.30, 0.27), p, 0.42); }
        case 21: { return plastic(vec3<f32>(0.58, 0.67, 0.70), p, 0.6); }
        case 22: { return plastic(vec3<f32>(0.05, 0.19, 0.43), p, 0.45); }
        case 23: { return plastic(vec3<f32>(0.018, 0.017, 0.014), p, 0.35); }
        case 24: { return plastic(vec3<f32>(0.05, 0.35, 0.48), p, 0.35); }
        case 25: { return plastic(vec3<f32>(0.81, 0.72, 0.48), p, 0.45); }
        case 26: { return plastic(vec3<f32>(0.37, 0.32, 0.22), p, 0.5); }
        case 27: { return plastic(vec3<f32>(0.2, 0.21, 0.23), p, 0.35); }
        case 28: { return plastic(vec3<f32>(0.40, 0.37, 0.33), p, 0.45); }
        case 29: { return plastic(vec3<f32>(0.79, 0.76, 0.68), p, 0.45); }
        case 30: { return plastic(vec3<f32>(0.84, 0.79, 0.67), p, 0.4); }
        case 31: { return plastic(vec3<f32>(0.042, 0.047, 0.05), p, 0.4); }
        case 32: { return plastic(vec3<f32>(0.43, 0.03, 0.03), p, 0.3); }
        case 33: { return plastic(vec3<f32>(0.03, 0.11, 0.33), p, 0.3); }
        case 34: { return plastic(vec3<f32>(0.024, 0.023, 0.021), p, 0.4); }
        case 35: { return Mat(vec3<f32>(0.1), 0.0, 0.3, vec3<f32>(0.05, 0.7, 0.1), 0.0); }
        case 36: { return plastic(vec3<f32>(0.84, 0.81, 0.70), p, 0.3); }
        case 37: { return plastic(vec3<f32>(0.58, 0.55, 0.47), p, 0.4); }
        case 38: { return plastic(vec3<f32>(0.69, 0.64, 0.57), p, 0.5); }
        case 39: { return Mat(vec3<f32>(0.8, 0.64, 0.2), 0.0, 0.8, vec3<f32>(0.0), 0.0); }
        // the night through the window: deep blue, a faint glow of town low
        case 52: {
            let k = clamp((p.y - 0.25) / 1.2, 0.0, 1.0);
            let sky = mix(vec3<f32>(0.05, 0.07, 0.13), vec3<f32>(0.006, 0.01, 0.03), k);
            return Mat(vec3<f32>(0.0), 0.0, 1.0, sky * 4.0 * SKY, 0.0);
        }
        // binders: each one's colour from its place (DEC orange, blues, white, black)
        case 53: {
            // the shelf's slots (models.wgsl `shelf`): from its middle at x 1.4
            let i = floor((p.x - 1.4) / 0.045) + floor((p.y + 0.15) / 0.38) * 31.0;
            let h = hash1(i * 7.13);
            var c = vec3<f32>(0.62, 0.22, 0.04);
            if (h > 0.35) { c = vec3<f32>(0.05, 0.1, 0.3); }
            if (h > 0.6) { c = vec3<f32>(0.7, 0.68, 0.62); }
            if (h > 0.8) { c = vec3<f32>(0.03, 0.03, 0.035); }
            if (h > 0.92) { c = vec3<f32>(0.35, 0.04, 0.03); }
            return plastic(c, p, 0.5);
        }
        // the minicomputer's front panel: rows of lamps blinking and a row
        // of switches in the panel's magenta and violet
        case 54: {
            let uv = vec2<f32>(p.z, p.y);
            let cell = floor(uv / vec2<f32>(0.022, 0.03));
            let f = fract(uv / vec2<f32>(0.022, 0.03)) - 0.5;
            let row = i32(cell.y) % 8;
            var c = vec3<f32>(0.04, 0.02, 0.06);
            var glow = vec3<f32>(0.0);
            if (row < 4) {
                let on = step(0.5, hash(vec3<f32>(cell, floor(T * 6.0 + hash(vec3<f32>(cell, 1.0)) * 3.0))));
                glow = vec3<f32>(1.6, 0.35, 0.08) * on * (1.0 - smoothstep(0.15, 0.3, length(f)));
            } else if (row < 6) {
                c = select(vec3<f32>(0.4, 0.05, 0.3), vec3<f32>(0.2, 0.05, 0.4), (i32(cell.x) / 3) % 2 == 0);
            }
            return Mat(c, 0.0, 0.4, glow, 0.2);
        }
        // the chair's rust tweed
        case 55: { return Mat(vec3<f32>(0.45, 0.16, 0.06) * (0.85 + noise3(p * 600.0) * 0.3), 0.0, 0.95, vec3<f32>(0.0), 0.0); }
        // the lamp's bulb
        case 56: { return Mat(vec3<f32>(0.9), 0.0, 0.5, vec3<f32>(4.0, 2.9, 1.8) * BULB, 0.0); }
        // painted metal: blinds, brackets
        case 57: { return plastic(vec3<f32>(0.6, 0.58, 0.54), p, 0.4); }
        // books (their colour is the machine's decal)
        case 60: { return plastic(vec3<f32>(0.3, 0.2, 0.15), p, 0.7); }
        // smoked plastic (the Teletype's chad box)
        case 59: { return Mat(vec3<f32>(0.05, 0.045, 0.04), 0.0, 0.1, vec3<f32>(0.0), 0.9); }
        // brass
        case 58: { return Mat(vec3<f32>(0.8, 0.6, 0.3), 1.0, 0.25, vec3<f32>(0.0), 0.0); }
        default: { return plastic(vec3<f32>(0.5), p, 0.5); }
    }
}

// ---------- keyboards ----------
// A keyboard is a text slot (keys.rs): row r's word at quarter-unit column
// q names the key there. Keys stand on y = 0 of the keyboard's deck frame
// (x right from the field's left edge, z toward the front from its back
// edge), `pitch` metres a unit.

// A key unit: the pitch of standard keys, 19.05 mm.
const KU: f32 = 0.01905;

struct Key { idx: i32, colour: i32, c: vec2<f32>, hs: vec2<f32>, row: i32, start: i32, edge: f32 };

fn kb_word(g: i32, row: i32, col: i32) -> u32 {
    return txt[grid_base(g) + 4u + u32(row) * MAX_COLS + u32(clamp(col, 0, 111))];
}

// The key under q (deck frame) of keyboard g; colour 0 when none.
// `edge` is how far q is from leaving the key's cell: a march never
// steps past it, so it never skips a neighbour.
fn kb_key(g: i32, q: vec2<f32>, pitch: f32) -> Key {
    // the key rows' count is kept in the cursor-row word
    let rows = i32(txt[grid_base(g) + 3u]);
    let zu = q.y / pitch;
    var row = -1;
    var z0 = 0.0;
    for (var r = 0; r < 8; r++) {
        if (r >= rows) { break; }
        let zr = f32(kb_word(g, r, 111)) * 0.25;
        if (zu >= zr && zu < zr + 1.0) { row = r; z0 = zr; }
    }
    if (row < 0) { return Key(0, 0, vec2<f32>(0.0), vec2<f32>(0.0), 0, 0, pitch * 0.25); }
    let qc = i32(floor(q.x / pitch * 4.0));
    if (qc < 0 || qc > 110) { return Key(0, 0, vec2<f32>(0.0), vec2<f32>(0.0), row, 0, pitch * 0.25); }
    let w = kb_word(g, row, qc);
    let idx = i32(w & 0xFFu);
    if (idx == 255) {
        let cell = fract(q.x / pitch * 4.0);
        return Key(0, 0, vec2<f32>(0.0), vec2<f32>(0.0), row, 0, min(cell, 1.0 - cell) * pitch * 0.25 + 0.0005);
    }
    let start = f32((w >> 8u) & 0xFFu) * 0.25;
    let width = f32((w >> 16u) & 0xFFu) * 0.25;
    let colour = i32(w >> 24u);
    let c = vec2<f32>((start + width * 0.5) * pitch, (z0 + 0.5) * pitch);
    let hs = vec2<f32>(width * 0.5 * pitch - 0.0009, 0.5 * pitch - 0.0009);
    let inx = min(q.x / pitch - start, start + width - q.x / pitch) * pitch;
    let inz = min(zu - z0, z0 + 1.0 - zu) * pitch;
    return Key(idx, colour, c, hs, row, i32((w >> 8u) & 0xFFu), max(min(inx, inz), 0.0) + 0.0005);
}

// Whether key (row, idx) is down now: a few keys pressed on the
// sixteenths, the way someone types.
fn key_down(row: i32, idx: i32, seed: f32) -> f32 {
    let step = floor(B * 4.0);
    let h = hash(vec3<f32>(f32(row), f32(idx), step + seed));
    let ph = fract(B * 4.0);
    return select(0.0, 1.0 - smoothstep(0.35, 1.0, ph), h < 0.03);
}

// One keycap standing on y = 0: half footprint hs, h tall. Style 0 a
// sculpted cap with a cylindrical dish, 1 a flat chiclet, 2 a round
// Teletype cylinder.
fn keycap(q: vec3<f32>, hs: vec2<f32>, h: f32, style: i32) -> f32 {
    if (style == 2) {
        let r = min(hs.x, hs.y) * 0.82;
        let wide = max(hs.x - hs.y, 0.0);
        let qx = vec3<f32>(max(abs(q.x) - wide, 0.0), q.y - h * 0.5, q.z);
        let cyl = sd_cyl(qx, r - 0.0008, h * 0.5) - 0.0008;
        // the stem under it
        return min(cyl, sd_cyl(vec3<f32>(q.x, q.y + 0.01, q.z), 0.003, 0.012));
    }
    let k = clamp(q.y / h, 0.0, 1.0);
    let draft = select(0.0028, 0.0008, style == 1) * k;
    let d = sd_rbox(q - vec3<f32>(0.0, h * 0.5, 0.0), vec3<f32>(hs.x - draft, h * 0.5, hs.y - draft), select(0.0012, 0.0018, style == 1));
    if (style == 1) { return d; }
    let R = 0.04;
    let cut = length(vec2<f32>(q.y - (h + R - 0.0011), q.z)) - R;
    return max(d, -cut);
}

// The keys of keyboard g in its deck frame: their distance, and their
// colour (0 none, 1 light, 2 dark, 3 red, 4 blue). `wu` x `du` units is
// the field's size (for the bound), `h` a key's height.
fn kb_keys(g: i32, q: vec3<f32>, pitch: f32, wu: f32, du: f32, h: f32, style: i32, seed: f32) -> vec2<f32> {
    let half = vec3<f32>(wu * pitch * 0.5, h * 0.5 + 0.004, du * pitch * 0.5);
    let bound = sd_box(q - vec3<f32>(half.x, h * 0.5, half.z), half);
    if (bound > 0.006) { return vec2<f32>(bound, 0.0); }
    let k = kb_key(g, q.xz, pitch);
    // Among the keys (below their tops) a step never leaves the key's own
    // cell, as the next cell's key is only a gap beyond it; above the tops
    // the key's own distance is safe as it is (every top is that high).
    let above = max(q.y - h, 0.0);
    if (k.colour == 0) { return vec2<f32>(max(k.edge + 0.0009, q.y - h - 0.002), 0.0); }
    let down = key_down(k.row, k.idx, seed) * 0.0035;
    let kq = vec3<f32>(q.x - k.c.x, q.y + down, q.z - k.c.y);
    let d = keycap(kq, k.hs, h, style);
    return vec2<f32>(min(d, k.edge + 0.0009 + above), f32(k.colour));
}

// The legend's ink at q on a key's top (deck frame): the key's text from
// slot g's legend rows, small capitals in the cap's top left.
fn kb_legend(g: i32, q: vec3<f32>, pitch: f32) -> f32 {
    let k = kb_key(g, q.xz, pitch);
    if (k.colour == 0) { return 0.0; }
    let local = q.xz - (k.c - k.hs);
    // the legend's length: its characters up to the first space
    var n = 0;
    for (var i = 0; i < 6; i++) {
        let c = grid_cell(g, k.start + i, 8 + k.row) & 0xFFu;
        if (c <= 32u) { break; }
        n = i + 1;
    }
    if (n == 0) { return 0.0; }
    // letters 0.30 of a unit tall, smaller if that is what fits the cap's
    // top (its width less the margins and the sculpted sides)
    let room = 2.0 * k.hs.x - pitch * 0.34;
    let size = min(pitch * 0.30, room / (f32(n) * 5.0 / 7.0 * 1.2));
    let gl = (local - vec2<f32>(pitch * 0.17, pitch * 0.16)) / vec2<f32>(size * 5.0 / 7.0 * 1.2, size);
    if (gl.y < 0.0 || gl.y >= 1.0 || gl.x < 0.0) { return 0.0; }
    let ci = i32(floor(gl.x));
    if (ci >= n) { return 0.0; }
    let ch = grid_cell(g, k.start + ci, 8 + k.row) & 0xFFu;
    let f = fract(gl.x);
    let d = vec2<i32>(floor(vec2<f32>(f * 6.0, gl.y * 7.0)));
    return glyph_dot(ch, d.x, d.y);
}

// The machines, each in its own frame: the origin at the middle of its
// footprint (y = 0 what it stands on), its front toward +z, x to its
// right, metres. Sizes, shapes and colours are REFERENCES.md's. Each takes
// its glass's material (40 + its screen) and says where its screen is
// (`*_screen`). A scene places them with `local(p, pos, yaw)` and their
// screens with `placed(s, pos, yaw)`. Text on badges comes from grid 18
// (text.rs `PLATES`).

fn local(p: vec3<f32>, pos: vec3<f32>, yaw: f32) -> vec3<f32> {
    let q = p - pos;
    let r = rot2(-yaw) * q.xz;
    return vec3<f32>(r.x, q.y, r.y);
}

fn turn(v: vec3<f32>, yaw: f32) -> vec3<f32> {
    let r = rot2(yaw) * v.xz;
    return vec3<f32>(r.x, v.y, r.y);
}

fn placed(s: Screen, pos: vec3<f32>, yaw: f32) -> Screen {
    var o = s;
    o.c = pos + turn(s.c, yaw);
    o.n = turn(s.n, yaw);
    o.up = turn(s.up, yaw);
    return o;
}

// p turned about the x axis by a (y toward z).
fn tilt_x(p: vec3<f32>, a: f32) -> vec3<f32> {
    let r = rot2(a) * p.yz;
    return vec3<f32>(p.x, r.x, r.y);
}

// A screen facing +z at c in a frame tilted back by `tilt` about x.
fn screen_at(c: vec3<f32>, tilt: f32, half: vec2<f32>, phos: vec3<f32>, g: i32, curve: f32, power: f32) -> Screen {
    let n = vec3<f32>(0.0, sin(tilt), cos(tilt));
    let up = vec3<f32>(0.0, cos(tilt), -sin(tilt));
    return Screen(c, n, up, half, phos, g, curve, power);
}

// The glass of a CRT: a sphere's cap in a rounded rectangle (half size hs,
// corner r) facing +z, its middle `bulge` proud of z = 0.
fn crt_glass(q: vec3<f32>, hs: vec2<f32>, r: f32, bulge: f32) -> f32 {
    let R = dot(hs, hs) / (2.0 * bulge);
    let cap = length(q - vec3<f32>(0.0, 0.0, bulge - R)) - R;
    let rect = sd_box2(q.xy, hs - vec2<f32>(r)) - r;
    return max(cap, max(rect, -q.z - 0.05));
}

// A tunnel into a front face (z = 0 the face, going to -depth): a rounded
// rectangle whose walls slope in by `draft`.
fn tunnel(q: vec3<f32>, hs: vec2<f32>, r: f32, depth: f32, draft: f32) -> f32 {
    let k = clamp(-q.z / depth, 0.0, 1.0);
    let rect = sd_box2(q.xy, hs - vec2<f32>(r + draft * k)) - r;
    return max(rect, abs(q.z + depth * 0.5 - 0.01) - depth * 0.5 - 0.01);
}

// A polygon's signed distance (up to six corners, repeats allowed).
fn sd_poly6(p: vec2<f32>, v0: array<vec2<f32>, 6>) -> f32 {
    var v = v0;
    var d = dot(p - v[0], p - v[0]);
    var s = 1.0;
    var j = 5;
    for (var i = 0; i < 6; i++) {
        let e = v[j] - v[i];
        let w = p - v[i];
        let b = w - e * clamp(dot(w, e) / max(dot(e, e), 1e-9), 0.0, 1.0);
        d = min(d, dot(b, b));
        let c = vec3<bool>((p.y >= v[i].y), (p.y < v[j].y), (e.x * w.y > e.y * w.x));
        if (all(c) || all(!c)) { s = -s; }
        j = i;
    }
    return s * sqrt(d);
}

// A side profile (z, y) extruded across x (half width w), every edge
// rounded by r.
fn body(p: vec3<f32>, prof: f32, w: f32, r: f32) -> f32 {
    let q = vec2<f32>(prof + r, abs(p.x) - w + r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

// The DEC logo at a plate's uv (0..1 across, y down): seven dark boxes,
// a light lower-case letter in each. Returns (in a box, letter's ink).
fn dec_logo(uv: vec2<f32>) -> vec2<f32> {
    let bx = uv.x * 7.0;
    let i = floor(bx);
    let f = vec2<f32>(fract(bx), uv.y);
    if (i < 0.0 || i > 6.0 || uv.y < 0.0 || uv.y > 1.0) { return vec2<f32>(0.0); }
    let inbox = step(0.08, f.x) * step(f.x, 0.92) * step(0.04, f.y) * step(f.y, 0.96);
    var ch = 100u;
    switch i32(i) {
        case 0: { ch = 100u; }
        case 1: { ch = 105u; }
        case 2: { ch = 103u; }
        case 3: { ch = 105u; }
        case 4: { ch = 116u; }
        case 5: { ch = 97u; }
        default: { ch = 108u; }
    }
    let d = vec2<i32>(floor(vec2<f32>((f.x - 0.15) / 0.7 * 5.0, (f.y - 0.05) / 0.9 * 9.0)));
    return vec2<f32>(inbox, glyph_dot(ch, d.x, d.y));
}

// A line of text from a grid row: coverage at uv (0..1 across `n`
// characters, y down), for badges and nameplates.
fn plate_text(g: i32, row: i32, n: i32, uv: vec2<f32>) -> f32 {
    if (any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return 0.0; }
    let x = uv.x * f32(n);
    let ci = i32(floor(x));
    let ch = grid_cell(g, ci, row) & 0xFFu;
    let d = vec2<i32>(floor(vec2<f32>(fract(x) * 6.0, uv.y * 9.0)));
    return glyph_dot(ch, d.x, d.y);
}

// ---------- DEC VT100 (1978) ----------
// Monitor 45.7 x 36.8 x 36.2 cm: an upright box with a vertical front. The
// left 70% of the front is a dark-brown bezel panel, wrapping back over
// the top as a band, with the 12" white (P4) tube deep in a tunnel; the
// right 30% is cream with the badge. A cream band under the screen, and
// under that the undercut the keyboard's back slides into.

const VT100_SCR: vec3<f32> = vec3<f32>(-0.069, 0.25, 0.181);

fn vt100_screen(g: i32, power: f32) -> Screen {
    return screen_at(VT100_SCR - vec3<f32>(0.0, 0.0, 0.043), 0.0, vec2<f32>(0.104, 0.067), P4, g, 1.0, power);
}

fn vt100(p: vec3<f32>, glass: f32) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.185, 0.0), vec3<f32>(0.235, 0.19, 0.19));
    if (bound > 0.02) { return U2(bound, 1.0); }
    let prof = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.181, 0.0), vec2<f32>(0.181, 0.368), vec2<f32>(-0.09, 0.368),
        vec2<f32>(-0.181, 0.33), vec2<f32>(-0.181, 0.0), vec2<f32>(-0.181, 0.0)));
    var d = body(p, prof, 0.2286, 0.012);
    // the undercut at the bottom of the front
    d = smax(d, -sd_box(p - vec3<f32>(0.0, 0.0, 0.181), vec3<f32>(0.215, 0.068, 0.058)), 0.004);
    // the tunnel to the tube
    let sq = p - VT100_SCR;
    d = smax(d, -tunnel(sq, vec2<f32>(0.128, 0.097), 0.032, 0.05, 0.016), 0.006);
    // the seams where the bezel panel meets the cream
    let seam_v = sd_box(p - vec3<f32>(0.091, 0.25, 0.181), vec3<f32>(0.0012, 0.118, 0.004));
    let seam_h = sd_box(p - vec3<f32>(-0.07, 0.13, 0.181), vec3<f32>(0.161, 0.0012, 0.004));
    let seam_t = sd_box(p - vec3<f32>(-0.07, 0.368, 0.09), vec3<f32>(0.161, 0.004, 0.0012));
    d = max(d, -min(min(seam_v, seam_h), seam_t));
    // vents: slots across the back
    let vz = p - vec3<f32>(0.0, 0.2, -0.181);
    let slot = sd_box(vec3<f32>(vz.x, (fract(vz.y / 0.014) - 0.5) * 0.014, vz.z), vec3<f32>(0.15, 0.0025, 0.01));
    d = max(d, -max(slot, abs(vz.y) - 0.1));
    let dark = p.x < 0.091 && p.y > 0.13 && p.z > 0.09;
    var res = U2(d, select(1.0, 2.0, dark));
    res = un(res, U2(crt_glass(sq - vec3<f32>(0.0, 0.0, -0.05), vec2<f32>(0.112, 0.083), 0.022, 0.008), glass));
    // the badge: a black plate on the cream
    res = un(res, U2(sd_rbox(p - vec3<f32>(0.16, 0.29, 0.182), vec3<f32>(0.056, 0.0105, 0.0022), 0.0012), 11.0));
    // feet
    res = un(res, U2(sd_cyl(vec3<f32>(abs(p.x) - 0.19, p.y - 0.003, abs(p.z) - 0.15), 0.014, 0.004), 6.0));
    return res;
}

fn vt100_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 11.0) < 0.5 && p.z > 0.183) {
        let uv = vec2<f32>((p.x - 0.104) / 0.112, (0.3005 - p.y) / 0.021);
        // "digital" in the left half, "VT100" in orange-red at the right
        let logo = dec_logo(vec2<f32>(uv.x / 0.52, (uv.y - 0.2) / 0.6));
        if (uv.x < 0.53) {
            let c = mix(vec3<f32>(0.03, 0.03, 0.035), vec3<f32>(0.7, 0.68, 0.6), logo.y * logo.x);
            return vec4<f32>(c, logo.x);
        }
        let t = plate_text(18, 0, 5, vec2<f32>((uv.x - 0.6) / 0.36, (uv.y - 0.22) / 0.56));
        return vec4<f32>(vec3<f32>(0.64, 0.06, 0.02), t);
    }
    return vec4<f32>(0.0);
}

// The VT100 keyboard: a cream wedge 45.7 x 20.3 cm, 2.6 cm at the front
// lip and 6.2 at the back, its top one dark plate with the keys standing
// in it; every cap dark with cream legends. The lamps' strip in the top
// row: ON LINE lit.
fn vt100_kb_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.1977, 0.0565, -0.078), -0.1259);
}

fn vt100_kb(p: vec3<f32>) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.04, 0.0), vec3<f32>(0.235, 0.05, 0.11));
    if (bound > 0.02) { return U2(bound, 1.0); }
    let prof = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.1016, 0.0), vec2<f32>(0.1016, 0.026), vec2<f32>(0.09, 0.038),
        vec2<f32>(-0.1016, 0.062), vec2<f32>(-0.1016, 0.0), vec2<f32>(-0.1016, 0.0)));
    var d = body(p, prof, 0.2286, 0.006);
    let q = vt100_kb_deck(p);
    // the plate, sunk 4 mm into the top
    d = max(d, -sd_box(q - vec3<f32>(0.1977, 0.0, 0.08), vec3<f32>(0.214, 0.004, 0.086)));
    var res = U2(d, 1.0);
    res = un(res, U2(sd_box(q - vec3<f32>(0.1977, -0.0045, 0.08), vec3<f32>(0.214, 0.0015, 0.086)), 6.0));
    let k = kb_keys(10, q - vec3<f32>(0.0, -0.003, 0.0), KU, 21.0, 6.0, 0.0115, 0, 0.0);
    if (k.y > 0.5) { res = un(res, U2(k.x, 4.0)); } else { res.x = min(res.x, k.x); }
    // the lamps' window between SET-UP and the arrows, and its seven lamps
    res = un(res, U2(sd_box(q - vec3<f32>(6.1 * KU, 0.001, 0.5 * KU), vec3<f32>(4.6 * KU, 0.0025, 0.32 * KU)), 6.0));
    let li = clamp(round((q.x - 2.4 * KU) / (1.15 * KU)), 0.0, 6.0);
    let lamp = sd_sphere(q - vec3<f32>(2.4 * KU + li * 1.15 * KU, 0.0035, 0.42 * KU), 0.0018);
    res = un(res, U2(lamp, select(6.0, 15.0, li < 0.5)));
    return res;
}

fn vt100_kb_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 4.0) < 0.5) {
        let q = vt100_kb_deck(p) - vec3<f32>(0.0, -0.003, 0.0);
        return vec4<f32>(0.78, 0.74, 0.6, kb_legend(10, q, KU));
    }
    return vec4<f32>(0.0);
}

// The keyboard's place in front of a VT100 at the origin: its back edge
// tucked 2 cm into the undercut, its keys clear of the front.
const VT100_KB_AT: vec3<f32> = vec3<f32>(0.0, 0.0, 0.2626);

// ---------- DEC VT220 (1983) with the LK201 ----------
// Monitor 33.3 x 28.3 x 38.7 cm: a cream rounded-square bezel 3 cm thick
// on a body tapering back to the tube's neck, tilted up 15 degrees on its
// base. Amber here (DEC offered white, green or amber).

const VT220_TILT: f32 = 0.26;
const VT220_PIVOT: vec3<f32> = vec3<f32>(0.0, 0.05, 0.0);

fn vt220_frame(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - VT220_PIVOT, VT220_TILT) - vec3<f32>(0.0, 0.15, 0.0);
}

fn vt220_screen(g: i32, power: f32) -> Screen {
    let c = VT220_PIVOT + tilt_x(vec3<f32>(0.0, 0.155, 0.17), -VT220_TILT);
    return screen_at(c, VT220_TILT, vec2<f32>(0.106, 0.08), P3, g, 1.0, power);
}

fn vt220(p: vec3<f32>, glass: f32) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.2, -0.02), vec3<f32>(0.2, 0.22, 0.24));
    if (bound > 0.02) { return U2(bound, 1.0); }
    // the base it swivels on
    var res = U2(sd_rbox(p - vec3<f32>(0.0, 0.015, -0.02), vec3<f32>(0.13, 0.015, 0.15), 0.01), 1.0);
    // the tilt-swivel neck: from the base up into the monitor's underside
    res = un(res, U2(sd_rbox(p - vec3<f32>(0.0, 0.09, -0.02), vec3<f32>(0.07, 0.065, 0.09), 0.012), 1.0));
    res = un(res, U2(sd_cyl(p - vec3<f32>(0.0, 0.038, -0.02), 0.085, 0.008), 6.0));
    let q = vt220_frame(p);
    // the bezel: a rounded square frame
    let bez = sd_rbox(q - vec3<f32>(0.0, 0.0, 0.175), vec3<f32>(0.1665, 0.1415, 0.016), 0.03);
    // the body behind it, tapering to the neck
    let k = clamp((0.16 - q.z) / 0.35, 0.0, 1.0);
    let hs = mix(vec2<f32>(0.158, 0.133), vec2<f32>(0.075, 0.07), k);
    let back = max(sd_box2(q.xy, hs - vec2<f32>(0.02)) - 0.02, abs(q.z + 0.02) - 0.18) * 0.8;
    var d = smin(bez, back, 0.01);
    let tq = q - vec3<f32>(0.0, 0.005, 0.191);
    d = smax(d, -tunnel(tq, vec2<f32>(0.132, 0.106), 0.022, 0.03, 0.012), 0.004);
    res = un(res, U2(d, 1.0));
    res = un(res, U2(crt_glass(tq - vec3<f32>(0.0, 0.0, -0.028), vec2<f32>(0.118, 0.092), 0.02, 0.009), glass));
    // the badge plate lower left, the power lamp lower right
    res = un(res, U2(sd_rbox(q - vec3<f32>(-0.1, -0.124, 0.191), vec3<f32>(0.04, 0.0075, 0.002), 0.001), 5.0));
    res = un(res, U2(sd_sphere(q - vec3<f32>(0.14, -0.124, 0.19), 0.0025), 35.0));
    return res;
}

fn vt220_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 5.0) < 0.5) {
        let q = vt220_frame(p);
        let uv = vec2<f32>((q.x + 0.14) / 0.08, (-0.1165 - q.y) / 0.015);
        let logo = dec_logo(vec2<f32>(uv.x / 0.6, (uv.y - 0.15) / 0.7));
        let t = plate_text(18, 1, 5, vec2<f32>((uv.x - 0.64) / 0.34, (uv.y - 0.2) / 0.6));
        let c = mix(vec3<f32>(0.04), vec3<f32>(0.75), logo.y * logo.x);
        return vec4<f32>(select(vec3<f32>(0.05), c, uv.x < 0.6), max(logo.x * 0.9, t));
    }
    return vec4<f32>(0.0);
}

// The LK201: 53.3 x 17.1 cm, very low, cream; light keys and grey
// function keys sunk in the deck.
fn lk201_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.219, 0.029, -0.064), -0.06);
}

fn lk201(p: vec3<f32>) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.025, 0.0), vec3<f32>(0.27, 0.03, 0.09));
    if (bound > 0.02) { return U2(bound, 1.0); }
    let prof = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.0855, 0.0), vec2<f32>(0.0855, 0.018), vec2<f32>(0.075, 0.022),
        vec2<f32>(-0.0855, 0.032), vec2<f32>(-0.0855, 0.0), vec2<f32>(-0.0855, 0.0)));
    var d = body(p, prof, 0.2665, 0.005);
    let q = lk201_deck(p);
    d = max(d, -sd_box(q - vec3<f32>(0.219, -0.002, 0.062), vec3<f32>(0.222, 0.006, 0.066)));
    var res = U2(d, 1.0);
    res = un(res, U2(sd_box(q - vec3<f32>(0.219, -0.0075, 0.062), vec3<f32>(0.222, 0.001, 0.066)), 6.0));
    let k = kb_keys(11, q - vec3<f32>(0.0, -0.007, 0.0), KU, 23.0, 6.5, 0.009, 0, 1.0);
    if (k.y > 0.5) { res = un(res, U2(k.x, select(3.0, 20.0, k.y > 1.5))); } else { res.x = min(res.x, k.x); }
    return res;
}

fn lk201_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 3.0) < 0.5 || abs(m - 20.0) < 0.5) {
        let q = lk201_deck(p) - vec3<f32>(0.0, -0.007, 0.0);
        return vec4<f32>(0.04, 0.035, 0.03, kb_legend(11, q, KU) * 0.9);
    }
    return vec4<f32>(0.0);
}

// ---------- Lear Siegler ADM-3A (1976) ----------
// 39.6 x 34.3 x 48.3 cm: a clamshell cover (pale blue-white) on a blue base
// pan. A low keyboard deck at the front sweeps up through a big concave
// fillet into the screen face leaning back 12 degrees; the top runs back
// and falls in a quarter-round hump to the low rear.

const ADM_LEAN: f32 = 0.21;
const ADM_SCR: vec3<f32> = vec3<f32>(0.0, 0.232, 0.034);

fn adm3a_screen(g: i32, power: f32) -> Screen {
    return screen_at(ADM_SCR, ADM_LEAN, vec2<f32>(0.1, 0.074), P4, g, 1.0, power);
}

fn adm_kb_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.14, 0.112, 0.085), -0.147);
}

fn adm3a(p: vec3<f32>, glass: f32) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.172, 0.0), vec3<f32>(0.205, 0.178, 0.25));
    if (bound > 0.02) { return U2(bound, 21.0); }
    let pz = p.zy;
    // the deck: 9 cm high at the front, rising gently back
    let deck = sd_poly6(pz, array<vec2<f32>, 6>(
        vec2<f32>(0.2415, 0.05), vec2<f32>(0.2415, 0.088), vec2<f32>(0.04, 0.118),
        vec2<f32>(0.0, 0.118), vec2<f32>(0.0, 0.05), vec2<f32>(0.0, 0.05)));
    // the hood: the leaning face, the top, the hump down to the back
    let face = vec2<f32>(cos(ADM_LEAN), sin(ADM_LEAN));
    var hood = max(sd_box2(pz - vec2<f32>(-0.09, 0.1965), vec2<f32>(0.1515, 0.1465)), dot(pz - vec2<f32>(0.07, 0.12), face));
    let hump = length((pz - vec2<f32>(0.0, 0.1)) / vec2<f32>(0.2415, 0.243)) - 1.0;
    hood = smax(hood, select(-1.0, hump * 0.2, pz.x < 0.0), 0.02);
    let prof = smin(deck, hood, 0.07);
    var d = body(p, prof, 0.198, 0.01);
    // the screen's opening, almost flush, a small chamfer
    let sq = tilt_x(p - ADM_SCR, ADM_LEAN);
    d = smax(d, -tunnel(sq - vec3<f32>(0.0, 0.0, 0.006), vec2<f32>(0.118, 0.09), 0.018, 0.02, 0.006), 0.003);
    // the keyboard's well in the deck
    let kq = adm_kb_deck(p);
    d = max(d, -sd_box(kq - vec3<f32>(0.147, -0.002, 0.048), vec3<f32>(0.152, 0.008, 0.05)));
    var res = U2(d, 21.0);
    // the base pan: a blue band all round, inset
    res = un(res, U2(sd_rbox(p - vec3<f32>(0.0, 0.025, 0.0), vec3<f32>(0.192, 0.025, 0.236), 0.006), 22.0));
    res = un(res, U2(crt_glass(sq - vec3<f32>(0.0, 0.0, -0.006), vec2<f32>(0.112, 0.085), 0.016, 0.008), glass));
    res = un(res, U2(sd_box(kq - vec3<f32>(0.147, -0.009, 0.048), vec3<f32>(0.152, 0.001, 0.05)), 18.0));
    let k = kb_keys(13, kq - vec3<f32>(0.0, -0.009, 0.0), KU, 15.25, 5.0, 0.011, 0, 2.0);
    if (k.y > 0.5) { res = un(res, U2(k.x, 23.0)); } else { res.x = min(res.x, k.x); }
    // the nameplate front left, the contrast knob over the keys' right end
    res = un(res, U2(sd_rbox(adm_plate(p), vec3<f32>(0.019, 0.003, 0.05), 0.002), 11.0));
    res = un(res, U2(sd_cyl(tilt_x(p - vec3<f32>(0.17, 0.118, 0.06), -0.147), 0.009, 0.008), 6.0));
    return res;
}

fn adm_plate(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.172, 0.1, 0.16), -0.147);
}

fn adm3a_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 23.0) < 0.5) {
        let kq = adm_kb_deck(p) - vec3<f32>(0.0, -0.009, 0.0);
        return vec4<f32>(0.85, 0.85, 0.82, kb_legend(13, kq, KU));
    }
    if (abs(m - 11.0) < 0.5) {
        // the nameplate: LSI and ADM in blue on pale
        let q = adm_plate(p);
        let uv = vec2<f32>((q.x + 0.017) / 0.034, (q.z + 0.045) / 0.09);
        let t = plate_text(18, 2, 3, vec2<f32>(uv.x, (uv.y - 0.12) * 4.0)) + plate_text(18, 3, 3, vec2<f32>(uv.x, (uv.y - 0.5) * 4.0));
        return vec4<f32>(mix(vec3<f32>(0.78, 0.84, 0.86), vec3<f32>(0.03, 0.1, 0.27), clamp(t, 0.0, 1.0)), 1.0);
    }
    return vec4<f32>(0.0);
}

// ---------- IBM 3278 (1977) ----------
// The display head, 40.6 x 28.3 x 53.3 cm: a thin pearl rim round a black
// bezel panel, IBM at its top, the green tube 2.5 cm deep in it, the red
// rocker at the screen's left, blue toggles at its right. Here it stands
// not on its plinth but on a low wooden box of books. Its beam-spring
// keyboard 47 x 24.8 cm, 25 cm in front.

const IBM_FACE: vec3<f32> = vec3<f32>(0.0, 0.3415, 0.262);

fn ibm3278_screen(g: i32, power: f32) -> Screen {
    return screen_at(IBM_FACE + vec3<f32>(0.0, 0.0, -0.016), 0.03, vec2<f32>(0.128, 0.088), P39, g, 0.7, power);
}

fn ibm3278(p: vec3<f32>, glass: f32) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.245, 0.0), vec3<f32>(0.21, 0.25, 0.275));
    if (bound > 0.02) { return U2(bound, 12.0); }
    var res = book_box(p);
    let prof = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.2665, 0.2), vec2<f32>(0.2585, 0.483), vec2<f32>(-0.05, 0.483),
        vec2<f32>(-0.2665, 0.33), vec2<f32>(-0.2665, 0.2), vec2<f32>(-0.2665, 0.2)));
    var d = body(p, prof, 0.203, 0.012);
    // the black panel, raised a little inside the rim
    let fq = tilt_x(p - IBM_FACE, 0.03);
    let panel = max(sd_box2(fq.xy, vec2<f32>(0.148, 0.086)) - 0.04, abs(fq.z) - 0.003);
    let sq = fq - vec3<f32>(0.0, 0.0, 0.003);
    let hole = tunnel(sq, vec2<f32>(0.142, 0.098), 0.022, 0.028, 0.008);
    d = smax(d, -hole, 0.003);
    res = un(res, U2(d, 12.0));
    res = un(res, U2(max(panel, -hole), 13.0));
    res = un(res, U2(crt_glass(sq - vec3<f32>(0.0, 0.0, -0.026), vec2<f32>(0.134, 0.092), 0.018, 0.007), glass));
    // the red rocker left of the glass, two blue toggles and a knob right
    res = un(res, U2(sd_rbox(fq - vec3<f32>(-0.168, 0.0, 0.006), vec3<f32>(0.007, 0.016, 0.006), 0.002), 32.0));
    let tx = fq - vec3<f32>(0.168, 0.0, 0.004);
    let tog = sd_capsule(vec3<f32>(tx.x, abs(tx.y) - 0.022, tx.z), vec3<f32>(0.0), vec3<f32>(0.0, 0.004, 0.01), 0.0028);
    res = un(res, U2(tog, 33.0));
    res = un(res, U2(sd_cyl(tilt_x(tx - vec3<f32>(0.0, -0.06, 0.0), 1.5708), 0.009, 0.008), 6.0));
    return res;
}

// The low wooden box the 3278 stands on, open at the front, books
// standing in it with their spines out.
const BOOK_W: f32 = 0.034;

fn book_box(p: vec3<f32>) -> vec2<f32> {
    let q = p - vec3<f32>(0.0, 0.1, -0.04);
    let bound = sd_box(q, vec3<f32>(0.205, 0.105, 0.225));
    if (bound > 0.03) { return U2(bound, 7.0); }
    var box = sd_rbox(q, vec3<f32>(0.2, 0.1, 0.22), 0.004);
    box = max(box, -sd_box(q - vec3<f32>(0.0, 0.0, 0.03), vec3<f32>(0.188, 0.088, 0.21)));
    var res = U2(box, 7.0);
    // the books: a slot each, looking at its neighbours so no step skips one
    let i0 = floor(q.x / BOOK_W);
    for (var k = -1; k <= 1; k++) {
        let i = i0 + f32(k);
        if (i < -5.0 || i > 4.0 || hash1(i * 7.7 + 2.0) < 0.1) { continue; }
        let h = 0.13 + hash1(i * 3.1) * 0.04;
        let w = BOOK_W * (0.42 + hash1(i * 1.3) * 0.06);
        let c = vec3<f32>((i + 0.5) * BOOK_W, -0.088 + h * 0.5, 0.02);
        res = un(res, U2(sd_rbox(q - c, vec3<f32>(w, h * 0.5, 0.1), 0.003), 60.0));
    }
    return res;
}

fn book_colour(p: vec3<f32>) -> vec4<f32> {
    let i = floor(p.x / BOOK_W);
    let h = hash1(i * 9.3 + 1.0);
    var c = vec3<f32>(0.35, 0.05, 0.04);
    if (h > 0.25) { c = vec3<f32>(0.05, 0.12, 0.25); }
    if (h > 0.45) { c = vec3<f32>(0.55, 0.45, 0.25); }
    if (h > 0.65) { c = vec3<f32>(0.08, 0.2, 0.1); }
    if (h > 0.85) { c = vec3<f32>(0.6, 0.55, 0.45); }
    // a band near the spine's top and its foot
    let band = step(abs(p.y - 0.17) , 0.004) + step(abs(p.y - 0.035), 0.003);
    return vec4<f32>(mix(c, vec3<f32>(0.75, 0.6, 0.3), clamp(band, 0.0, 1.0) * 0.8), 1.0);
}

fn ibm_kb_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.213, 0.058, -0.052), -0.12);
}

fn ibm3278_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 60.0) < 0.5) { return book_colour(p); }
    if (abs(m - 13.0) < 0.5) {
        let fq = tilt_x(p - IBM_FACE, 0.03);
        // "IBM" top centre, "3278 2" lower left, in pale grey
        let t = plate_text(18, 4, 3, vec2<f32>((fq.x + 0.012) / 0.024, (0.117 - fq.y) / 0.009))
            + plate_text(18, 5, 6, vec2<f32>((fq.x + 0.17) / 0.04, (-0.112 - fq.y) / 0.008));
        return vec4<f32>(vec3<f32>(0.55, 0.56, 0.58), clamp(t, 0.0, 1.0));
    }
    if (abs(m - 30.0) < 0.5 || abs(m - 31.0) < 0.5) {
        let q = ibm_kb_deck(p) - vec3<f32>(0.0, -0.004, 0.0);
        let ink = select(vec3<f32>(0.05), vec3<f32>(0.85), m > 30.5);
        return vec4<f32>(ink, kb_legend(16, q, KU) * 0.85);
    }
    return vec4<f32>(0.0);
}

// The beam-spring keyboard: a heavy pearl slab with a rounded front lip.
fn ibm_kb(p: vec3<f32>) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.045, 0.0), vec3<f32>(0.24, 0.05, 0.13));
    if (bound > 0.02) { return U2(bound, 12.0); }
    let prof = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.124, 0.0), vec2<f32>(0.124, 0.03), vec2<f32>(0.1, 0.045),
        vec2<f32>(-0.124, 0.074), vec2<f32>(-0.124, 0.0), vec2<f32>(-0.124, 0.0)));
    var d = body(p, prof, 0.235, 0.01);
    let q = ibm_kb_deck(p);
    d = max(d, -sd_box(q - vec3<f32>(0.213, 0.0, 0.05), vec3<f32>(0.22, 0.006, 0.054)));
    var res = U2(d, 12.0);
    res = un(res, U2(sd_box(q - vec3<f32>(0.213, -0.0055, 0.05), vec3<f32>(0.22, 0.001, 0.054)), 6.0));
    let k = kb_keys(16, q - vec3<f32>(0.0, -0.004, 0.0), KU, 22.5, 5.0, 0.012, 0, 3.0);
    if (k.y > 0.5) { res = un(res, U2(k.x, select(30.0, 31.0, k.y > 1.5))); } else { res.x = min(res.x, k.x); }
    return res;
}

// ---------- Tektronix 4014 (1974) ----------
// 50.8 x 110.5 x 82.6 cm, standing on the floor: a long hood with the 19"
// storage tube in a big dark bezel, a keyboard shelf jutting from under
// its front, a plain pedestal set back beneath, and two bars for feet.
// The tube keeps what is drawn on it, green over a faint green flood.

const TEK_FACE: vec3<f32> = vec3<f32>(0.0, 0.93, 0.155);

fn tek_screen(power: f32) -> Screen {
    return screen_at(TEK_FACE + vec3<f32>(0.0, 0.0, -0.022), 0.08, vec2<f32>(0.19, 0.14), P1, 100, 0.25, power);
}

// The tube's picture (uv 0..1, y down): every line drawn so far of a
// rippled surface seen from above, the beam's dot where it writes, and
// the alpha text of grid 0.
fn tek_art(uv: vec2<f32>) -> f32 {
    // drawn over the Tek's shot's bars 1 to 6.5; all of it in the finale
    let lines = 30.0;
    let bar = 240.0 / u.bpm;
    var drawn = (T - bar) / (5.5 * bar / lines);
    if (i32(u.scene) == 9) { drawn = lines; }
    let az = 0.5;
    let ca = cos(az);
    let sa = sin(az);
    var ink = 0.0;
    for (var i = 0; i < 30; i++) {
        let fi = f32(i);
        if (fi > drawn) { break; }
        let z = fi / (lines - 1.0) * 2.0 - 1.0;
        let x = ((uv.x - 0.5) / 0.36 + z * sa) / ca;
        if (abs(x) > 1.0) { continue; }
        let r = length(vec2<f32>(x, z));
        let h = cos(r * 7.0) * exp(-r * 1.6);
        let y = 0.66 - 0.16 * (x * sa + z * ca) - 0.2 * h;
        // the slope, so a line keeps its width where it climbs
        let x2 = x + 0.01;
        let r2 = length(vec2<f32>(x2, z));
        let y2 = 0.66 - 0.16 * (x2 * sa + z * ca) - 0.2 * cos(r2 * 7.0) * exp(-r2 * 1.6);
        let slope = (y2 - y) / (0.01 * ca * 0.36);
        let d = abs(uv.y - y) / sqrt(1.0 + slope * slope);
        // the line being drawn shows only as far as the beam has come
        let part = fract(drawn);
        let shown = select(1.0, step(x, part * 2.0 - 1.0), fi >= floor(drawn));
        ink += exp(-d * d * 2.5e5) * shown;
        if (fi >= floor(drawn)) {
            let bx = part * 2.0 - 1.0;
            let br = length(vec2<f32>(bx, z));
            let by = 0.66 - 0.16 * (bx * sa + z * ca) - 0.2 * cos(br * 7.0) * exp(-br * 1.6);
            let bu = vec2<f32>(0.5 + 0.36 * (bx * ca - z * sa), by);
            ink += exp(-dot(uv - bu, uv - bu) * 2.0e4) * 6.0;
        }
    }
    // the alpha text inside the same margin as any screen's
    let tuv = (uv - 0.05) / 0.9;
    var text = 0.0;
    if (all(tuv >= vec2<f32>(0.0)) && all(tuv <= vec2<f32>(1.0))) { text = crt_text(0, tuv); }
    return min(ink, 1.5) * 0.8 + text * 0.9;
}

fn tek_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.15, 0.755, 0.2), -0.22);
}

fn tek4014(p: vec3<f32>, glass: f32) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.555, 0.0), vec3<f32>(0.27, 0.56, 0.43));
    if (bound > 0.02) { return U2(bound, 16.0); }
    // the base bars and the pedestal
    var res = U2(sd_rbox(vec3<f32>(abs(p.x) - 0.19, p.y - 0.02, p.z), vec3<f32>(0.025, 0.02, 0.41), 0.004), 5.0);
    // the pedestal: a cabinet with a door (its seam and handle), louvres
    // low on its front, the pull-up power switch at its front right
    var ped = sd_rbox(p - vec3<f32>(0.0, 0.37, -0.06), vec3<f32>(0.2, 0.33, 0.28), 0.01);
    let face = p - vec3<f32>(0.0, 0.0, 0.22);
    ped = max(ped, -sd_box(face - vec3<f32>(0.0, 0.42, 0.0), vec3<f32>(0.185, 0.24, 0.0025)) + 0.0015);
    let lz = vec3<f32>(face.x, (fract(face.y / 0.022) - 0.5) * 0.022, face.z);
    ped = max(ped, -max(sd_box(lz, vec3<f32>(0.14, 0.003, 0.006)), abs(face.y - 0.1) - 0.055));
    res = un(res, U2(ped, 16.0));
    res = un(res, U2(sd_capsule(face - vec3<f32>(0.15, 0.42, 0.006), vec3<f32>(0.0, -0.04, 0.0), vec3<f32>(0.0, 0.04, 0.0), 0.006), 14.0));
    res = un(res, U2(sd_rbox(face - vec3<f32>(0.16, 0.2, 0.008), vec3<f32>(0.012, 0.02, 0.008), 0.003), 6.0));
    // the hood: front face near-vertical at z 0.17, top falling to the rear
    let prof = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.17, 0.72), vec2<f32>(0.15, 1.105), vec2<f32>(-0.413, 1.07),
        vec2<f32>(-0.413, 0.72), vec2<f32>(-0.413, 0.72), vec2<f32>(-0.413, 0.72)));
    var d = body(p, prof, 0.254, 0.01);
    // the dark bezel: the front face, the tube in it
    let fq = tilt_x(p - TEK_FACE, 0.08);
    let bez = max(sd_box2(fq.xy, vec2<f32>(0.235, 0.17)) - 0.02, abs(fq.z) - 0.012);
    let hole = tunnel(fq - vec3<f32>(0.0, 0.0, 0.012), vec2<f32>(0.205, 0.155), 0.02, 0.04, 0.01);
    d = smax(d, -hole, 0.004);
    res = un(res, U2(d, 16.0));
    res = un(res, U2(max(bez, -hole), 34.0));
    res = un(res, U2(crt_glass(fq - vec3<f32>(0.0, 0.0, -0.025), vec2<f32>(0.2, 0.15), 0.02, 0.004), glass));
    // the keyboard shelf, jutting forward and tilted to the user
    let sh = tek_deck(p);
    res = un(res, U2(sd_rbox(sh - vec3<f32>(0.15, -0.02, 0.09), vec3<f32>(0.245, 0.02, 0.115), 0.008), 34.0));
    let k = kb_keys(17, sh, KU, 15.0, 5.0, 0.011, 0, 4.0);
    if (k.y > 0.5) { res = un(res, U2(k.x, 37.0)); } else { res.x = min(res.x, k.x); }
    // the POWER lamp and a row of switches on the shelf's right
    res = un(res, U2(sd_sphere(sh - vec3<f32>(0.34, 0.002, 0.03), 0.004), 35.0));
    let sw = sh - vec3<f32>(0.33, 0.0, 0.1);
    let sz = (fract(sw.z / 0.02 + 0.5) - 0.5) * 0.02;
    res = un(res, U2(max(sd_rbox(vec3<f32>(sw.x, sw.y - 0.004, sz), vec3<f32>(0.006, 0.004, 0.004), 0.001), abs(sw.z) - 0.04), 14.0));
    return res;
}

fn tek_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 37.0) < 0.5) {
        return vec4<f32>(0.05, 0.05, 0.05, kb_legend(17, tek_deck(p), KU) * 0.85);
    }
    if (abs(m - 16.0) < 0.5 && p.y > 1.06 && p.z > 0.12) {
        // TEKTRONIX across the hood's front, over the bezel
        let t = plate_text(18, 6, 9, vec2<f32>((p.x + 0.22) / 0.13, (1.088 - p.y) / 0.014));
        return vec4<f32>(vec3<f32>(0.03), t);
    }
    return vec4<f32>(0.0);
}

// ---------- Commodore PET 2001-N (1979) ----------
// 41.9 x 35.6 x 47 cm, painted sheet metal: a black plinth, the shell with
// its deck sloping to the user, the full-size keyboard across it in a black
// tray (the 2001-N dropped the first PET's chiclets and its datasette), a
// black badge strip, and the trapezoid hood with the 9" tube behind its
// broad black bezel.

const PET_FACE: vec3<f32> = vec3<f32>(0.0, 0.258, -0.012);
const PET_LEAN: f32 = 0.38;

fn pet_screen(g: i32, power: f32) -> Screen {
    return screen_at(PET_FACE + vec3<f32>(0.0, 0.004, -0.008), PET_LEAN, vec2<f32>(0.082, 0.063), vec3<f32>(0.7, 0.95, 1.0), g, 1.2, power);
}

fn pet_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.045, 0.106, 0.045), -0.21);
}

fn pet(p: vec3<f32>, glass: f32) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.18, 0.0), vec3<f32>(0.215, 0.185, 0.24));
    if (bound > 0.02) { return U2(bound, 17.0); }
    var r = U2(sd_box(p - vec3<f32>(0.0, 0.015, 0.0), vec3<f32>(0.2, 0.015, 0.225)), 18.0);
    // the shell: the deck sloping down to the front lip, the badge face,
    // the rear shelf
    let shell = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.235, 0.03), vec2<f32>(0.235, 0.068), vec2<f32>(0.03, 0.112),
        vec2<f32>(0.03, 0.157), vec2<f32>(-0.235, 0.157), vec2<f32>(-0.235, 0.03)));
    var d = body(p, shell, 0.2095, 0.004);
    // the hood: its front leaning back, the top flat, then tapering down
    let hood = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.03, 0.15), vec2<f32>(-0.05, 0.356), vec2<f32>(-0.15, 0.356),
        vec2<f32>(-0.235, 0.26), vec2<f32>(-0.235, 0.15), vec2<f32>(-0.235, 0.15)));
    d = min(d, body(p, hood, 0.125, 0.004));
    // the screen's bezel: the face's black, the glass in it
    let fq = tilt_x(p - PET_FACE, PET_LEAN);
    let bez = max(sd_box2(fq.xy, vec2<f32>(0.112, 0.092)) - 0.006, abs(fq.z) - 0.004);
    let hole = tunnel(fq - vec3<f32>(0.0, 0.0, 0.004), vec2<f32>(0.096, 0.075), 0.018, 0.02, 0.008);
    d = smax(d, -hole, 0.003);
    // the tray in the deck
    let kq = pet_deck(p);
    d = max(d, -sd_box(kq - vec3<f32>(0.045, -0.002, 0.05), vec3<f32>(0.172, 0.006, 0.052)));
    r = un(r, U2(d, 17.0));
    r = un(r, U2(max(bez, -hole), 18.0));
    r = un(r, U2(crt_glass(fq - vec3<f32>(0.0, 0.0, -0.016), vec2<f32>(0.09, 0.07), 0.016, 0.008), glass));
    r = un(r, U2(sd_box(kq - vec3<f32>(0.045, -0.0075, 0.05), vec3<f32>(0.172, 0.001, 0.052)), 18.0));
    // the keys (17.5 units of 19.05 mm, five rows) centred in the tray
    let k = kb_keys(14, kq - pet_keys_at(), KU, 17.5, 5.0, 0.011, 0, 5.0);
    if (k.y > 0.5) {
        // dark grey caps, lighter than the tray they stand in
        var km = 31.0;
        if (k.y > 2.5) { km = select(19.0, 24.0, k.y > 3.5); }
        r = un(r, U2(k.x, km));
    } else { r.x = min(r.x, k.x); }
    // the badge strip across the face
    r = un(r, U2(sd_box(p - vec3<f32>(0.0, 0.1345, 0.031), vec3<f32>(0.2, 0.0215, 0.0015)), 11.0));
    return r;
}

// Where the keys' field starts in the deck's frame.
fn pet_keys_at() -> vec3<f32> { return vec3<f32>(-0.1217, -0.0065, 0.0025); }

fn pet_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 31.0) < 0.5 || abs(m - 19.0) < 0.5 || abs(m - 24.0) < 0.5) {
        let kq = pet_deck(p) - pet_keys_at();
        return vec4<f32>(vec3<f32>(0.88), kb_legend(14, kq, KU));
    }
    if (abs(m - 11.0) < 0.5 && p.z > 0.032) {
        // "commodore" left, a big "PET" in the middle with "2001 Series"
        // under it, "personal computer" at the right
        let v = (0.156 - p.y) / 0.043;
        let t = plate_text(18, 7, 9, vec2<f32>((p.x + 0.19) / 0.075, (v - 0.35) / 0.3))
            + plate_text(18, 8, 3, vec2<f32>((p.x + 0.03) / 0.06, (v - 0.08) / 0.55))
            + plate_text(18, 9, 11, vec2<f32>((p.x + 0.035) / 0.07, (v - 0.68) / 0.22))
            + plate_text(18, 10, 8, vec2<f32>((p.x - 0.11) / 0.07, (v - 0.2) / 0.28))
            + plate_text(18, 12, 8, vec2<f32>((p.x - 0.11) / 0.07, (v - 0.52) / 0.28));
        return vec4<f32>(vec3<f32>(0.85), clamp(t, 0.0, 1.0));
    }
    return vec4<f32>(0.0);
}

// ---------- Teletype Model 33 ASR (1963) ----------
// 55.9 x 86.4 x 47 cm on its stand: a thin sheet-metal stand on two steel
// bars, the cream cover with its brushed nameplate, the keyboard well, the
// printer hood with its tinted window and the canary paper rising out of
// it, the tape punch and its roll at the left.

fn asr_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.2, 0.83, 0.06), -0.17);
}

// Where the paper is: x across, y up from the platen, its curl.
fn asr_paper(p: vec3<f32>) -> vec3<f32> {
    return p - vec3<f32>(-0.03, 0.9, -0.1);
}

// How far the paper has come out of the platen: a few lines' worth to
// start with, then six lines to the inch for each line fed (grid g's
// cursor row), the sheet curling back over the hood as it grows.
const ASR_LINE: f32 = 0.00423;
// How far below where the paper leaves the hood the typebox strikes.
const ASR_PLATEN: f32 = 0.025;
fn asr_paper_out(g: i32) -> f32 {
    let fed = f32(txt[grid_base(g) + 3u]) + 1.0;
    return min(0.045 + fed * ASR_LINE, 0.55);
}

fn asr33(p: vec3<f32>, g: i32) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.58, 0.0), vec3<f32>(0.3, 0.6, 0.3));
    if (bound > 0.02) { return U2(bound, 25.0); }
    // the stand (Teletype's own): a sheet-metal slab under the machine's
    // rear half, its front panel pressed in below a seam, arched notches
    // at its foot, standing on two brushed steel bars with levellers
    var st = sd_rbox(p - vec3<f32>(0.0, 0.311, -0.15), vec3<f32>(0.2255, 0.311, 0.0825), 0.006);
    st = max(st, -(length(vec2<f32>(abs(p.x) - 0.2255, p.y)) - 0.09));
    st = max(st, -sd_rbox(p - vec3<f32>(0.0, 0.25, -0.0675), vec3<f32>(0.19, 0.17, 0.006), 0.01));
    st = max(st, -sd_box(p - vec3<f32>(0.0, 0.47, -0.0675), vec3<f32>(0.23, 0.0015, 0.003)));
    var res = U2(st, 26.0);
    res = un(res, U2(sd_rbox(vec3<f32>(abs(p.x) - 0.2, p.y - 0.022, p.z + 0.01), vec3<f32>(0.022, 0.01, 0.225), 0.004), 5.0));
    res = un(res, U2(sd_cyl(vec3<f32>(abs(p.x) - 0.2, p.y - 0.006, abs(p.z + 0.01) - 0.2), 0.012, 0.006), 6.0));
    // the chad box hanging under the tape punch, smoky
    res = un(res, U2(sd_rbox(p - vec3<f32>(-0.225, 0.575, 0.02), vec3<f32>(0.04, 0.045, 0.07), 0.006), 59.0));
    // the cover: a body with its right rear rounded off
    let b = p - vec3<f32>(0.0, 0.728, 0.0);
    var cov = sd_rbox(b, vec3<f32>(0.2795, 0.106, 0.235), 0.025);
    let rr = vec2<f32>(max(b.x - 0.16, 0.0), max(-b.z - 0.115, 0.0));
    cov = smax(cov, length(rr) - 0.12, 0.02);
    // the keyboard well
    let kq = asr_deck(p);
    cov = max(cov, -sd_box(kq - vec3<f32>(0.14, 0.02, 0.05), vec3<f32>(0.145, 0.036, 0.055)));
    res = un(res, U2(cov, 25.0));
    res = un(res, U2(sd_box(kq - vec3<f32>(0.14, -0.018, 0.05), vec3<f32>(0.145, 0.002, 0.055)), 18.0));
    let k = kb_keys(15, kq - vec3<f32>(0.0, -0.017, 0.0), KU, 15.0, 5.0, 0.026, 2, 6.0);
    if (k.y > 0.5) { res = un(res, U2(k.x, select(29.0, 27.0, k.y > 1.5))); } else { res.x = min(res.x, k.x); }
    // the nameplate across the front, the LOCAL / LINE / OFF knob
    res = un(res, U2(sd_box(p - vec3<f32>(0.0, 0.67, 0.236), vec3<f32>(0.25, 0.0375, 0.0025)), 5.0));
    res = un(res, U2(sd_cyl(tilt_x(p - vec3<f32>(0.235, 0.67, 0.245), 1.5708), 0.02, 0.01), 6.0));
    // the printer hood behind the keys: a rounded box, a dark window
    let h = p - vec3<f32>(-0.03, 0.85, -0.07);
    res = un(res, U2(sd_rbox(h, vec3<f32>(0.15, 0.04, 0.09), 0.03), 25.0));
    let win = tilt_x(h - vec3<f32>(0.0, 0.012, 0.074), 0.6);
    res = un(res, U2(sd_rbox(win, vec3<f32>(0.12, 0.025, 0.004), 0.003), 6.0));
    // the paper: rising from the platen behind the window, curling back
    let pp = asr_paper(p);
    let curl = pp.z + pp.y * pp.y * 0.6;
    let paper = max(max(abs(curl) - 0.0006, abs(pp.x) - 0.108), max(-pp.y - 0.03, pp.y - asr_paper_out(g)));
    res = un(res, U2(paper * 0.7, 10.0));
    // the tape unit at the left: the punch's block, a roll behind it
    res = un(res, U2(sd_rbox(p - vec3<f32>(-0.235, 0.86, -0.03), vec3<f32>(0.04, 0.035, 0.07), 0.008), 25.0));
    let roll = tilt_x(p - vec3<f32>(-0.235, 0.879, -0.17), 1.5708);
    res = un(res, U2(sd_cyl(roll.yxz, 0.045, 0.013), 39.0));
    return res;
}

// The paper's print: grid g as typed lines in black ink, the newest line
// at the platen; and the keys' legends and the nameplate's letters.
fn asr_decal(p: vec3<f32>, m: f32, g: i32) -> vec4<f32> {
    if (abs(m - 10.0) < 0.5) {
        let pp = asr_paper(p);
        let s = grid_size(g);
        let u = (pp.x + 0.1) / 0.2;
        if (u < 0.0 || u > 1.0) { return vec4<f32>(0.0); }
        // the paper feeds up: the line being typed is at the platen, down
        // in the hood behind its window (the hood's top is at pp.y -0.01),
        // the ones before above it, six to the inch, carried up and out
        // with the sheet already printed
        let cy = i32(txt[grid_base(g) + 3u]);
        let from_platen = i32(floor((pp.y + ASR_PLATEN) / ASR_LINE * 11.0));
        let d = vec2<i32>(i32(floor(u * f32(s.x * 6))), (cy + 1) * 11 - 1 - from_platen);
        if (d.y < 0) { return vec4<f32>(0.0); }
        let ink = text_dot(g, d).x;
        return vec4<f32>(vec3<f32>(0.03, 0.03, 0.06), min(ink, 1.0) * 0.9);
    }
    if (abs(m - 27.0) < 0.5 || abs(m - 29.0) < 0.5) {
        let kq = asr_deck(p) - vec3<f32>(0.0, -0.017, 0.0);
        return vec4<f32>(0.85, 0.85, 0.8, kb_legend(15, kq, KU));
    }
    if (abs(m - 5.0) < 0.5 && p.z > 0.237 && p.y > 0.63) {
        let t = plate_text(18, 11, 15, vec2<f32>((p.x + 0.21) / 0.42, (0.69 - p.y) / 0.04));
        return vec4<f32>(vec3<f32>(0.08), t);
    }
    return vec4<f32>(0.0);
}

// ---------- IBM Model M (1391401) ----------
// 49.2 x 21 cm, 3 cm at the front: a pearl case, its keys in one stepped
// well, the IBM badge top left, the lamp window top right.

fn model_m_deck(p: vec3<f32>) -> vec3<f32> {
    return tilt_x(p - vec3<f32>(-0.226, 0.034, -0.068), -0.07);
}

fn model_m(p: vec3<f32>) -> vec2<f32> {
    let bound = sd_box(p - vec3<f32>(0.0, 0.03, 0.0), vec3<f32>(0.25, 0.035, 0.11));
    if (bound > 0.02) { return U2(bound, 38.0); }
    let prof = sd_poly6(p.zy, array<vec2<f32>, 6>(
        vec2<f32>(0.105, 0.0), vec2<f32>(0.105, 0.024), vec2<f32>(0.095, 0.03),
        vec2<f32>(-0.105, 0.045), vec2<f32>(-0.105, 0.0), vec2<f32>(-0.105, 0.0)));
    var d = body(p, prof, 0.246, 0.006);
    let q = model_m_deck(p);
    d = max(d, -sd_box(q - vec3<f32>(0.216, -0.002, 0.064), vec3<f32>(0.222, 0.012, 0.066)));
    var res = U2(d, 38.0);
    res = un(res, U2(sd_box(q - vec3<f32>(0.216, -0.014, 0.064), vec3<f32>(0.222, 0.001, 0.066)), 6.0));
    let k = kb_keys(12, q - vec3<f32>(0.0, -0.013, 0.0), KU, 22.75, 6.5, 0.0135, 0, 7.0);
    if (k.y > 0.5) { res = un(res, U2(k.x, select(29.0, 28.0, k.y > 1.5))); } else { res.x = min(res.x, k.x); }
    // the badge and the lamp window on the band above the keys
    res = un(res, U2(sd_rbox(q - vec3<f32>(0.03, 0.0, -0.012), vec3<f32>(0.016, 0.0012, 0.006), 0.004), 5.0));
    // the lamp window behind the function row, over the keypad
    res = un(res, U2(sd_box(q - vec3<f32>(0.395, -0.0005, -0.014), vec3<f32>(0.036, 0.001, 0.006)), 28.0));
    let li = clamp(round((q.x - 0.37) / 0.025), 0.0, 2.0);
    res = un(res, U2(sd_sphere(q - vec3<f32>(0.37 + li * 0.025, 0.0005, -0.016), 0.0017), select(6.0, 35.0, li > 0.5)));
    return res;
}

fn model_m_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    if (abs(m - 28.0) < 0.5 || abs(m - 29.0) < 0.5) {
        let q = model_m_deck(p) - vec3<f32>(0.0, -0.013, 0.0);
        return vec4<f32>(0.04, 0.04, 0.045, kb_legend(12, q, KU) * 0.9);
    }
    if (abs(m - 5.0) < 0.5) {
        let q = model_m_deck(p);
        let t = plate_text(18, 4, 3, vec2<f32>((q.x - 0.018) / 0.024, (q.z + 0.0165) / 0.009));
        return vec4<f32>(vec3<f32>(0.1, 0.25, 0.6), t);
    }
    return vec4<f32>(0.0);
}

// ---------- the lab ----------
// A computer science lab, about 1983, at night: one room every shot is in.
// The back wall at z = -0.75 with a window of venetian blinds onto the
// night (left) and a shelf of manuals (right); a minicomputer's rack in
// the right corner; vinyl tiles; a long wooden desk (its top at y = 0, its
// back at z = -0.7) with a drawer pedestal, an articulated lamp, an office
// chair in front.

const LAB_WALL: f32 = -0.75;
const LAB_FLOOR: f32 = -0.74;
const LAB_SIDE: f32 = 3.8;

// The desk: a thick wooden top, a pedestal of three drawers at its left
// end, square tapered legs at its right, a modesty panel at the back.
fn desk(p: vec3<f32>, hw: f32, front: f32) -> vec2<f32> {
    let back = LAB_WALL + 0.05;
    let cz = (front + back) * 0.5;
    let hd = (front - back) * 0.5;
    let bound = sd_box(p - vec3<f32>(0.0, -0.37, cz), vec3<f32>(hw + 0.02, 0.39, hd + 0.02));
    if (bound > 0.05) { return U2(bound, 7.0); }
    var res = U2(sd_rbox(p - vec3<f32>(0.0, -0.018, cz), vec3<f32>(hw, 0.018, hd), 0.008), 7.0);
    // the pedestal: a carcass and three drawer fronts with brass pulls
    let px = -hw + 0.24;
    let ped = sd_box(p - vec3<f32>(px, -0.38, cz), vec3<f32>(0.22, 0.34, hd - 0.03));
    res = un(res, U2(ped, 7.0));
    let dy = clamp(round((p.y + 0.15) / -0.2), 0.0, 2.0);
    let dc = vec3<f32>(px, -0.15 - dy * 0.2, front - 0.03);
    let drawer = sd_rbox(p - dc, vec3<f32>(0.205, 0.093, 0.012), 0.004);
    res = un(res, U2(drawer, 7.0));
    let pull = sd_capsule(p - dc - vec3<f32>(0.0, 0.05, 0.02), vec3<f32>(-0.05, 0.0, 0.0), vec3<f32>(0.05, 0.0, 0.0), 0.006);
    res = un(res, U2(pull, 58.0));
    // legs at the right end, tapering to the floor
    let lq = vec3<f32>(p.x - (hw - 0.05), p.y + 0.38, abs(p.z - cz) - (hd - 0.05));
    let taper = 0.025 - 0.008 * clamp((-p.y - 0.04) / 0.7, 0.0, 1.0);
    res = un(res, U2(sd_box(lq, vec3<f32>(taper, 0.36, taper)), 7.0));
    // the modesty panel
    res = un(res, U2(sd_box(p - vec3<f32>(0.1, -0.25, back + 0.03), vec3<f32>(hw - 0.15, 0.2, 0.01)), 7.0));
    return res;
}

// An articulated desk lamp standing on the desk at b, its shade aimed
// down toward the middle of the desk; the bulb glows.
fn lamp(p: vec3<f32>, b: vec3<f32>) -> vec2<f32> {
    let q = p - b;
    let bound = sd_box(q - vec3<f32>(0.1, 0.28, 0.06), vec3<f32>(0.22, 0.32, 0.2));
    if (bound > 0.05) { return U2(bound, 6.0); }
    var res = U2(sd_cyl(q - vec3<f32>(0.0, 0.012, 0.0), 0.08, 0.012), 6.0);
    let j1 = vec3<f32>(0.0, 0.03, 0.0);
    let j2 = vec3<f32>(-0.04, 0.38, 0.0);
    let j3 = vec3<f32>(0.2, 0.5, 0.12);
    res = un(res, U2(min(sd_capsule(q, j1, j2, 0.008), sd_capsule(q, j2, j3, 0.008)), 14.0));
    res = un(res, U2(sd_sphere(q - j2, 0.014), 6.0));
    // the shade: a cone opening down and forward
    let axis = normalize(vec3<f32>(0.35, -1.0, 0.25));
    let sq = q - j3;
    let h = dot(sq, axis);
    let r = length(sq - axis * h);
    let cone = max(abs(r - (0.02 + h * 0.55)) - 0.003, max(-h, h - 0.11));
    res = un(res, U2(cone, 6.0));
    res = un(res, U2(sd_sphere(sq - axis * 0.06, 0.022), 56.0));
    return res;
}

// An office chair of the time: five-star base on casters, a gas column,
// a seat and a back in rust tweed. `c` is (x, z, yaw).
fn chair(p0: vec3<f32>, c: vec3<f32>) -> vec2<f32> {
    let p = local(p0, vec3<f32>(c.x, LAB_FLOOR, c.y), c.z);
    let bound = sd_box(p - vec3<f32>(0.0, 0.5, 0.0), vec3<f32>(0.36, 0.52, 0.36));
    if (bound > 0.05) { return U2(bound, 55.0); }
    // the star's five legs and their casters
    let a = atan2(p.z, p.x);
    let k = round(a / (TAU / 5.0)) * (TAU / 5.0);
    let rq = vec3<f32>(dot(p.xz, vec2<f32>(cos(k), sin(k))), p.y, dot(p.xz, vec2<f32>(-sin(k), cos(k))));
    var res = U2(sd_capsule(rq, vec3<f32>(0.0, 0.1, 0.0), vec3<f32>(0.3, 0.07, 0.0), 0.017), 6.0);
    res = un(res, U2(sd_sphere(rq - vec3<f32>(0.3, 0.03, 0.0), 0.028), 6.0));
    res = un(res, U2(sd_cyl(p - vec3<f32>(0.0, 0.27, 0.0), 0.025, 0.17), 14.0));
    // the seat and the back, cushioned
    res = un(res, U2(sd_rbox(p - vec3<f32>(0.0, 0.47, 0.0), vec3<f32>(0.23, 0.04, 0.22), 0.035), 55.0));
    res = un(res, U2(sd_capsule(p, vec3<f32>(0.0, 0.46, -0.2), vec3<f32>(0.0, 0.62, -0.26), 0.018), 6.0));
    let back = tilt_x(p - vec3<f32>(0.0, 0.78, -0.27), -0.12);
    res = un(res, U2(sd_rbox(back, vec3<f32>(0.2, 0.15, 0.035), 0.03), 55.0));
    return res;
}

// The window: an aluminium frame, venetian blinds half open, the night
// behind. In the back wall at x -1.9..-0.9, y 0.25..1.45.
fn window_cut(p: vec3<f32>) -> f32 {
    return sd_box(p - vec3<f32>(-1.4, 0.85, LAB_WALL), vec3<f32>(0.5, 0.6, 0.08));
}

fn blinds(p: vec3<f32>) -> vec2<f32> {
    let q = p - vec3<f32>(-1.4, 0.85, LAB_WALL);
    let bound = sd_box(q, vec3<f32>(0.53, 0.63, 0.1));
    if (bound > 0.05) { return U2(bound, 57.0); }
    // the frame, flush with the wall; a shallow sill
    let fq = q - vec3<f32>(0.0, 0.0, -0.02);
    let frame = max(sd_box(fq, vec3<f32>(0.52, 0.62, 0.024)), -sd_box(fq, vec3<f32>(0.49, 0.59, 0.05)));
    var res = U2(frame, 5.0);
    res = un(res, U2(sd_box(q - vec3<f32>(0.0, -0.61, 0.012), vec3<f32>(0.53, 0.01, 0.025)), 5.0));
    // the slats, every 4 cm, tilted half open, hung back in the opening
    let pitch = 0.04;
    let yi = clamp(round(q.y / pitch), -14.0, 14.0);
    let sq = tilt_x(q - vec3<f32>(0.0, yi * pitch, -0.04), 0.9);
    let slat = sd_box(sq, vec3<f32>(0.485, 0.001, 0.018));
    res = un(res, U2(slat, 57.0));
    // the cords
    res = un(res, U2(sd_capsule(vec3<f32>(abs(q.x) - 0.3, q.y, q.z + 0.025), vec3<f32>(0.0, -0.6, 0.0), vec3<f32>(0.0, 0.6, 0.0), 0.0012), 57.0));
    // outside: the night
    res = un(res, U2(q.z + 0.4, 52.0));
    return res;
}

// The shelf of manuals on the back wall's right: two wooden boards and
// rows of binders.
fn shelf(p: vec3<f32>) -> vec2<f32> {
    let q = p - vec3<f32>(1.4, 0.0, LAB_WALL + 0.13);
    let bound = sd_box(q - vec3<f32>(0.0, 0.92, 0.0), vec3<f32>(0.55, 0.38, 0.15));
    if (bound > 0.05) { return U2(bound, 7.0); }
    let by = clamp(round((q.y - 0.6) / 0.38), 0.0, 1.0);
    let bq = q - vec3<f32>(0.0, 0.6 + by * 0.38, 0.0);
    var res = U2(sd_rbox(bq, vec3<f32>(0.5, 0.012, 0.12), 0.003), 7.0);
    res = un(res, U2(sd_box(vec3<f32>(abs(q.x) - 0.42, q.y - 0.8, q.z + 0.1), vec3<f32>(0.01, 0.3, 0.02)), 57.0));
    // binders: 4.5 cm wide, heights and a lean from their place; a gap
    // here and there. Each point looks at its slot's binder and both
    // neighbours', so no step passes one.
    let w = 0.045;
    let i0 = floor(bq.x / w);
    for (var k = -1; k <= 1; k++) {
        let i = i0 + f32(k);
        if (i < -9.0 || i > 8.0 || hash1(i * 5.1 + by) < 0.12) { continue; }
        let h = 0.27 + hash1(i * 3.7 + by * 11.0) * 0.04;
        let lean = select(0.0, 0.25, i > 7.5 && by > 0.5);
        let cq = bq - vec3<f32>((i + 0.5) * w, 0.012 + h * 0.5, 0.0);
        let lq = vec3<f32>(rot2(lean) * cq.xy, cq.z);
        res = un(res, U2(sd_rbox(lq, vec3<f32>(w * 0.46, h * 0.5, 0.11), 0.003), 53.0));
    }
    return res;
}

// A minicomputer's rack in the right corner: a tall cabinet, its front
// panel of lamps and coloured switches.
fn rack(p: vec3<f32>) -> vec2<f32> {
    let q = p - vec3<f32>(LAB_SIDE - 0.45, LAB_FLOOR, LAB_WALL + 0.4);
    let bound = sd_box(q - vec3<f32>(0.0, 0.9, 0.0), vec3<f32>(0.35, 0.92, 0.42));
    if (bound > 0.05) { return U2(bound, 6.0); }
    var res = U2(sd_rbox(q - vec3<f32>(0.0, 0.9, 0.0), vec3<f32>(0.31, 0.9, 0.38), 0.01), 6.0);
    // the front panel
    res = un(res, U2(sd_box(q - vec3<f32>(-0.31, 1.3, 0.0), vec3<f32>(0.006, 0.12, 0.3)), 54.0));
    res = un(res, U2(sd_box(q - vec3<f32>(-0.31, 0.6, 0.0), vec3<f32>(0.006, 0.4, 0.3)), 13.0));
    return res;
}

// The whole room: floor, walls, window, shelf, rack, and the desk (half
// width `hw`, none if 0) with its lamp, and the chair at `ch` (x, z, yaw;
// none if x > 50).
fn lab(p: vec3<f32>, hw: f32, front: f32, ch: vec3<f32>) -> vec2<f32> {
    var res = U2(p.y - LAB_FLOOR, 8.0);
    var wall = max(p.z - LAB_WALL, -window_cut(p));
    wall = min(wall, LAB_SIDE - abs(p.x));
    // walls 2.7 m high; above them the night (no ceiling to shade the lamp)
    wall = max(wall, p.y - LAB_FLOOR - 2.7);
    res = un(res, U2(wall, 9.0));
    // the skirting
    let skirt = max(p.z - LAB_WALL - 0.012, p.y - LAB_FLOOR - 0.08);
    res = un(res, U2(skirt, 6.0));
    res = un(res, blinds(p));
    res = un(res, shelf(p));
    res = un(res, rack(p));
    if (hw > 0.0) {
        res = un(res, desk(p, hw, front));
        res = un(res, lamp(p, vec3<f32>(-hw + 0.25, 0.0, LAB_WALL + 0.28)));
    }
    if (ch.x < 50.0) {
        res = un(res, chair(p, ch));
    }
    return res;
}

// Where nothing sits: no chair.
const NO_CHAIR: vec3<f32> = vec3<f32>(99.0, 0.0, 0.0);

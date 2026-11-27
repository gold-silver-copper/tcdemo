// After the march: the glow (a bright pass and light rays streaming out
// of the screen through the haze, at a quarter of the size), then the
// frame: depth of field, the glow, chromatic fringes, the film curve, and
// the shot's transitions in and out.
//
// Transitions (`fx_in`, `fx_out`): 0 none, 1 glitch (the signal breaks
// up), 2 cells (the picture becomes character cells, ASCII by its light),
// 3 power (a CRT switching on from a line, or off to a dot).

@group(0) @binding(2) var hdr: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var glow: texture_2d<f32>;

fn lum(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }

// Where world point `w` is on the picture (0..1, y down); z < 0 behind.
fn project(l: Look, w: vec3<f32>, aspect: f32) -> vec3<f32> {
    let fw = normalize(l.at - l.eye);
    let rt0 = normalize(cross(fw, vec3<f32>(0.0, 1.0, 0.0)));
    let up0 = cross(rt0, fw);
    let rt = rt0 * cos(l.roll) + up0 * sin(l.roll);
    let up = cross(rt, fw);
    let q = w - l.eye;
    let z = dot(q, fw);
    let f = 0.5 / tan(l.fov * 0.5);
    let x = dot(q, rt) / z * f;
    let y = dot(q, up) / z * f;
    return vec3<f32>(x / aspect + 0.5, 0.5 - y, z);
}

fn bright(uv: vec2<f32>) -> vec3<f32> {
    let c = textureSampleLevel(hdr, smp, uv, 0.0).rgb;
    return max(c - vec3<f32>(0.55), vec3<f32>(0.0));
}

// The bright pass blurred wide (a twentieth of the picture): a screen's
// glow without its text.
fn soft_bright(uv: vec2<f32>) -> vec3<f32> {
    let r = vec2<f32>(0.03, 0.05);
    return (bright(uv + r * vec2<f32>(-1.0, -1.0)) + bright(uv + r * vec2<f32>(1.0, -1.0))
        + bright(uv + r * vec2<f32>(-1.0, 1.0)) + bright(uv + r * vec2<f32>(1.0, 1.0))
        + bright(uv) * 2.0) / 6.0;
}

@fragment
fn fs_glow(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    clock();
    let l = look();
    let size = vec2<f32>(textureDimensions(hdr)) * 0.25;
    let uv = frag.xy / size;
    let px = 1.0 / vec2<f32>(textureDimensions(hdr));
    // the bright pass, smoothed over the quarter texel it stands for
    var b = vec3<f32>(0.0);
    for (var j = -1; j <= 2; j++) {
        for (var i = -1; i <= 2; i++) {
            b += bright(uv + (vec2<f32>(f32(i), f32(j)) - 0.5) * px * 1.5);
        }
    }
    b /= 16.0;
    // light rays: the screen's light smeared out from the glow's place on
    // the picture, the way light through haze shows its beams. The source
    // is blurred wide first, so the rays carry the screen's glow and never
    // its letters, and each pixel starts at its own offset so no copy of
    // anything lines up.
    var rays = vec3<f32>(0.0);
    if (l.haze > 0.0) {
        let s = project(l, l.glow_pos, size.x / size.y);
        if (s.z > 0.0) {
            let n = 32;
            let delta = (uv - s.xy) / f32(n) * 0.85;
            var p = uv - delta * hash(vec3<f32>(frag.xy, 3.0));
            var decay = 1.0;
            for (var i = 0; i < n; i++) {
                p -= delta;
                rays += soft_bright(p) * decay;
                decay *= 0.96;
            }
            rays *= l.haze * 0.05;
        }
    }
    return vec4<f32>(b + rays, 1.0);
}

// The picture through the lens: a disc of samples as wide as the blur at
// this depth.
fn lens(uv: vec2<f32>, l: Look) -> vec3<f32> {
    let c0 = textureSampleLevel(hdr, smp, uv, 0.0);
    if (l.aperture <= 0.0) { return c0.rgb; }
    let px = 1.0 / u.out;
    let coc = clamp(l.aperture * abs(c0.a - l.focus) / max(c0.a, 0.01), 0.0, 1.0) * 14.0;
    if (coc < 0.6) { return c0.rgb; }
    var acc = c0.rgb;
    var w = 1.0;
    for (var i = 0; i < 20; i++) {
        let f = f32(i) + 0.5;
        let r = sqrt(f / 20.0) * coc;
        let a = f * 2.39996;
        let o = vec2<f32>(cos(a), sin(a)) * r * px;
        let s = textureSampleLevel(hdr, smp, uv + o, 0.0);
        // a sharp thing in front is not smeared over the blurred behind
        let sc = clamp(l.aperture * abs(s.a - l.focus) / max(s.a, 0.01), 0.0, 1.0) * 14.0;
        let k = select(1.0, smoothstep(0.0, 1.0, sc / max(r, 0.001)), s.a < c0.a);
        acc += s.rgb * k;
        w += k;
    }
    return acc / w;
}

// One ASCII character for a light level, dimmest first: " .:-=+*#%@".
fn ramp(v: f32) -> u32 {
    let k = clamp(i32(v * 10.0), 0, 9);
    switch k {
        case 0: { return 32u; }
        case 1: { return 46u; }
        case 2: { return 58u; }
        case 3: { return 45u; }
        case 4: { return 61u; }
        case 5: { return 43u; }
        case 6: { return 42u; }
        case 7: { return 35u; }
        case 8: { return 37u; }
        default: { return 64u; }
    }
}

// How far into a transition each end is: in (1 at the cut, 0 a beat in),
// out (0 a beat before the end, 1 at it).
fn edges() -> vec2<f32> {
    let spb = 60.0 / u.bpm;
    let i = 1.0 - clamp(T / spb, 0.0, 1.0);
    let o = 1.0 - clamp((LEN - T) / spb, 0.0, 1.0);
    return vec2<f32>(i, o);
}

fn frame_at(uv: vec2<f32>, l: Look) -> vec3<f32> {
    let ctr = uv - 0.5;
    let ca = 0.0018 + dot(ctr, ctr) * 0.006;
    var c = lens(uv, l);
    let r = textureSampleLevel(hdr, smp, uv + ctr * ca * 2.0, 0.0).r;
    let b = textureSampleLevel(hdr, smp, uv - ctr * ca * 2.0, 0.0).b;
    c = vec3<f32>(mix(c.r, r, 0.6), c.g, mix(c.b, b, 0.6));
    // the glow, and a wider halo of it
    let gpx = 4.0 / u.out;
    var g = textureSampleLevel(glow, smp, uv, 0.0).rgb;
    var wide = vec3<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 0.785;
        wide += textureSampleLevel(glow, smp, uv + vec2<f32>(cos(a), sin(a)) * gpx * 3.0, 0.0).rgb;
    }
    c += g * 0.9 + wide * 0.08;
    return c;
}

@fragment
fn fs_final(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    clock();
    let l = look();
    var uv = frag.xy / u.out;
    let e = edges();
    let fi = i32(u.fx_in + 0.5);
    let fo = i32(u.fx_out + 0.5);
    let gk = select(0.0, e.x, fi == 1) + select(0.0, e.y, fo == 1);
    let ck = select(0.0, e.x, fi == 2) + select(0.0, e.y, fo == 2);
    let pk = select(0.0, e.x, fi == 3) + select(0.0, e.y, fo == 3);
    // glitch: bands of lines torn sideways, blocks out of place
    if (gk > 0.0) {
        let fr = floor(T * 30.0);
        let band = floor(uv.y * 24.0 + hash1(fr) * 8.0);
        let tear = step(1.0 - gk * 0.7, hash1(band + fr * 3.1));
        uv.x += (hash1(band * 1.7 + fr) - 0.5) * 0.25 * gk * tear;
        let blk = floor(uv * vec2<f32>(16.0, 9.0));
        if (hash(vec3<f32>(blk, fr)) < gk * 0.25) {
            uv += (vec2<f32>(hash1(blk.x + fr), hash1(blk.y - fr)) - 0.5) * 0.1;
        }
    }
    // power: the picture squeezed into a line (and the line into a dot)
    var pmask = 1.0;
    if (pk > 0.0) {
        let sy = max(1.0 - smoothstep(0.0, 0.7, pk), 0.004);
        let sx = max(1.0 - smoothstep(0.6, 1.0, pk), 0.004);
        let c = uv - 0.5;
        uv = c / vec2<f32>(sx, sy) + 0.5;
        pmask = step(abs(c.y), sy * 0.5) * step(abs(c.x), sx * 0.5);
    }
    var c = frame_at(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), l);
    if (gk > 0.0) {
        let split = 0.012 * gk;
        c.r = frame_at(uv + vec2<f32>(split, 0.0), l).r;
        c.b = frame_at(uv - vec2<f32>(split, 0.0), l).b;
        c += vec3<f32>(hash(vec3<f32>(frag.xy, T)) * 0.3 * gk);
    }
    if (pk > 0.0) {
        // the beam's line glows white-hot as it collapses
        c = c * pmask + vec3<f32>(1.2, 1.25, 1.3) * pmask * smoothstep(0.4, 1.0, pk) * 3.0;
    }
    // cells: each 8 x 14 pixel cell becomes the character its light is
    if (ck > 0.0) {
        let cs = vec2<f32>(8.0, 14.0) * (u.out.y / 1080.0) * 1.5;
        let cell = floor(frag.xy / cs);
        let cuv = (cell + 0.5) * cs / u.out;
        let src = frame_at(cuv, l);
        let v = clamp(lum(aces(src * 1.2)), 0.0, 1.0);
        let f = fract(frag.xy / cs);
        let dp = vec2<i32>(floor(f * vec2<f32>(6.0, 11.0)));
        let on = glyph_dot(ramp(v), dp.x, dp.y - 1);
        let tint = normalize(src + vec3<f32>(0.02)) * 1.7;
        let ascii = tint * on * (0.4 + v * 2.0);
        let flip = step(hash(vec3<f32>(cell, 7.0)), ck * 1.4);
        c = mix(c, ascii, flip);
        c *= 1.0 - smoothstep(0.75, 1.0, ck) * step(hash(vec3<f32>(cell, 3.0)), (ck - 0.75) * 4.0);
    }
    // the film curve, a soft vignette and a little grain
    var o = aces(c);
    let v = uv * (1.0 - uv);
    o *= 0.55 + 0.45 * pow(clamp(v.x * v.y * 16.0, 0.0, 1.0), 0.35);
    o += (hash(vec3<f32>(frag.xy, fract(T * 7.0) * 100.0)) - 0.5) * 0.02;
    return vec4<f32>(clamp(o, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

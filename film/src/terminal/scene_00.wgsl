// Shared by the scenes: the night lab's light, easing in bars, the
// machines' places that several shots share.

// The night: the desk lamp's warm light from the left, the dark room
// round it, and the main screen's glow, which lights the room most.
fn night(eye: vec3<f32>, at: vec3<f32>, s: Screen) -> Look {
    var l = look_default(eye, at);
    l.key = normalize(vec3<f32>(-0.6, 0.62, 0.5));
    l.key_col = vec3<f32>(0.95, 0.8, 0.62) * 0.25;
    l.amb = vec3<f32>(0.022, 0.025, 0.035);
    l.glow_pos = s.c + s.n * 0.03;
    l.glow_dir = s.n;
    l.glow_col = s.phos * 0.55 * s.power;
    l.haze = 0.45;
    l.focus = length(at - eye);
    l.aperture = 0.05;
    return l;
}

// 0..1 from bar a to bar b of the shot, eased at both ends.
fn ease(a: f32, b: f32) -> f32 { return smoothstep(a, b, BAR); }

// 0..1 from bar a to bar b at a steady speed, eased in and out.
fn glide(a: f32, b: f32) -> f32 {
    let x = clamp((BAR - a) / (b - a), 0.0, 1.0);
    return mix(x, x * x * (3.0 - 2.0 * x), 0.5);
}

// The VT100 on the lab's desk, its keyboard before it (shots 06, 10).
fn vt100_desk(p: vec3<f32>) -> vec2<f32> {
    var res = lab(p, 1.4, 0.55, NO_CHAIR);
    res = un(res, vt100(p, 40.0));
    res = un(res, vt100_kb(p - VT100_KB_AT));
    return res;
}

fn vt100_desk_decal(p: vec3<f32>, m: f32) -> vec4<f32> {
    return vt100_decal(p, m) + vt100_kb_decal(p - VT100_KB_AT, m);
}

// The Teletype on the lab's floor (shots 00, 01): no desk; a lamp's warm
// pool on its paper stands in for a screen's light.
const ASR_AT: vec3<f32> = vec3<f32>(0.0, -0.74, -0.1);

fn asr_room(p: vec3<f32>) -> vec2<f32> {
    return un(lab(p, 0.0, 0.0, NO_CHAIR), asr33(p - ASR_AT, 0));
}

fn asr_lamp() -> Screen {
    return Screen(ASR_AT + vec3<f32>(0.25, 1.35, 0.25), normalize(vec3<f32>(-0.4, -1.0, -0.5)), vec3<f32>(0.0, 0.0, 1.0), vec2<f32>(0.05), vec3<f32>(1.0, 0.75, 0.45), 0, 0.0, 1.0);
}

fn asr_look(eye: vec3<f32>, at: vec3<f32>) -> Look {
    var l = night(eye, at, asr_lamp());
    l.key_col = l.key_col * 0.6;
    l.glow_pos = asr_lamp().c;
    l.glow_dir = asr_lamp().n;
    l.glow_col = vec3<f32>(1.0, 0.75, 0.45) * 0.6;
    return l;
}

// Scene 00: THE TELETYPE PRINTS THE TITLE. Close on the paper as the
// banner comes up a row at a time, then easing back to see the machine
// that prints it.

fn map_00(p: vec3<f32>) -> vec2<f32> { return asr_room(p); }

fn look_00() -> Look {
    let a = ease(0.0, 4.0);
    let b = ease(4.0, 8.0);
    let eye = mix(mix(vec3<f32>(0.10, 0.215, 0.16), vec3<f32>(0.08, 0.215, 0.11), a), vec3<f32>(0.34, 0.40, 0.80), b);
    let at = mix(vec3<f32>(-0.03, 0.205, -0.20), vec3<f32>(-0.03, 0.17, -0.18), b);
    var l = asr_look(eye, at);
    l.fov = mix(0.55, 0.62, b);
    l.aperture = mix(0.10, 0.04, b);
    l.focus = length(vec3<f32>(-0.03, 0.2, -0.2) - eye);
    l.haze = mix(0.3, 0.5, BAR / 8.0);
    return l;
}

fn screen_00(k: i32) -> Screen { return asr_lamp(); }

fn decal_00(p: vec3<f32>, m: f32) -> vec4<f32> { return asr_decal(p - ASR_AT, m, 0); }

// Scene 01: THE TELETYPE, WHOLE. A low three-quarter view of the machine
// on its stand, the banner it printed rising off the platen, the shelf of
// manuals over its shoulder.

fn map_01(p: vec3<f32>) -> vec2<f32> { return asr_room(p); }

fn look_01() -> Look {
    let k = ease(0.0, 4.0);
    let eye = mix(vec3<f32>(-1.30, 0.0, 1.75), vec3<f32>(-0.75, 0.05, 1.97), k);
    var l = asr_look(eye, vec3<f32>(-0.2, -0.17, -0.10));
    l.fov = 0.62;
    l.aperture = 0.03;
    l.focus = length(ASR_AT + vec3<f32>(0.0, 0.85, 0.0) - eye);
    l.haze = 0.5;
    return l;
}

fn screen_01(k: i32) -> Screen { return asr_lamp(); }

fn decal_01(p: vec3<f32>, m: f32) -> vec4<f32> { return asr_decal(p - ASR_AT, m, 0); }

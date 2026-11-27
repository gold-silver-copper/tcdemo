// Scene 05: THE IBM 3278. A low sideways track past the green screen, its
// beam-spring keyboard soft along the bottom of the frame, sliding faster.

fn map_05(p: vec3<f32>) -> vec2<f32> {
    var res = lab(p, 1.4, 0.62, NO_CHAIR);
    res = un(res, ibm3278(p - vec3<f32>(0.0, 0.0, -0.3), 40.0));
    res = un(res, ibm_kb(p - vec3<f32>(0.0, 0.0, 0.33)));
    return res;
}

fn look_05() -> Look {
    let k = glide(0.0, 8.0);
    let eye = mix(vec3<f32>(-0.55, 0.24, 1.05), vec3<f32>(0.45, 0.28, 1.05), k);
    let at = mix(vec3<f32>(-0.12, 0.30, -0.05), vec3<f32>(0.08, 0.30, -0.05), k);
    let s = screen_05(0);
    var l = night(eye, at, s);
    l.fov = 0.55;
    l.focus = length(s.c - eye);
    l.haze = 0.35;
    l.glow_col = s.phos * 0.25;
    l.amb = vec3<f32>(0.02, 0.022, 0.03);
    return l;
}

fn screen_05(k: i32) -> Screen { return placed(ibm3278_screen(0, 1.0), vec3<f32>(0.0, 0.0, -0.3), 0.0); }

fn decal_05(p: vec3<f32>, m: f32) -> vec4<f32> {
    return ibm3278_decal(p - vec3<f32>(0.0, 0.0, -0.3), m) * select(1.0, 0.0, m > 29.5 && m < 31.5)
        + ibm3278_decal(p - vec3<f32>(0.0, 0.0, 0.33), m) * select(0.0, 1.0, m > 29.5 && m < 31.5);
}

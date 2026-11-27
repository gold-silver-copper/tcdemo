// Scene 02: THE TEKTRONIX 4014. The first tube comes on; a slow, slightly
// low push in from its right to its face as the surface plot is drawn.

const TEK_AT: vec3<f32> = vec3<f32>(0.0, -0.74, -0.2);

fn map_02(p: vec3<f32>) -> vec2<f32> {
    return un(lab(p, 0.0, 0.0, NO_CHAIR), tek4014(p - TEK_AT, 40.0));
}

fn look_02() -> Look {
    let k = ease(0.0, 8.0);
    let eye = mix(vec3<f32>(0.38, 0.12, 0.65), vec3<f32>(0.07, 0.22, 0.45), k);
    let at = mix(vec3<f32>(0.0, 0.17, -0.07), vec3<f32>(0.0, 0.19, -0.067), k);
    let s = screen_02(0);
    var l = night(eye, at, s);
    l.fov = 0.65;
    l.focus = length(s.c - eye);
    return l;
}

fn screen_02(k: i32) -> Screen { return placed(tek_screen(1.0), TEK_AT, 0.0); }

fn decal_02(p: vec3<f32>, m: f32) -> vec4<f32> { return tek_decal(p - TEK_AT, m); }

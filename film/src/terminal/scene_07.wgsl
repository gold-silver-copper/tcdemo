// Scene 07: THE VT220. Low over the LK201's keys, sharp on them; as VT220
// OK comes up the focus pulls to the amber glass and the camera rises to it.

fn map_07(p: vec3<f32>) -> vec2<f32> {
    var res = lab(p, 1.4, 0.55, NO_CHAIR);
    res = un(res, vt220(p - vec3<f32>(0.0, 0.0, -0.15), 40.0));
    res = un(res, lk201(p - vec3<f32>(0.0, 0.0, 0.25)));
    return res;
}

fn look_07() -> Look {
    let k = ease(3.0, 8.0);
    let eye = mix(vec3<f32>(0.22, 0.10, 0.62), vec3<f32>(0.10, 0.22, 0.42), k);
    let at = mix(vec3<f32>(0.0, 0.20, -0.03), vec3<f32>(0.0, 0.235, -0.03), k);
    let s = screen_07(0);
    var l = night(eye, at, s);
    l.fov = 0.6;
    let keys = 0.38;
    l.focus = mix(keys, length(s.c - eye), ease(2.0, 3.0));
    l.aperture = mix(0.12, 0.05, k);
    return l;
}

fn screen_07(k: i32) -> Screen { return placed(vt220_screen(0, 1.0), vec3<f32>(0.0, 0.0, -0.15), 0.0); }

fn decal_07(p: vec3<f32>, m: f32) -> vec4<f32> {
    return vt220_decal(p - vec3<f32>(0.0, 0.0, -0.15), m) + lk201_decal(p - vec3<f32>(0.0, 0.0, 0.25), m);
}

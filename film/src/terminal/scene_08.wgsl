// Scene 08: KEYS. A Model M in macro, the lens skimming its letter keys as
// they go down on the sixteenths, lit by the VT220's amber out of frame.

fn map_08(p: vec3<f32>) -> vec2<f32> {
    return un(lab(p, 1.4, 0.5, NO_CHAIR), model_m(p - vec3<f32>(0.0, 0.0, 0.1)));
}

fn look_08() -> Look {
    let k = glide(0.0, 4.0);
    let eye = mix(vec3<f32>(-0.20, 0.13, 0.26), vec3<f32>(0.12, 0.13, 0.26), k);
    let at = mix(vec3<f32>(-0.14, 0.03, 0.07), vec3<f32>(0.10, 0.03, 0.07), k);
    var l = night(eye, at, screen_08(0));
    l.fov = 0.5;
    l.roll = -0.06;
    l.aperture = 0.18;
    l.haze = 0.15;
    return l;
}

// The light it is lit by: an amber tube above and behind, out of frame.
fn screen_08(k: i32) -> Screen {
    return Screen(vec3<f32>(0.05, 0.3, -0.25), normalize(vec3<f32>(0.0, -0.3, 1.0)), vec3<f32>(0.0, 1.0, 0.0), vec2<f32>(0.12, 0.09), P3, 0, 1.0, 1.4);
}

fn decal_08(p: vec3<f32>, m: f32) -> vec4<f32> { return model_m_decal(p - vec3<f32>(0.0, 0.0, 0.1), m); }

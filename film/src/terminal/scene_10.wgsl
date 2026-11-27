// Scene 10: END. The VT100 square on, close: the name, the years, the
// cursor blinking on the beat, until the tube is switched off to a dot.

fn map_10(p: vec3<f32>) -> vec2<f32> { return vt100_desk(p); }

fn look_10() -> Look {
    let k = ease(0.0, 4.0);
    let s = screen_10(0);
    let eye = mix(vec3<f32>(-0.069, 0.25, 0.50), vec3<f32>(-0.069, 0.25, 0.46), k);
    var l = night(eye, vec3<f32>(-0.069, 0.25, 0.138), s);
    l.fov = 0.5;
    l.aperture = 0.02;
    l.haze = 0.1;
    return l;
}

fn screen_10(k: i32) -> Screen { return vt100_screen(0, 1.0); }

fn decal_10(p: vec3<f32>, m: f32) -> vec4<f32> { return vt100_desk_decal(p, m); }

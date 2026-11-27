// Scene 06: THE VT100. Low and from the left, just over the desk, the lamp
// and the window behind it; then a macro on the glass, the camera sliding
// with the cursor as the name is typed in double-size letters.

fn map_06(p: vec3<f32>) -> vec2<f32> { return vt100_desk(p); }

fn look_06() -> Look {
    let s = screen_06(0);
    var l: Look;
    if (BAR < 4.0) {
        let k = ease(0.0, 4.0);
        let eye = mix(vec3<f32>(-0.55, 0.12, 0.75), vec3<f32>(-0.42, 0.14, 0.58), k);
        l = night(eye, vec3<f32>(-0.02, 0.20, 0.05), s);
        l.fov = 0.7;
    } else {
        let k = glide(4.0, 8.0);
        // the name's line is at y 0.258 on the glass, its letters from
        // x -0.15 (T) to 0 (the cursor after E)
        let eye = mix(vec3<f32>(-0.13, 0.262, 0.30), vec3<f32>(-0.045, 0.262, 0.30), k);
        let at = mix(vec3<f32>(-0.12, 0.258, 0.138), vec3<f32>(-0.035, 0.258, 0.138), k);
        l = night(eye, at, s);
        l.fov = 0.45;
        l.aperture = 0.15;
        l.haze = 0.1;
    }
    return l;
}

fn screen_06(k: i32) -> Screen { return vt100_screen(0, 1.0); }

fn decal_06(p: vec3<f32>, m: f32) -> vec4<f32> { return vt100_desk_decal(p, m); }

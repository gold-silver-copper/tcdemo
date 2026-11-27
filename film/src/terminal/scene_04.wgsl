// Scene 04: THE PET 2001. From high over its deck (the datasette, the
// keypad, the leaning screen) craning down to its screen as the program
// runs and the name fills it.

const PET_AT: vec3<f32> = vec3<f32>(0.0, 0.0, -0.05);

fn map_04(p: vec3<f32>) -> vec2<f32> {
    return un(lab(p, 1.4, 0.55, NO_CHAIR), pet(p - PET_AT, 40.0));
}

fn look_04() -> Look {
    let k = ease(0.0, 8.0);
    let eye = mix(vec3<f32>(0.39, 0.72, 0.64), vec3<f32>(-0.08, 0.455, 0.41), k);
    let at = mix(vec3<f32>(0.0, 0.17, -0.03), vec3<f32>(0.0, 0.23, -0.05), k);
    var l = night(eye, at, screen_04(0));
    l.fov = 0.6;
    l.haze = 0.4;
    return l;
}

fn screen_04(k: i32) -> Screen { return placed(pet_screen(0, 1.0), PET_AT, 0.0); }

fn decal_04(p: vec3<f32>, m: f32) -> vec4<f32> { return pet_decal(p - PET_AT, m); }

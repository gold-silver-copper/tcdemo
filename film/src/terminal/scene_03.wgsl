// Scene 03: THE ADM-3A. Its clamshell in profile against the lamp and the
// blinds; then close on its face, vi's cursor walking on H J K L.

const ADM_AT: vec3<f32> = vec3<f32>(0.0, 0.0, 0.05);

fn map_03(p: vec3<f32>) -> vec2<f32> {
    return un(lab(p, 1.4, 0.55, NO_CHAIR), adm3a(p - ADM_AT, 40.0));
}

fn look_03() -> Look {
    var eye: vec3<f32>;
    var at: vec3<f32>;
    var fov = 0.6;
    if (BAR < 4.0) {
        let k = ease(0.0, 4.0);
        eye = mix(vec3<f32>(0.73, 0.30, 0.39), vec3<f32>(0.70, 0.28, 0.48), k);
        at = mix(vec3<f32>(0.0, 0.17, 0.05), vec3<f32>(0.0, 0.19, 0.07), k);
    } else {
        let k = ease(4.0, 8.0);
        eye = mix(vec3<f32>(-0.08, 0.34, 0.60), vec3<f32>(0.06, 0.33, 0.57), k);
        at = vec3<f32>(0.0, 0.21, 0.09);
        fov = 0.55;
    }
    var l = night(eye, at, screen_03(0));
    l.fov = fov;
    l.haze = 0.4;
    return l;
}

fn screen_03(k: i32) -> Screen { return placed(adm3a_screen(0, 1.0), ADM_AT, 0.0); }

fn decal_03(p: vec3<f32>, m: f32) -> vec4<f32> { return adm3a_decal(p - ADM_AT, m); }

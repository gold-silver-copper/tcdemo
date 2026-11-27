// Scene 09: THE COLLECTIVE. Every machine in the order the film met them,
// left to right: the Teletype and the Tek standing at the long desk's end,
// then the ADM-3A, the 3278, the VT100, the PET, the VT220. One track
// past them all at their screens' height, then a pull back to see them
// together, every screen saying the name.

const W_ASR: vec3<f32> = vec3<f32>(-3.05, -0.74, 0.05);
const W_TEK: vec3<f32> = vec3<f32>(-2.30, -0.74, 0.0);
const W_ADM: vec3<f32> = vec3<f32>(-1.30, 0.0, 0.0);
const W_PET: vec3<f32> = vec3<f32>(0.68, 0.0, 0.03);
const W_IBM: vec3<f32> = vec3<f32>(-0.65, 0.0, -0.15);
const W_IBM_KB: vec3<f32> = vec3<f32>(-0.65, 0.0, 0.30);
const W_VT100: vec3<f32> = vec3<f32>(0.0, 0.0, -0.08);
const W_VT220: vec3<f32> = vec3<f32>(1.32, 0.0, -0.12);
const W_LK201: vec3<f32> = vec3<f32>(1.32, 0.0, 0.17);

fn map_09(p: vec3<f32>) -> vec2<f32> {
    var res = lab(p, 1.75, 0.45, NO_CHAIR);
    res = un(res, asr33(local(p, W_ASR, 0.30), 7));
    res = un(res, tek4014(local(p, W_TEK, 0.25), 45.0));
    res = un(res, adm3a(p - W_ADM, 41.0));
    res = un(res, pet(p - W_PET, 42.0));
    res = un(res, ibm3278(p - W_IBM, 44.0));
    res = un(res, ibm_kb(p - W_IBM_KB));
    res = un(res, vt100(p - W_VT100, 40.0));
    res = un(res, vt100_kb(p - W_VT100 - VT100_KB_AT));
    res = un(res, vt220(p - W_VT220, 43.0));
    res = un(res, lk201(p - W_LK201));
    return res;
}

fn look_09() -> Look {
    let t = glide(0.0, 8.0);
    let track = vec3<f32>(mix(-3.05, 1.35, t), 0.32, 1.25);
    let k = ease(8.0, 12.0);
    let eye = mix(track, vec3<f32>(-0.65, 0.60, 4.20), k);
    let at = mix(vec3<f32>(track.x + 0.25, 0.15, -0.10), vec3<f32>(-0.65, 0.0, -0.20), k);
    var l = night(eye, at, screen_09(0));
    // the glow from the screen nearest the camera on the track
    // (screens left to right: the ADM-3A 1, 3278 4, VT100 0, PET 2, VT220 3)
    var order = array<i32, 5>(1, 4, 0, 2, 3);
    let near = clamp(i32(round((track.x + 1.3) / 0.65)), 0, 4);
    let s = screen_09(select(order[near], 0, k > 0.5));
    l.glow_pos = s.c + s.n * 0.03;
    l.glow_dir = s.n;
    l.glow_col = s.phos * 0.25;
    l.fov = mix(0.62, 0.72, k);
    l.aperture = mix(0.03, 0.015, k);
    l.haze = 0.5;
    return l;
}

fn screen_09(k: i32) -> Screen {
    switch k {
        case 0: { return placed(vt100_screen(0, 1.0), W_VT100, 0.0); }
        case 1: { return placed(adm3a_screen(1, 1.0), W_ADM, 0.0); }
        case 2: { return placed(pet_screen(2, 1.0), W_PET, 0.0); }
        case 3: { return placed(vt220_screen(3, 1.0), W_VT220, 0.0); }
        case 4: { return placed(ibm3278_screen(4, 1.0), W_IBM, 0.0); }
        default: { return placed(tek_screen(1.0), W_TEK, 0.25); }
    }
}

fn decal_09(p: vec3<f32>, m: f32) -> vec4<f32> {
    var d = vec4<f32>(0.0);
    if (p.x < -1.9) {
        d += asr_decal(local(p, W_ASR, 0.30), m, 7) + tek_decal(local(p, W_TEK, 0.25), m);
    } else if (p.x < -0.98) {
        d += adm3a_decal(p - W_ADM, m);
    } else if (p.x < -0.32) {
        d += ibm3278_decal(p - W_IBM, m) * select(1.0, 0.0, m > 29.5 && m < 31.5)
            + ibm3278_decal(p - W_IBM_KB, m) * select(0.0, 1.0, m > 29.5 && m < 31.5);
    } else if (p.x < 0.34) {
        d += vt100_decal(p - W_VT100, m) + vt100_kb_decal(p - W_VT100 - VT100_KB_AT, m);
    } else if (p.x < 1.0) {
        d += pet_decal(p - W_PET, m);
    } else {
        d += vt220_decal(p - W_VT220, m) + lk201_decal(p - W_LK201, m);
    }
    return vec4<f32>(d.xyz, min(d.w, 1.0));
}

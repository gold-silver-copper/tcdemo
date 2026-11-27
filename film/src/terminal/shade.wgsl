// The march and the light: a dark room lit by a key (a window, a lamp
// off frame) and by the screens themselves. Haze in the air glows where
// the screen's light passes. Writes linear light, and the hit distance in
// alpha for the depth of field.
//
// Every function here is inlined by the GPU's compiler, map() with it, so
// map() is called from four places only (the march, the normal, the
// shadow, the occlusion), each in a loop: a bigger shader stops building.
//
// SHADOWS: a pipeline may build it without the soft shadows (the dub
// stage, which must keep time): the film's has them.
override SHADOWS: bool = true;

fn march_n(ro: vec3<f32>, rd: vec3<f32>, far: f32, steps: i32) -> vec2<f32> {
    var t = 0.0;
    var m = -1.0;
    for (var i = 0; i < steps; i++) {
        let h = map(ro + rd * t);
        if (h.x < 0.00025 * t + 0.00015) { m = h.y; break; }
        t += h.x * 0.9;
        if (t > far) { break; }
    }
    return vec2<f32>(t, m);
}

// The normal from four samples on a tetrahedron, in a loop (one map()).
fn calc_normal(p: vec3<f32>, t: f32) -> vec3<f32> {
    let h = 0.0004 + 0.0004 * t;
    var n = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let e = 0.5773 * (2.0 * vec3<f32>(f32(((i + 3) >> 1) & 1), f32((i >> 1) & 1), f32(i & 1)) - 1.0);
        n += e * map(p + e * h).x;
    }
    return normalize(n);
}

// A soft shadow toward a light: the penumbra from how near the ray
// passes to things. Small steps, so a wide penumbra does not band.
fn soft_shadow(ro: vec3<f32>, rd: vec3<f32>, far: f32, k: f32) -> f32 {
    var res = 1.0;
    // a start dithered by the pixel: what banding is left becomes grain
    var t = 0.005 + hash(ro * 1731.0 + vec3<f32>(T)) * 0.008;
    for (var i = 0; i < 64; i++) {
        let h = map(ro + rd * t).x;
        res = min(res, k * h / t);
        t += clamp(h, 0.003, 0.06);
        if (res < 0.01 || t > far) { break; }
    }
    res = clamp(res, 0.0, 1.0);
    return res * res * (3.0 - 2.0 * res);
}

fn ao(p: vec3<f32>, n: vec3<f32>) -> f32 {
    var occ = 0.0;
    var w = 1.0;
    for (var i = 1; i <= 5; i++) {
        let h = 0.006 + 0.018 * f32(i);
        occ += w * (h - map(p + n * h).x);
        w *= 0.72;
    }
    return clamp(1.0 - 3.0 * occ, 0.0, 1.0);
}

// What polished things reflect when a reflection finds nothing: the dark
// room, the window's soft square of light and the screen's glow.
fn env(rd: vec3<f32>, l: Look) -> vec3<f32> {
    var c = l.amb * (0.6 + 0.4 * rd.y);
    c += l.key_col * pow(max(dot(rd, l.key), 0.0), 24.0) * 3.0;
    let g = normalize(l.glow_pos - l.eye);
    c += l.glow_col * pow(max(dot(rd, g), 0.0), 40.0) * 0.6;
    return c;
}

// A surface's light: the key and the screen's glow (both shadowed on the
// first bounce, one shadow call in a loop), the room's ambient, its
// reflection of the room, its own glow.
fn light(p: vec3<f32>, rd: vec3<f32>, n: vec3<f32>, mt: Mat, l: Look, first: bool) -> vec3<f32> {
    let v = -rd;
    let spec_pow = mix(800.0, 12.0, mt.rough);
    let f0 = mix(vec3<f32>(0.04), mt.albedo, mt.metal);
    let fres = f0 + (1.0 - f0) * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    var occ = 1.0;
    if (first) { occ = ao(p, n); }
    var c = vec3<f32>(0.0);
    for (var i = 0; i < 2; i++) {
        var dir = l.key;
        var col = l.key_col;
        // the lamp is near: what shades its light is near too, not the room
        var far = 1.5;
        var k = 8.0;
        if (i == 1) {
            let gv = l.glow_pos - p;
            let gd = length(gv);
            dir = gv / gd;
            let front = max(dot(-dir, l.glow_dir), 0.0);
            col = l.glow_col * front / (1.0 + gd * gd * 8.0);
            far = gd - 0.05;
            k = 12.0;
        }
        let ndl = max(dot(n, dir), 0.0);
        if (ndl <= 0.0 || dot(col, col) <= 0.0) { continue; }
        var sh = 1.0;
        if (first && SHADOWS) { sh = soft_shadow(p + n * 0.004, dir, far, k); }
        let h = normalize(dir + v);
        c += mt.albedo * (1.0 - mt.metal) * col * ndl * sh;
        c += col * pow(max(dot(n, h), 0.0), spec_pow) * fres * sh * (spec_pow * 0.04 + 1.0) * 0.25;
    }
    c += mt.albedo * (1.0 - mt.metal) * l.amb * (0.5 + 0.5 * n.y) * occ;
    let blur = mix(1.0, 0.25, mt.rough);
    c += env(reflect(rd, n), l) * fres * blur * occ * (0.4 + 0.6 * mt.clear + mt.metal);
    return c + mt.glow;
}

// A point light in fog: the light scattered along the ray (the closed
// form of its integral), softened so a ray passing close to it sees a
// glow, not a spark.
fn fog_point(ro: vec3<f32>, rd: vec3<f32>, dist: f32, at: vec3<f32>) -> f32 {
    let q = ro - at;
    let b = dot(rd, q);
    let c = dot(q, q);
    let r = sqrt(max(c - b * b, 0.0) + 0.0049);
    return (atan((dist + b) / r) - atan(b / r)) / r;
}

// The light the haze scatters toward the eye along the ray: the glowing
// screen as nine points over its face, a little out in front of it, and
// the key's beam where the ray looks toward it.
fn haze(ro: vec3<f32>, rd: vec3<f32>, dist: f32, l: Look) -> vec3<f32> {
    let s = screen(0);
    let rt = normalize(cross(s.up, s.n));
    var fog = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let at = l.glow_pos + s.n * 0.04 + rt * f32(i) * 0.7 * s.half.x + s.up * f32(j) * 0.7 * s.half.y;
            fog += fog_point(ro, rd, dist, at);
        }
    }
    // a screen turned away from the eye lights no haze before it
    let facing = smoothstep(-0.05, 0.2, dot(normalize(ro - l.glow_pos), l.glow_dir));
    var out = l.glow_col * fog * 0.0016 * facing;
    out += l.key_col * 0.0003 * min(dist, 8.0) * (0.2 + pow(max(dot(rd, l.key), 0.0), 6.0) * 3.0);
    return out * l.haze;
}

fn camera(l: Look, fc: vec2<f32>, res: vec2<f32>) -> vec3<f32> {
    let uv = (fc - 0.5 * res) / res.y * vec2<f32>(1.0, -1.0);
    let fw = normalize(l.at - l.eye);
    let rt0 = normalize(cross(fw, vec3<f32>(0.0, 1.0, 0.0)));
    let up0 = cross(rt0, fw);
    let rt = rt0 * cos(l.roll) + up0 * sin(l.roll);
    let up = cross(rt, fw);
    return normalize(fw * (0.5 / tan(l.fov * 0.5)) + uv.x * rt + uv.y * up);
}

// The ray and, off a glossy desk or floor, its one reflection: the same
// march, normal and light in a loop of two.
fn render(fc: vec2<f32>) -> vec4<f32> {
    let l = look();
    EYE = l.eye;
    PIX = 2.0 * tan(l.fov * 0.5) / u.res.y;
    let rd0 = camera(l, fc, u.res);
    var ro = l.eye;
    var rd = rd0;
    var weight = vec3<f32>(1.0);
    var c = vec3<f32>(0.0);
    var dist = 40.0;
    for (var bounce = 0; bounce < 2; bounce++) {
        let first = bounce == 0;
        let h = march_n(ro, rd, select(12.0, 40.0, first), select(90, 200, first));
        if (h.y < 0.0) {
            c += weight * env(rd, l) * select(0.5, 0.3, first);
            break;
        }
        let p = ro + rd * h.x;
        if (first) { dist = h.x; }
        let n = calc_normal(p, h.x);
        if (h.y >= 39.5 && h.y < 49.5) {
            // a screen's glass: what the tube shows, and the room on it
            let s = screen(i32(h.y - 39.5));
            let fres = 0.04 + 0.5 * pow(1.0 - max(dot(n, -rd), 0.0), 5.0);
            let glass = vec3<f32>(0.022, 0.026, 0.024);
            var g = crt_light(s, p) + glass * (l.amb * 4.0 + l.key_col * 0.06);
            g += env(reflect(rd, n), l) * fres;
            g += l.key_col * pow(max(dot(n, normalize(l.key - rd)), 0.0), 600.0) * 0.8;
            c += weight * g;
            break;
        }
        var mt = material_base(h.y, p);
        let dec = decal(p, h.y);
        mt.albedo = mix(mt.albedo, dec.xyz, dec.w);
        c += weight * light(p, rd, n, mt, l, first);
        // glossy desks and floors: one bounce, the screens in them
        if (mt.clear <= 0.55 || !first) { break; }
        let fres = (0.04 + 0.96 * pow(1.0 - max(dot(n, -rd), 0.0), 5.0)) * mt.clear;
        weight *= fres * (1.0 - mt.rough * 0.8);
        ro = p + n * 0.003;
        rd = reflect(rd, n);
    }
    c += haze(l.eye, rd0, dist, l);
    // a pixel gone wrong (not finite) would spread through the glow to
    // the whole frame: it is black instead
    let ok = all(abs(c) < vec3<f32>(1e6));
    return vec4<f32>(select(vec3<f32>(0.0), c * l.exposure, ok), dist);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    clock();
    return render(frag.xy);
}

//! The sun's view for a shadow map: finite whatever the sun, the ball it
//! is asked for inside the map, and whole texels as the ball moves.
#![allow(clippy::unwrap_used, clippy::panic)]

use glam::Vec3;
use gpu::shadow::{Seen, cascades, sun_view};

/// Where a world point lands: x and y on the map, and depth.
fn on_map(m: glam::Mat4, p: Vec3) -> Vec3 {
    m.project_point3(p)
}

/// A sun straight overhead (and straight under foot, and low on every
/// side) gives a finite view, and the ball it is asked for lands inside
/// the map, nearer the sun first.
#[test]
fn every_sun_gives_a_finite_view_holding_its_ball() {
    let centre = Vec3::new(120.0, 30.0, -40.0);
    for toward in [
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::new(0.0, 1.0, 1e-7),
        Vec3::new(1.0, 0.2, 0.0),
        Vec3::new(-0.3, 0.9, 0.3),
        Vec3::new(0.0, 0.01, -1.0),
    ] {
        let sun = sun_view(centre, toward, 50.0, 1024, 500.0);
        assert!(sun.view_proj.is_finite(), "{toward}");
        let dir = toward.normalize();
        // Across the ball: its middle in the map's middle.
        let mid = on_map(sun.view_proj, centre);
        assert!(mid.x.abs() < 0.01 && mid.y.abs() < 0.01, "{toward}: {mid}");
        // The ball's sun side is nearer than its far side, both in 0..1.
        let near = on_map(sun.view_proj, centre + dir * 49.0).z;
        let far = on_map(sun.view_proj, centre - dir * 49.0).z;
        assert!(
            (0.0..near).contains(&0.0) && near < far && far <= 1.0,
            "{toward}: {near} {far}"
        );
        // A caster up to the reach beyond the ball toward the sun is in it.
        let caster = on_map(sun.view_proj, centre + dir * 540.0).z;
        assert!((0.0..=1.0).contains(&caster), "{toward}: {caster}");
        // A point on the ball's edge across the sun is on the map's edge.
        let side = dir.any_orthonormal_vector();
        let edge = on_map(sun.view_proj, centre + side * 50.0);
        assert!(
            (edge.truncate().length() - 1.0).abs() < 0.02,
            "{toward}: {edge}"
        );
    }
}

/// A ball that moves a little moves the map by whole texels: a fixed
/// point of the world lands on the map a whole number of texels from
/// where it did (2 / 1024 of the map's width each).
#[test]
fn the_view_moves_by_whole_texels() {
    let toward = Vec3::new(0.4, 0.8, 0.2);
    let fixed = Vec3::new(10.0, 0.0, 10.0);
    let first = sun_view(Vec3::ZERO, toward, 64.0, 1024, 100.0);
    assert!((first.texel - 0.125).abs() < 1e-6, "{}", first.texel);
    let was = on_map(first.view_proj, fixed);
    for k in 1..40 {
        let centre = Vec3::new(k as f32 * 0.0137, 0.0, k as f32 * -0.021);
        let now = on_map(sun_view(centre, toward, 64.0, 1024, 100.0).view_proj, fixed);
        for (a, b) in [(was.x, now.x), (was.y, now.y)] {
            let texels = (a - b) / (2.0 / 1024.0);
            assert!(
                (texels - texels.round()).abs() < 0.02,
                "moved {texels} texels"
            );
        }
    }
}

/// Cascades hold their slices of the eye's view: a point on each slice's
/// far edge, at a corner of the view, lands on that cascade's map; each
/// is wider than the one before.
#[test]
fn each_cascade_holds_its_slice() {
    let (pos, forward) = (
        Vec3::new(0.0, 2.0, 0.0),
        Vec3::new(0.3, -0.1, -1.0).normalize(),
    );
    let (fov, aspect) = (1.0f32, 16.0 / 9.0);
    let splits = [20.0, 80.0, 320.0];
    let seen = Seen {
        pos,
        forward,
        fov_y: fov,
        aspect,
        near: 0.1,
    };
    let suns = cascades(seen, splits, Vec3::new(0.2, 1.0, 0.1), 2048, 1000.0);
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward);
    let t = (fov * 0.5).tan();
    for (sun, far) in suns.iter().zip(splits) {
        let corner = pos + (forward + right * t * aspect + up * t) * far;
        let p = on_map(sun.view_proj, corner);
        assert!(
            p.x.abs() <= 1.0 && p.y.abs() <= 1.0 && (0.0..=1.0).contains(&p.z),
            "{far}: {p}"
        );
    }
    assert!(suns[0].texel < suns[1].texel && suns[1].texel < suns[2].texel);
}

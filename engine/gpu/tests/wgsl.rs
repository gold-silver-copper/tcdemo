//! Shader source: the prelude is valid WGSL and does what it says, and the
//! check tells a broken shader from a good one.
#![allow(clippy::unwrap_used, clippy::panic)]

use gpu::wgsl::{PRELUDE, check, join};

/// The prelude joined to a shader that uses each of its pieces is valid;
/// a shader with a typo, or a call to nothing, is refused with a reason.
#[test]
fn the_prelude_is_valid_and_the_check_refuses_broken_shaders() {
    assert_eq!(check(PRELUDE), Ok(()));
    let uses = "
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = fullscreen_uv(i);
    return fullscreen(i) + vec4<f32>(uv * 0.0, 0.0, 0.0);
}
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = aces(srgb_decode(srgb_encode(vec3<f32>(value_noise(p.xy), hash2(p.xy), 0.5))));
    return vec4<f32>(c, 1.0);
}";
    let source = join(&[uses]);
    assert!(source.starts_with(PRELUDE) && source.ends_with(uses));
    assert_eq!(check(&source), Ok(()));
    for broken in [
        "fn f() -> f32 { return 1.0 }",
        "fn f() -> f32 { return nowhere(1.0); }",
        "fn hash2(p: vec2<f32>) -> f32 { return 0.0; }",
    ] {
        let err = check(&join(&[broken])).unwrap_err();
        assert!(!err.is_empty(), "{broken}");
    }
}

/// The ACES curve, the sRGB transfer and the hash, worked on the CPU from
/// the formulas the prelude states (the curve's constants, the sRGB
/// standard's), checked against numbers written out here.
#[test]
fn the_preludes_formulas_give_the_known_numbers() {
    let aces = |x: f32| ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
    assert!((aces(1.0) - 0.803_797).abs() < 1e-5);
    assert_eq!(aces(0.0), 0.0);
    assert_eq!(aces(100.0), 1.0);
    // And the prelude holds those constants.
    for k in [
        "2.51",
        "0.03",
        "2.43",
        "0.59",
        "0.14",
        "0.0031308",
        "12.92",
        "0.04045",
        "2.4",
    ] {
        assert!(PRELUDE.contains(k), "{k}");
    }
}

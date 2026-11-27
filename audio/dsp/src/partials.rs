//! Partial tables of real instruments, for [`crate::Modal::tuned`]: each
//! entry is `(frequency ratio, amplitude, t60 seconds)` for a note whose
//! lowest partial rings about two seconds. Scale the t60s to taste.

/// A church bell: hum, prime, tierce (the minor third that makes a bell
/// sound like a bell), quint, nominal and the upper partials.
pub const BELL: [(f32, f32, f32); 7] = [
    (0.5, 0.6, 6.0),
    (1.0, 1.0, 4.0),
    (1.2, 0.7, 3.0),
    (1.5, 0.4, 2.5),
    (2.0, 0.6, 2.0),
    (2.5, 0.3, 1.4),
    (3.0, 0.25, 1.0),
];

/// A free bar (glockenspiel, celesta-like): Euler–Bernoulli modes
/// 1 : 2.756 : 5.404 : 8.933.
pub const FREE_BAR: [(f32, f32, f32); 4] = [
    (1.0, 1.0, 2.0),
    (2.756, 0.5, 1.0),
    (5.404, 0.25, 0.5),
    (8.933, 0.12, 0.25),
];

/// A marimba bar, undercut so its overtones sit at 4 and 10 times the
/// fundamental; short and woody.
pub const MARIMBA: [(f32, f32, f32); 3] = [(1.0, 1.0, 0.9), (3.99, 0.35, 0.3), (9.9, 0.1, 0.12)];

/// A vibraphone bar: tuned 1 : 4 : 10 like a marimba but metal, ringing long.
pub const VIBES: [(f32, f32, f32); 3] = [(1.0, 1.0, 4.0), (4.0, 0.3, 1.5), (10.0, 0.08, 0.6)];

/// An ideal drum membrane (zeros of the Bessel functions): inharmonic, low.
pub const MEMBRANE: [(f32, f32, f32); 6] = [
    (1.0, 1.0, 0.6),
    (1.594, 0.6, 0.45),
    (2.136, 0.45, 0.35),
    (2.296, 0.35, 0.3),
    (2.653, 0.25, 0.25),
    (2.918, 0.2, 0.2),
];

/// A woodblock: two strong, quickly damped modes.
pub const WOODBLOCK: [(f32, f32, f32); 3] = [(1.0, 1.0, 0.08), (2.43, 0.6, 0.05), (4.2, 0.2, 0.03)];

/// The harmonic series with 1/k amplitudes, for organ-like additive tones.
pub const HARMONIC: [(f32, f32, f32); 8] = [
    (1.0, 1.0, 2.0),
    (2.0, 0.5, 1.8),
    (3.0, 0.333, 1.6),
    (4.0, 0.25, 1.4),
    (5.0, 0.2, 1.2),
    (6.0, 0.167, 1.0),
    (7.0, 0.143, 0.9),
    (8.0, 0.125, 0.8),
];

/// How strongly a mallet whose contact lasts `contact` seconds excites a
/// mode at `freq` Hz (0..1): the spectrum of a half-sine force pulse. A
/// soft mallet (long contact) leaves out the high modes; scale each mode's
/// amplitude by it.
pub fn mallet(freq: f32, contact: f32) -> f32 {
    let contact = contact.max(0.0);
    let x = 2.0 * freq * contact;
    // |F(f)| of a half-sine pulse of length T, normalised to 1 at f = 0:
    // cos(π f T) / (1 - (2 f T)²).
    let d = 1.0 - x * x;
    if d.abs() < 1e-4 {
        return std::f32::consts::FRAC_PI_4;
    }
    ((std::f32::consts::PI * freq * contact).cos() / d)
        .abs()
        .min(1.0)
}

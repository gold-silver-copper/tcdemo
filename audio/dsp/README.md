# dsp

The building blocks of sound. Every program that makes audio (the shared
instruments, the apps, the games) builds its own instruments from
these parts. It uses only std.

Every block:
- works in `f32` at a sample rate you give it (`rate`, Hz), so it sounds the
  same at 44.1, 48 or 96 kHz;
- takes or makes one sample per call and **never allocates while
  processing** (buffers are made when the block is built);
- is deterministic: anything random takes a seed and repeats exactly.

| Module | Blocks | What for |
|---|---|---|
| `osc` | `Phase` (one phase read as any wave), `Osc` + `Wave::{Sine, Saw, Square, Pulse, Triangle}`, `Wavetable`, `saw`/`square`/`pulse`/`triangle`/`blep`/`blamp`, `sin_turns` | Band-limited (PolyBLEP) classic waves; wavetables with one table per octave (mip levels) so no note aliases; a cheap accurate sine |
| `noise` | `White`, `Pink`, `Brown` | Seeded noise: flat, -3 dB/octave, -6 dB/octave |
| `env` | `Adsr`, `Decay`, `Segments<N>` | ADSR (linear or exponential, retimable, readable level), a one-multiply struck decay, and a line envelope through up to N points, timed to the sample |
| `filter` | `Biquad` (low/high/band-pass, notch, allpass, peak, low/high shelf; `gain_at`), `OnePole`, `Svf` | RBJ biquads in double precision; a state-variable filter whose cutoff can move every sample and gives every mode at once |
| `smooth` | `Smoother`, `coef`, `lerp` | Parameter glides that never click |
| `delay` | `Line` (linear and cubic taps), `Comb`, `Allpass`, `PingPong` | Delay lines read at fractional delays and what is built from them |
| `reverb` | `Reverb` | A 16-line feedback delay network with diffusion, wandering lines and a set decay time |
| `plate` | `Plate`, `Spring` | Dattorro's plate (dense, bright, modulated tank) and a two-spring tank whose echoes chirp; no convolution |
| `formant` | `Formant` | Three resonances set to a vowel (a e i o u, morphing), for talking and wah sounds |
| `modulate` | `Chorus<N>`, `Flanger`, `Phaser<N>`, `Rotary` | The classic sweeping effects, and a rotating speaker for the organ |
| `tape` | `Tape` | Wow, flutter, hiss, saturation and lost top end |
| `crush` | `Crusher` | Fewer bits and a held-sample rate, for lo-fi |
| `voice` | `Voices<N>`, `Steal` | Which of N voices plays each note: reuse, then free, then steal (oldest or quietest; fading voices first) |
| `amp` | `Amp`, `Cab` | A high-gain guitar amp (tight boost, three oversampled asymmetric stages, tone stack, power stage) and a 4×12 cabinet made of filters, no impulse response |
| `guitar` | `Guitar`, `Patch`, `Rig`, `Voicing` | The metal guitar chain: a pool of strings into an amp and cab per take, palm-muted by note length, tremolo picking, strummed chords, slides and vibrato, and double-tracking (two takes a few ms and cents apart, each through its own rig, panned apart) |
| `master` | `Master`, `MasterSettings` | The last stage of a mix: DC block, low cut, low shelf, glue compressor, a loudness ride that holds through silences, and the limiter |
| `drum` | `Kick`, `Snare`, `Cymbal` (`hat`, `crash`, `ride`) | Punchy kick (pitch-drop sine, click, drive; toms when tuned up), snare with head modes, wires and crack, metallic cymbals and hats with choke |
| `slice` | `onsets`, `Slicer`, `Stretch` | Breakbeat tools: find the hits in a loop (at load time), play click-free slices forward or reversed at any speed, stretch tempo without changing pitch |
| `instrument` | `Harpsichord`, `Organ`, `Choir<N>`, `Pad` | Ready voices: quill-plucked 8'+4' strings with soundboard and damper; nine drawbars with click and percussion; a choir of N detuned singers through drifting vowels; a dark breathing supersaw pad |
| `string` | `KsString` | A Karplus-Strong waveguide string, tuned to a fraction of a sample, ringing as long as asked at any pitch; pluck it, pick it at a place on the string, or drive it |
| `modal` | `Modal<N>` | N decaying resonances (exact phasors in double precision): bells, bars, plates, bodies; strike, damp, bend, read the level |
| `partials` | `BELL`, `FREE_BAR`, `MARIMBA`, `VIBES`, `MEMBRANE`, `WOODBLOCK`, `HARMONIC`, `mallet` | Partial tables of real instruments for `Modal::tuned`, and a mallet's contact spectrum |
| `fm` | `FmPair` | A modulator and carrier operator, with modulator feedback |
| `grain` | `Granular<N>` | Up to N Hann-windowed grains scheduled over any buffer, with position, spread, length, density, pitch and stereo width |
| `shape` | `soft`, `soft_knee`, `fold` | Soft clipping (a cheap tanh), a limiter curve linear below its knee, and a wavefolder |
| `oversample` | `Oversampler` | Runs a nonlinearity at 4× the rate so distortion doesn't alias |
| `dynamics` | `Comp`, `Limiter`, `Leveler` | A compressor's gain computer; a look-ahead master limiter that never lets a sample past its ceiling; a slow loudness leveller |
| `pan` | `equal_power` | Panning that keeps loudness |
| `clock` | `Clock` | A tempo clock that says on which sample each step starts |
| (root) | `hz` | MIDI note to Hz |

## An instrument in ten lines

A plucky synth voice: a saw through a resonant low-pass whose cutoff
follows an envelope, into a room.

```rust
use dsp::{Adsr, Osc, Reverb, Svf, Wave, hz};

let rate = 48_000.0;
let (mut osc, mut filter) = (Osc::new(rate, Wave::Saw), Svf::new(rate, 800.0, 2.0));
let (mut amp, mut sweep) = (Adsr::new(rate, 0.005, 0.3, 0.4, 0.2), Adsr::new(rate, 0.001, 0.15, 0.0, 0.1));
let mut room = Reverb::new(rate);
amp.gate(true);
sweep.gate(true);
let out: Vec<(f32, f32)> = (0..rate as usize).map(|_| {
    filter.set(rate, 200.0 + 4000.0 * sweep.sample(), 2.0);
    let dry = filter.run(osc.next(hz(57.0))).low * amp.sample();
    let (l, r) = room.run(dry);
    (dry + 0.3 * l, dry + 0.3 * r)
}).collect();
```

## A metal guitar

```rust
use dsp::{Amp, Cab, KsString, hz};

let rate = 48_000.0;
let (mut amp, mut cab) = (Amp::new(rate), Cab::new(rate));
let mut string = KsString::new(rate, 30.0, hz(28.0), 1.5, 0.8, 1); // low E of a 7-string, dropped
string.pick(1.0, 0.1, 0.9);
let chug: Vec<f32> = (0..rate as usize / 4).map(|_| cab.run(amp.run(string.run(0.0)))).collect();
```

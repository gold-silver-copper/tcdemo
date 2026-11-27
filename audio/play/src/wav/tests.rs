//! What a WAV file written here is: a 44-byte header that tells the truth
//! about what follows, and every sample within half a step of what was given.

use super::*;
use std::path::PathBuf;

/// A path of this test's own in the temp dir, removed when dropped.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let file = format!("play-wav-{}-{name}.wav", std::process::id());
        let path = std::env::temp_dir().join(file);
        let _ = std::fs::remove_file(&path);
        Temp(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

/// Checks the header against the file's real length and gives the samples.
fn read(path: &Path) -> Vec<i16> {
    let bytes = std::fs::read(path).unwrap();
    assert!(bytes.len() >= 44, "a WAV file has a 44-byte header");
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(u32_at(&bytes, 4) as usize, bytes.len() - 8, "the RIFF size");
    assert_eq!(
        u32_at(&bytes, 40) as usize,
        bytes.len() - 44,
        "the data size"
    );
    assert_eq!(u32_at(&bytes, 16), 16, "a plain PCM format block");
    assert_eq!(u16_at(&bytes, 20), 1, "PCM");
    assert_eq!(u16_at(&bytes, 22), 2, "stereo");
    assert_eq!(u32_at(&bytes, 24), SR as u32);
    assert_eq!(u16_at(&bytes, 34), 16, "bits a sample");
    assert_eq!(u16_at(&bytes, 32), 4, "bytes a frame");
    assert_eq!(u32_at(&bytes, 28), SR as u32 * 4, "bytes a second");
    let (pairs, odd) = bytes[44..].as_chunks::<2>();
    assert!(odd.is_empty(), "whole 16-bit samples");
    pairs.iter().map(|b| i16::from_le_bytes(*b)).collect()
}

/// Samples in and around -1..1, the same for a seed every time.
fn noise(seed: u32, n: usize) -> Vec<f32> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(12_345);
    (0..n)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 8) as f32 / (1u32 << 24) as f32 * 3.0 - 1.5
        })
        .collect()
}

#[test]
fn a_file_reads_back_as_the_samples_given_within_half_a_step() {
    for seed in 0..8 {
        let t = Temp::new(&format!("round-{seed}"));
        let samples = noise(seed, 2 * (seed as usize * 37 + 1));
        write(&t.0, &samples).unwrap();
        let back = read(&t.0);
        assert_eq!(back.len(), samples.len());
        for (b, s) in back.iter().zip(&samples) {
            let want = s.clamp(-1.0, 1.0) * 32767.0;
            assert!(
                (f32::from(*b) - want).abs() <= 0.5,
                "{s} was written as {b}"
            );
        }
    }
}

#[test]
fn the_edges_of_the_range_and_what_is_past_them() {
    let t = Temp::new("edges");
    let given = [
        0.0,
        1.0,
        -1.0,
        7.5,
        -7.5,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    write(&t.0, &given).unwrap();
    // Full scale is symmetric (-32767, never -32768), past it is held at
    // it, and what is not a number is silence.
    assert_eq!(
        read(&t.0),
        [0, 32767, -32767, 32767, -32767, 32767, -32767, 0]
    );
}

#[test]
fn no_samples_is_a_header_alone() {
    let t = Temp::new("empty");
    write(&t.0, &[]).unwrap();
    assert!(read(&t.0).is_empty());
    assert_eq!(std::fs::metadata(&t.0).unwrap().len(), 44);
}

#[test]
fn written_in_pieces_it_is_the_file_written_whole() {
    let samples = noise(99, 1000);
    let (whole, pieces) = (Temp::new("whole"), Temp::new("pieces"));
    write(&whole.0, &samples).unwrap();
    let mut w = Writer::create(&pieces.0).unwrap();
    let mut rest = &samples[..];
    for cut in [0, 1, 2, 333, 0, 500] {
        let (now, later) = rest.split_at(cut);
        w.push(now).unwrap();
        rest = later;
    }
    w.push(rest).unwrap();
    w.finish().unwrap();
    assert_eq!(
        std::fs::read(&whole.0).unwrap(),
        std::fs::read(&pieces.0).unwrap()
    );
}

#[test]
fn create_writes_over_a_file_and_create_new_leaves_it() {
    let t = Temp::new("over");
    write(&t.0, &[0.5; 64]).unwrap();
    let before = std::fs::read(&t.0).unwrap();
    let refused = Writer::create_new(&t.0).err().map(|e| e.kind());
    assert_eq!(refused, Some(io::ErrorKind::AlreadyExists));
    assert_eq!(
        std::fs::read(&t.0).unwrap(),
        before,
        "the file is untouched"
    );

    write(&t.0, &[0.25; 2]).unwrap();
    assert_eq!(read(&t.0).len(), 2, "create starts the file over");

    let fresh = Temp::new("fresh");
    let mut w = Writer::create_new(&fresh.0).unwrap();
    w.push(&[-0.5, 0.5]).unwrap();
    w.finish().unwrap();
    assert_eq!(read(&fresh.0).len(), 2);
}

#[test]
fn a_path_that_cannot_be_made_is_an_error() {
    let nowhere = std::env::temp_dir().join("play-wav-no-such-dir/x/y.wav");
    assert!(write(&nowhere, &[0.0; 2]).is_err());
    assert!(Writer::create_new(&nowhere).is_err());
}

#[test]
fn samples_past_what_a_wav_holds_are_refused_whole() {
    let t = Temp::new("long");
    let mut w = Writer::create(&t.0).unwrap();
    // As if the file were one sample short of full: no test writes 8 GB.
    w.samples = MAX_SAMPLES - 1;
    assert!(w.push(&[0.5, 0.5]).is_err(), "two more do not fit");
    assert_eq!(w.samples, MAX_SAMPLES - 1, "none of them was counted");
    w.push(&[0.5]).unwrap();
    assert_eq!(w.samples, MAX_SAMPLES);
    assert!(w.push(&[0.5]).is_err());
    w.push(&[]).unwrap();
    drop(w);
    // Only the one sample that fitted reached the file.
    assert_eq!(std::fs::metadata(&t.0).unwrap().len(), 44 + 2);
}

#[test]
fn the_fullest_header_still_fits_its_32_bit_sizes() {
    let h = header(MAX_SAMPLES);
    let data = u64::from(u32_at(&h, 40));
    assert_eq!(data, MAX_SAMPLES * 2);
    assert_eq!(u64::from(u32_at(&h, 4)), data + 36);
}

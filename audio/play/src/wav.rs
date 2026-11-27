//! WAV files: 16-bit stereo at [`SR`], written whole or as the samples
//! arrive. A file is the other place sound leaves the program.

use crate::SR;
use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

/// The most samples one file holds: its sizes are 32-bit (about 6.7 hours of
/// stereo).
const MAX_SAMPLES: u64 = (u32::MAX as u64 - 36) / 2;

/// Saves interleaved stereo samples in -1..1.
pub fn write(path: &Path, samples: &[f32]) -> io::Result<()> {
    let mut w = Writer::create(path)?;
    w.push(samples)?;
    w.finish()
}

/// The 44-byte header of a file of `samples` samples (at most [`MAX_SAMPLES`]).
fn header(samples: u64) -> [u8; 44] {
    let rate = SR as u32;
    let data = u32::try_from(samples * 2).unwrap_or(u32::MAX - 36);
    let mut h = [0; 44];
    let fields: [&[u8]; 13] = [
        b"RIFF",
        &(36 + data).to_le_bytes(),
        b"WAVE",
        b"fmt ",
        &16u32.to_le_bytes(),
        &1u16.to_le_bytes(),
        &2u16.to_le_bytes(),
        &rate.to_le_bytes(),
        &(rate * 4).to_le_bytes(),
        &4u16.to_le_bytes(),
        &16u16.to_le_bytes(),
        b"data",
        &data.to_le_bytes(),
    ];
    let mut at = 0;
    for f in fields {
        if let Some(to) = h.get_mut(at..at + f.len()) {
            to.copy_from_slice(f);
        }
        at += f.len();
    }
    h
}

/// A WAV file written as the samples arrive; its lengths are filled in by
/// [`Writer::finish`].
pub struct Writer {
    file: BufWriter<File>,
    samples: u64,
}

impl Writer {
    pub fn create(path: &Path) -> io::Result<Writer> {
        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(&header(0))?;
        Ok(Writer { file, samples: 0 })
    }

    /// [`Writer::create`], but only where no file is: a file already at
    /// `path`, or made there by another at the same moment, is left as it
    /// is and this fails ([`io::ErrorKind::AlreadyExists`]).
    pub fn create_new(path: &Path) -> io::Result<Writer> {
        let file = File::options().write(true).create_new(true).open(path)?;
        let mut file = BufWriter::new(file);
        file.write_all(&header(0))?;
        Ok(Writer { file, samples: 0 })
    }

    /// Appends interleaved stereo samples in -1..1, each rounded to the
    /// nearest of the 65,536 steps. Samples that would make the file too
    /// long for a WAV are refused, and none of them is written.
    pub fn push(&mut self, samples: &[f32]) -> io::Result<()> {
        let total = self.samples + samples.len() as u64;
        if total > MAX_SAMPLES {
            return Err(io::Error::other(format!(
                "{} seconds is too long for a WAV file",
                total / 2 / SR as u64
            )));
        }
        for s in samples {
            let s = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            self.file.write_all(&s.to_le_bytes())?;
        }
        self.samples = total;
        Ok(())
    }

    /// Fills in the lengths and closes the file.
    pub fn finish(mut self) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&header(self.samples))?;
        self.file.flush()
    }
}

#[cfg(test)]
mod tests;

//! A PNG writer for RGBA pictures: the image rows in uncompressed deflate
//! blocks, which every PNG reader takes. Files are big; they are for checks
//! and shots. The one PNG writer of the workspace.

/// The CRC-32 step of one byte value (polynomial 0xEDB88320).
fn crc_of(n: u32) -> u32 {
    (0..8).fold(n, |c, _| {
        if c & 1 == 1 {
            (c >> 1) ^ 0xEDB8_8320
        } else {
            c >> 1
        }
    })
}

/// The CRC-32 steps of every byte value, worked out once.
fn crc_table() -> &'static [u32; 256] {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|n| crc_of(n as u32)))
}

fn crc32(bytes: &[u8]) -> u32 {
    let table = crc_table();
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        let i = usize::from((crc as u8) ^ b);
        crc = table.get(i).copied().unwrap_or(0) ^ (crc >> 8);
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 bytes is the most that cannot overflow `b` before the modulus.
    for run in bytes.chunks(5552) {
        for &x in run {
            a += u32::from(x);
            b += a;
        }
        (a, b) = (a % 65521, b % 65521);
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Result<(), String> {
    let len =
        u32::try_from(data.len()).map_err(|_| format!("a PNG chunk of {} bytes", data.len()))?;
    out.extend(len.to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = crc32(out.get(start..).unwrap_or_default());
    out.extend(crc.to_be_bytes());
    Ok(())
}

/// The PNG file of a `width`×`height` RGBA picture, rows top first. An
/// error when the bytes are not exactly the picture's (`width` × `height`
/// × 4) or it is too big for one PNG; never a file that says one size and
/// holds another.
pub fn encode(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let row = usize::try_from(width).ok().and_then(|w| w.checked_mul(4));
    let want = row.and_then(|r| r.checked_mul(usize::try_from(height).ok()?));
    let (Some(row), Some(want)) = (row, want) else {
        return Err(format!("a {width}x{height} picture is too big"));
    };
    if rgba.len() != want || width == 0 || height == 0 {
        return Err(format!(
            "a {width}x{height} RGBA picture is {want} bytes, not {}",
            rgba.len()
        ));
    }
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks(row) {
        raw.push(0); // No filter.
        raw.extend(line);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        z.extend(len.to_le_bytes());
        z.extend((!len).to_le_bytes());
        z.extend(*block);
    }
    z.extend(adler32(&raw).to_be_bytes());
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend(width.to_be_bytes());
    ihdr.extend(height.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]); // 8 bits, RGBA, deflate, no filter, no interlace.
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr)?;
    chunk(&mut out, b"IDAT", &z)?;
    chunk(&mut out, b"IEND", &[])?;
    Ok(out)
}

//! The sound and its report in one file: a 16-bit WAV that everything plays, with the report in a
//! chunk of its own that players pass over.

use crate::{RATE, Report};

/// The name of the chunk with the report, as JSON.
const REPORT: &[u8; 4] = b"thrm";

/// A stretch of sound as a WAV file, with what is known of it.
#[must_use]
pub fn write(frames: &[[f32; 2]], report: Option<&Report>) -> Vec<u8> {
    let told = report.and_then(|report| serde_json::to_vec(report).ok());
    let mut out = Vec::with_capacity(frames.len() * 4 + told.as_ref().map_or(0, Vec::len) + 64);
    out.extend(b"RIFF\0\0\0\0WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    for half in [1_u16, 2] {
        out.extend(half.to_le_bytes());
    }
    for whole in [RATE, RATE * 4] {
        out.extend(whole.to_le_bytes());
    }
    for half in [4_u16, 16] {
        out.extend(half.to_le_bytes());
    }
    let mut chunk = |name: &[u8; 4], length: usize, bytes: &mut dyn Iterator<Item = u8>| {
        out.extend(name);
        out.extend(u32::try_from(length).unwrap_or(u32::MAX).to_le_bytes());
        out.extend(bytes);
        if length % 2 == 1 {
            out.push(0);
        }
    };
    if let Some(told) = &told {
        chunk(REPORT, told.len(), &mut told.iter().copied());
    }
    #[expect(clippy::cast_possible_truncation, reason = "a sample within 16 bits")]
    let mut samples = frames.iter().flatten().flat_map(|sample| {
        ((sample * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16).to_le_bytes()
    });
    chunk(b"data", frames.len() * 4, &mut samples);
    let length = u32::try_from(out.len() - 8).unwrap_or(u32::MAX);
    out[4..8].copy_from_slice(&length.to_le_bytes());
    out
}

/// The report that a game wrote into this file, if one did.
#[must_use]
pub fn report(file: &[u8]) -> Option<Report> {
    let mut rest = file.strip_prefix(b"RIFF")?.get(8..)?;
    while let Some((head, body)) = rest.split_first_chunk::<8>() {
        let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        let length = usize::try_from(length).ok()?;
        if &head[..4] == REPORT {
            return serde_json::from_slice(body.get(..length)?).ok();
        }
        rest = body.get(length + length % 2..)?;
    }
    None
}

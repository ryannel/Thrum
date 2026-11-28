use super::{Source, checked_channels};

pub(super) fn read(bytes: &[u8]) -> Result<Source, String> {
    let (header, mut chunks) = bytes
        .split_first_chunk::<12>()
        .ok_or("truncated WAV header")?;
    if header[8..] != *b"WAVE" {
        return Err("RIFF source is not WAVE".into());
    }
    if u32_at(header, 4) as usize != bytes.len() - 8 {
        return Err("truncated WAV or mismatched RIFF size".into());
    }
    let mut format = None;
    let mut data = None;
    while !chunks.is_empty() {
        let (header, remaining) = chunks
            .split_first_chunk::<8>()
            .ok_or("truncated WAV chunk header")?;
        let length = u32_at(header, 4) as usize;
        let body = remaining.get(..length).ok_or("truncated WAV chunk")?;
        // Some encoders omit the last odd data chunk's pad. Its declared bytes are complete.
        let end = length + usize::from(length % 2 == 1 && length < remaining.len());
        chunks = &remaining[end..];
        match &header[..4] {
            b"fmt " if format.replace(body).is_some() => return Err("duplicate WAV format".into()),
            b"data" if data.replace(body).is_some() => return Err("duplicate WAV data".into()),
            _ => {}
        }
    }
    let format = Format::parse(format.ok_or("missing WAV format chunk")?)?;
    let data = data.ok_or("missing WAV data chunk")?;
    let width = usize::from(format.bits / 8);
    if !data
        .len()
        .is_multiple_of(width * usize::from(format.channels))
    {
        return Err("WAV data ends in an incomplete PCM frame".into());
    }
    let samples = data
        .chunks_exact(width)
        .map(|sample| format.sample(sample))
        .collect();
    Ok(Source {
        channels: format.channels,
        rate: format.rate,
        samples,
    })
}

struct Format {
    channels: u8,
    rate: u32,
    encoding: u16,
    bits: u16,
}

impl Format {
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let head = bytes.first_chunk::<16>().ok_or("truncated WAV format")?;
        let mut encoding = u16_at(head, 0);
        let channels = checked_channels(u16_at(head, 2))?;
        let rate = u32_at(head, 4);
        let bits = u16_at(head, 14);
        let mut valid_bits = bits;
        if encoding == 0xfffe {
            let ext = bytes
                .first_chunk::<40>()
                .ok_or("truncated extensible WAV format")?;
            if u16_at(ext, 16) != 22
                || ext[26..] != [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]
            {
                return Err("unsupported extensible WAV PCM format".into());
            }
            encoding = u16_at(ext, 24);
            valid_bits = u16_at(ext, 18);
        }
        if !matches!(
            (encoding, valid_bits, bits),
            (1, 8, 8) | (1, 16, 16) | (1, 24, 24 | 32) | (3, 32, 32)
        ) {
            return Err("WAV must contain 8-, 16-, 24-bit integer or 32-bit float PCM".into());
        }
        let align = bits / 8 * u16::from(channels);
        if rate == 0
            || u16_at(head, 12) != align
            || rate.checked_mul(u32::from(align)) != Some(u32_at(head, 8))
        {
            return Err("invalid WAV rate or block alignment".into());
        }
        Ok(Self {
            channels,
            rate,
            encoding,
            bits,
        })
    }

    fn sample(&self, bytes: &[u8]) -> f64 {
        match (self.encoding, self.bits) {
            (_, 8) => (f64::from(bytes[0]) - 128.0) / 128.0,
            (_, 16) => f64::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32_768.0,
            (1, _) => {
                // Extensible PCM left-aligns its valid bits in the container.
                let &[low, middle, high] = bytes.last_chunk::<3>().expect("24-bit PCM sample");
                f64::from(i32::from_le_bytes([0, low, middle, high])) / 2_147_483_648.0
            }
            _ => f64::from(f32::from_bits(u32_at(bytes, 0))),
        }
    }
}

fn u16_at(bytes: &[u8], start: usize) -> u16 {
    u16::from_le_bytes(bytes[start..][..2].try_into().expect("complete WAV field"))
}

fn u32_at(bytes: &[u8], start: usize) -> u32 {
    u32::from_le_bytes(bytes[start..][..4].try_into().expect("complete WAV field"))
}

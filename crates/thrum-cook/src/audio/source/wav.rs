use std::io::Read;

use hound::{SampleFormat, WavReader};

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
    let format_bytes = format.ok_or("missing WAV format chunk")?;
    let format = Format::parse(format_bytes)?;
    let data = data.ok_or("missing WAV data chunk")?;
    let width = usize::from(format.bits / 8);
    if !data
        .len()
        .is_multiple_of(width * usize::from(format.channels))
    {
        return Err("WAV data ends in an incomplete PCM frame".into());
    }
    let header = format.decoder_header(format_bytes, data.len())?;
    let reader =
        WavReader::new(header.as_slice().chain(data)).map_err(|error| error.to_string())?;
    let samples = match reader.spec().sample_format {
        SampleFormat::Int => {
            let padding = format.bits - format.valid_bits;
            let scale = 2_f64.powi(i32::from(format.valid_bits) - 1);
            reader
                .into_samples::<i32>()
                .map(|sample| sample.map(|value| f64::from(value >> padding) / scale))
                .collect::<Result<_, _>>()
        }
        SampleFormat::Float => reader
            .into_samples::<f32>()
            .map(|sample| sample.map(f64::from))
            .collect(),
    }
    .map_err(|error| error.to_string())?;
    Ok(Source {
        channels: format.channels,
        rate: format.rate,
        samples,
    })
}

struct Format {
    channels: u8,
    rate: u32,
    bits: u16,
    valid_bits: u16,
    extensible: bool,
}

impl Format {
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let head = bytes.first_chunk::<16>().ok_or("truncated WAV format")?;
        let mut encoding = u16_at(head, 0);
        let channels = checked_channels(u16_at(head, 2))?;
        let rate = u32_at(head, 4);
        let bits = u16_at(head, 14);
        let mut valid_bits = bits;
        let extensible = encoding == 0xfffe;
        if extensible {
            let ext = bytes
                .first_chunk::<40>()
                .ok_or("truncated extensible WAV format")?;
            let extension = usize::from(u16_at(ext, 16));
            if extension < 22
                || bytes.len() < 18 + extension
                || ext[26..] != [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]
            {
                return Err("unsupported extensible WAV PCM format".into());
            }
            encoding = u16_at(ext, 24);
            valid_bits = u16_at(ext, 18);
        }
        let supported = match encoding {
            1 => {
                matches!(valid_bits, 8 | 16 | 24)
                    && matches!(bits, 8 | 16 | 24 | 32)
                    && valid_bits <= bits
            }
            3 => bits == 32 && valid_bits == 32,
            _ => false,
        };
        if !supported {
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
            bits,
            valid_bits,
            extensible,
        })
    }

    fn decoder_header(&self, format: &[u8], data_len: usize) -> Result<Vec<u8>, String> {
        // Give Hound only the validated format and data chunks. Decode padded PCM as whole
        // containers so we can remove low padding from the left-aligned samples ourselves.
        let format_len = if self.extensible { 40_u32 } else { 16_u32 };
        let data_len = u32::try_from(data_len).map_err(|_| "WAV data is too large")?;
        let riff_len = data_len
            .checked_add(20 + format_len)
            .ok_or("WAV data is too large")?;
        let mut header = Vec::with_capacity(28 + format_len as usize);
        header.extend(b"RIFF");
        header.extend(riff_len.to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(format_len.to_le_bytes());
        let start = header.len();
        header.extend(&format[..format_len as usize]);
        if self.extensible {
            header[start + 16..start + 18].copy_from_slice(&22_u16.to_le_bytes());
            header[start + 18..start + 20].copy_from_slice(&self.bits.to_le_bytes());
        }
        header.extend(b"data");
        header.extend(data_len.to_le_bytes());
        Ok(header)
    }
}

fn u16_at(bytes: &[u8], start: usize) -> u16 {
    u16::from_le_bytes(bytes[start..][..2].try_into().expect("complete WAV field"))
}

fn u32_at(bytes: &[u8], start: usize) -> u32 {
    u32::from_le_bytes(bytes[start..][..4].try_into().expect("complete WAV field"))
}

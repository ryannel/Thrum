use std::io::Cursor;

use lewton::{inside_ogg::OggStreamReader, samples::InterleavedSamples};
use ogg::PacketReader;

use super::{Source, checked_channels};

pub(super) fn read(bytes: &[u8]) -> Result<Source, String> {
    let frames = complete_stream(bytes)?;
    let ogg = PacketReader::new(Cursor::new(bytes));
    let mut reader = OggStreamReader::from_ogg_reader(ogg)
        .map_err(|error| format!("invalid Ogg Vorbis headers: {error:?}"))?;
    let channels = checked_channels(u16::from(reader.ident_hdr.audio_channels))?;
    let rate = reader.ident_hdr.audio_sample_rate;
    if rate == 0 {
        return Err("invalid Vorbis sample rate".into());
    }
    let mut samples = Vec::new();
    while let Some(packet) = reader
        .read_dec_packet_generic::<InterleavedSamples<f32>>()
        .map_err(|error| format!("invalid Ogg Vorbis audio: {error:?}"))?
    {
        samples.extend(packet.samples.into_iter().map(f64::from));
    }
    let count = usize::try_from(frames)
        .ok()
        .and_then(|n| n.checked_mul(usize::from(channels)))
        .filter(|&n| n <= samples.len())
        .ok_or("Ogg Vorbis ended before its declared frame count")?;
    samples.truncate(count);
    Ok(Source {
        channels,
        rate,
        samples,
    })
}

// The packet reader checks CRCs. Check the physical page envelope separately: packet
// readers can resynchronize or return a clean EOF where a source is actually incomplete.
fn complete_stream(mut bytes: &[u8]) -> Result<u64, String> {
    let mut serial = None;
    let mut sequence = 0_u32;
    while !bytes.is_empty() {
        let header = bytes
            .first_chunk::<27>()
            .ok_or("truncated Ogg page header")?;
        if header[..5] != *b"OggS\0" || header[5] & !7 != 0 {
            return Err("invalid Ogg page header".into());
        }
        let flags = header[5];
        let page_serial = &header[14..18];
        if *serial.get_or_insert(page_serial) != page_serial {
            return Err("expected one Ogg Vorbis stream".into());
        }
        if sequence.to_le_bytes() != header[18..22] || (flags & 2 != 0) != (sequence == 0) {
            return Err("missing or out-of-order Ogg page".into());
        }
        let start = 27 + usize::from(header[26]);
        let lacing = bytes.get(27..start).ok_or("truncated Ogg segment table")?;
        let length: usize = lacing.iter().copied().map(usize::from).sum();
        let body = bytes
            .get(start..start + length)
            .ok_or("truncated Ogg page data")?;
        if sequence == 0 && !body.starts_with(b"\x01vorbis") {
            return Err("Ogg stream does not contain Vorbis".into());
        }
        bytes = &bytes[start + length..];
        if flags & 4 != 0 {
            if !bytes.is_empty() || lacing.last() == Some(&255) {
                return Err("invalid data after the Ogg end of stream".into());
            }
            return Ok(u64::from_le_bytes(
                header[6..14].try_into().expect("page header"),
            ));
        }
        sequence = sequence.wrapping_add(1);
    }
    Err("truncated Ogg stream: missing end of stream".into())
}

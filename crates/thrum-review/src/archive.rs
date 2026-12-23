//! A take's recorded sequence as one self-contained file.

use serde_json::{Value, json};

use crate::{
    ReviewError,
    store::TakeStore,
    take::{PictureStatus, Take},
};

/// Name of the JSON manifest inside a sequence archive.
pub const SEQUENCE_MANIFEST: &str = "sequence.json";

impl TakeStore {
    /// Pack a take's sequence into a stored `.zip`: a JSON manifest, then every kept PNG, byte
    /// for byte, in frame order. A picture that is no longer kept is marked `unavailable` and
    /// nothing stands in for it.
    ///
    /// # Errors
    /// Returns [`ReviewError`] if a kept picture can't be read, or if the archive would pass
    /// 4 GiB.
    pub fn sequence_archive(&self, take: &Take) -> Result<Vec<u8>, ReviewError> {
        let mut frames = Vec::with_capacity(take.captures.len());
        let mut pictures = Vec::new();
        for (record, status) in take.captures.iter().zip(&take.picture_statuses) {
            let mut row =
                serde_json::to_value(record).map_err(|e| ReviewError::json("captures", e))?;
            let kept = match status {
                PictureStatus::Available { reference } => self.read_picture(reference.hash)?,
                PictureStatus::None | PictureStatus::Unavailable { .. } => None,
            };
            if let Some(png) = kept {
                let name = format!("frames/{:04}.png", record.frame_index);
                row["picture"]["status"] = "available".into();
                row["picture"]["file"] = name.clone().into();
                pictures.push((name, png));
            } else if record.picture.is_some() {
                row["picture"]["status"] = "unavailable".into();
                row["picture"]["file"] = Value::Null;
            } else {
                row["picture"] = Value::Null;
            }
            frames.push(row);
        }
        let manifest = json!({
            "format": 1,
            "take": take.id.to_hex(),
            "project": take.project_id.as_str(),
            "label": take.label,
            "sequence": take.manifest.sequence,
            "start_tick": take.start_state.tick,
            "frames": frames,
        });
        let text = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| ReviewError::json(SEQUENCE_MANIFEST, e))?;
        let mut files = vec![(SEQUENCE_MANIFEST.to_owned(), text)];
        files.append(&mut pictures);
        stored_zip(&files)
            .ok_or_else(|| ReviewError::invalid("sequence archive", "it would be over 4 GiB"))
    }
}

/// Write files uncompressed in the ZIP format. PNG is compressed already. `None` if a size or
/// count passes what the format holds without its 64-bit extension.
fn stored_zip(files: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    const VERSION: u16 = 20;
    // 1 January 1980, the format's first day, so equal takes give equal archives.
    const DATE: u16 = 0x21;
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, bytes) in files {
        let at = u32::try_from(out.len()).ok()?;
        let size = u32::try_from(bytes.len()).ok()?;
        let mut shared = Vec::new();
        for field in [VERSION, 0, 0, 0, DATE] {
            shared.extend(field.to_le_bytes());
        }
        for field in [crc32(bytes), size, size] {
            shared.extend(field.to_le_bytes());
        }
        shared.extend(u16::try_from(name.len()).ok()?.to_le_bytes());
        shared.extend(0_u16.to_le_bytes());

        out.extend(0x0403_4b50_u32.to_le_bytes());
        out.extend(&shared);
        out.extend(name.as_bytes());
        out.extend(bytes);

        directory.extend(0x0201_4b50_u32.to_le_bytes());
        directory.extend(VERSION.to_le_bytes());
        directory.extend(&shared);
        // Comment length, disk, and file attributes.
        directory.extend([0; 10]);
        directory.extend(at.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let count = u16::try_from(files.len()).ok()?;
    let at = u32::try_from(out.len()).ok()?;
    let size = u32::try_from(directory.len()).ok()?;
    out.append(&mut directory);
    out.extend(0x0605_4b50_u32.to_le_bytes());
    out.extend([0; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0; 2]);
    Some(out)
}

fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut byte = 0;
        while byte < 256 {
            #[expect(clippy::cast_possible_truncation, reason = "the index is below 256")]
            let mut value = byte as u32;
            let mut bit = 0;
            while bit < 8 {
                value = if value & 1 == 1 {
                    (value >> 1) ^ 0xedb8_8320
                } else {
                    value >> 1
                };
                bit += 1;
            }
            table[byte] = value;
            byte += 1;
        }
        table
    };
    !bytes.iter().fold(u32::MAX, |crc, &byte| {
        (crc >> 8) ^ TABLE[usize::from(crc.to_le_bytes()[0] ^ byte)]
    })
}

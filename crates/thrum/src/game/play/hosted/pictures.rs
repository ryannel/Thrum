use std::{collections::VecDeque, sync::Mutex};

use image::{
    ImageEncoder as _,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use serde_json::{Value, json};
use thrum_core::sim::PublicationPage;
use thrum_render::{
    extract::SourceTick,
    runtime::{FrameError, SubmittedImage},
};

#[derive(Default)]
pub(super) struct Pictures {
    pub(super) request: Option<u64>,
    pub(super) reply: Option<(u64, crate::Result<Value>)>,
    pub(super) endpoints: VecDeque<(SourceTick, u64)>,
}

impl Pictures {
    /// Retire the submitted picture once, whether the next opportunity
    /// comes from the frame pump, an idle offscreen host or the web link.
    pub(super) fn publish(&mut self, game: &mut crate::TestGame) {
        if let Some((id, result)) = self.reply.take() {
            game.publish_dev_picture(id, result);
            self.request = None;
        }
    }

    pub(super) fn remember(&mut self, page: &PublicationPage) {
        if self.request.is_none() {
            return;
        }
        let source = SourceTick {
            epoch: page.id().epoch.0,
            tick: page.id().tick,
            timeline: page.timeline(),
        };
        if !self
            .endpoints
            .back()
            .is_some_and(|(last, _)| *last == source)
        {
            if self.endpoints.len() == 128 {
                self.endpoints.pop_front();
            }
            self.endpoints
                .push_back((source, page.previous_id().map_or(source.tick, |id| id.tick)));
        }
    }
}

pub(super) fn receive(
    shared: &Mutex<Pictures>,
    id: u64,
    image: Result<SubmittedImage, FrameError>,
) {
    let invalid = |message: String| crate::Error::invalid("dev picture", message);
    let result = image
        .map_err(|error| invalid(error.to_string()))
        .and_then(|image| {
            let older = shared
                .lock()
                .expect("dev pictures")
                .endpoints
                .iter()
                .find_map(|(source, older)| (*source == image.source).then_some(*older))
                .ok_or_else(|| {
                    invalid("submitted publication no longer has a retained endpoint".into())
                })?;
            let older = if image.sample.clock_interpolating {
                older
            } else {
                image.source.tick
            };
            let png = submitted_png(&image.rgba, image.extent)?;
            Ok(json!({
                "session": image.session,
                "submission": image.sample.submission_order,
                "device_generation": image.device_generation,
                "world_epoch": image.source.epoch.to_string(),
                "timeline": image.source.timeline,
                "older_tick": older,
                "newer_tick": image.source.tick,
                "fraction": image.sample.presentation_alpha,
                "extent": image.extent,
                "png": encode_base64(&png),
            }))
        });
    let mut pictures = shared.lock().expect("dev pictures");
    if pictures.request == Some(id) {
        pictures.reply = Some((id, result));
    }
}

// Trying every row filter on every pixel dominates a debug capture of a
// flat-colour game. Keep adaptive compression for pictures which would
// otherwise no longer fit on the link. Both paths encode the same RGBA.
fn submitted_png(rgba: &[u8], [width, height]: [u32; 2]) -> crate::Result<Vec<u8>> {
    let mut png = Vec::new();
    // The fast RLE encoder cannot exploit repeated four-byte colours on
    // unfiltered rows. Level 1 matches repeated pixels across each scanline.
    for (compression, filter) in [
        (CompressionType::Level(1), FilterType::NoFilter),
        (CompressionType::Fast, FilterType::Adaptive),
    ] {
        png.clear();
        PngEncoder::new_with_quality(&mut png, compression, filter)
            .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
            .map_err(|error| crate::Error::invalid("dev picture", error.to_string()))?;
        if png.len() <= 5 * 1024 * 1024 {
            return Ok(png);
        }
    }
    Err(crate::Error::invalid(
        "dev picture",
        "the submitted PNG exceeds the dev link limit",
    ))
}

// The dev feature adds no native dependency. The wire only needs the
// standard padded alphabet in this one direction.
fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let character = |index: u8| char::from(ALPHABET[usize::from(index)]);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        output.push(character(first >> 2));
        output.push(character(((first & 3) << 4) | (second >> 4)));
        output.push(if chunk.len() > 1 {
            character(((second & 15) << 2) | (third >> 6))
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            character(third & 63)
        } else {
            '='
        });
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{encode_base64, submitted_png};

    #[test]
    fn submitted_picture_preserves_pixels_including_transparent_rgb() {
        let rgba = [0, 2, 4, 0, 4, 7, 0, 255, 0, 2, 4, 0, 83, 54, 7, 32];
        let png = submitted_png(&rgba, [2, 2]).unwrap();
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (2, 2));
        assert_eq!(image.into_raw(), rgba);
        let sea = [27, 55, 79, 255].repeat(960 * 540);
        assert!(submitted_png(&sea, [960, 540]).unwrap().len() < 64 * 1024);
    }

    #[test]
    fn png_wire_encoding_keeps_the_standard_alphabet_and_padding() {
        for (bytes, encoded) in [
            (b"".as_slice(), ""),
            (b"f".as_slice(), "Zg=="),
            (b"fo".as_slice(), "Zm8="),
            (b"foo".as_slice(), "Zm9v"),
            (b"foobar".as_slice(), "Zm9vYmFy"),
            (&[0xfb, 0xff, 0xff], "+///"),
        ] {
            assert_eq!(encode_base64(bytes), encoded);
        }
    }
}

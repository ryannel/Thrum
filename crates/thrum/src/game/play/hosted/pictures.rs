use std::{collections::VecDeque, sync::Mutex};

use base64::{Engine as _, engine::general_purpose::STANDARD};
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
            let mut png = Vec::new();
            use image::ImageEncoder as _;
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(
                    &image.rgba,
                    image.extent[0],
                    image.extent[1],
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(|error| invalid(error.to_string()))?;
            // Reserve room in the dev link's bounded message for metadata and framing.
            if png.len() > 5 * 1024 * 1024 {
                return Err(invalid(
                    "the submitted PNG exceeds the dev link limit".into(),
                ));
            }
            Ok(json!({
                "submission": image.sample.submission_order,
                "device_generation": image.device_generation,
                "world_epoch": image.source.epoch.to_string(),
                "timeline": image.source.timeline,
                "older_tick": older,
                "newer_tick": image.source.tick,
                "fraction": image.sample.presentation_alpha,
                "extent": image.extent,
                "png": STANDARD.encode(png),
            }))
        });
    let mut pictures = shared.lock().expect("dev pictures");
    if pictures.request == Some(id) {
        pictures.reply = Some((id, result));
    }
}

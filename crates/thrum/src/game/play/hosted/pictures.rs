use std::{collections::VecDeque, sync::Mutex, time::Duration};

use super::Instant;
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
    /// What a picture taken now would lack, because it is still loading.
    missing: Option<Vec<String>>,
    asked: Option<Instant>,
    /// What the picture shows over the game, by name.
    named: Option<Value>,
}

/// A picture waits this long for what it should show, and is then taken as it is.
const WAITS: Duration = Duration::from_secs(8);

impl Pictures {
    /// Take the request that the tools have made, and what is missing now.
    pub(super) fn ask(&mut self, request: Option<u64>, missing: Option<Vec<String>>) {
        if self.request != request {
            self.asked = request.map(|_| Instant::now());
            self.named = None;
        }
        self.request = request;
        self.missing = missing;
    }

    /// Keep what the frame that the picture is taken of shows over the game.
    pub(super) fn name(&mut self, named: Value) {
        if self.request.is_some() && (self.named.is_none() || self.too_early()) {
            self.named = Some(named);
        }
    }

    /// Whether the picture that was asked for should still wait.
    pub(super) fn too_early(&self) -> bool {
        self.missing.is_some() && self.asked.is_some_and(|asked| asked.elapsed() < WAITS)
    }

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
            let png = thrum_link::picture::png(&image.rgba, image.extent)
                .map_err(|error| invalid(error.to_string()))?;
            let mut picture = json!({
                "session": image.session,
                "submission": image.sample.submission_order,
                "device_generation": image.device_generation,
                "world_epoch": image.source.epoch.to_string(),
                "timeline": image.source.timeline,
                "older_tick": older,
                "newer_tick": image.source.tick,
                "fraction": image.sample.presentation_alpha,
                "extent": image.extent,
                "png": thrum_link::picture::base64(&png),
            });
            let shared = shared.lock().expect("dev pictures");
            if let Some(missing) = &shared.missing {
                picture["loading"] = json!(missing);
            }
            if let Some(named) = &shared.named {
                picture["physics"] = named.clone();
            }
            Ok(picture)
        });
    let mut pictures = shared.lock().expect("dev pictures");
    if pictures.request == Some(id) {
        pictures.reply = Some((id, result));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_waits_for_what_it_should_show_and_not_for_ever() {
        let missing = || Some(vec!["assets/cart".to_owned()]);
        let mut pictures = Pictures::default();
        pictures.ask(None, missing());
        assert!(!pictures.too_early(), "nobody asked");
        pictures.ask(Some(7), missing());
        assert!(pictures.too_early());
        pictures.ask(Some(7), None);
        assert!(!pictures.too_early(), "the cart is here");
        pictures.ask(Some(7), missing());
        pictures.asked = pictures.asked.and_then(|asked| asked.checked_sub(WAITS));
        assert!(!pictures.too_early(), "it is taken, and says what it lacks");
    }
}

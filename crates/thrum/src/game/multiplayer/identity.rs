use sha2::{Digest, Sha256};
use thrum_core::sim::RuleSetIdentity;

use super::{Game, Result};

// Handshake identity is not a digest of a running world. In particular a
// seed, startup save, or the absence of a local host seat cannot change it.
pub(super) fn describe(game: &Game) -> Result<RuleSetIdentity> {
    let description = &game.description;
    let mut hash = Identity(Sha256::new());
    hash.field(b"thrum-sdk-match-2");
    hash.field(env!("CARGO_PKG_VERSION").as_bytes());
    hash.field(description.name.as_bytes());
    hash.field(&description.rate.to_le_bytes());
    hash.field(&description.capacity.to_le_bytes());
    if let Some(rules) = description.rules_module {
        hash.field(rules.package().as_bytes());
        hash.field(rules.digest().unwrap_or_default().as_bytes());
        hash.field(rules.content().unwrap_or_default().as_bytes());
    }
    if let Some(options) = &description.multiplayer {
        hash.number(*options.players.start());
        hash.number(*options.players.end());
        hash.field(&options.grace.ticks(description.rate).to_le_bytes());
        hash.field(&[options.pausing as u8]);
    }
    hash.value((game.first)().as_ref())?;
    if let Some(start) = &description.lobby_start {
        super::lobby::validate(game, start.as_ref())?;
        hash.value(start.as_ref())?;
    }
    if let Some(checkpoint) = &description.lobby_checkpoint {
        let (slot, decoder, selector) = checkpoint.manifest();
        hash.field(slot.as_bytes());
        hash.field(decoder.as_bytes());
        hash.field(selector.unwrap_or_default().as_bytes());
    }
    if let Some(selector) = &description.lobby_selector {
        hash.field(selector.name.as_bytes());
    }
    hash.number(description.persisted.len());
    for saved in &description.persisted {
        let (slot, kind, layout, personal) = saved.match_descriptor();
        hash.field(slot.as_bytes());
        hash.field(kind.as_bytes());
        hash.field(&layout.to_le_bytes());
        hash.field(&[u8::from(personal)]);
    }
    hash.number(description.resources.len());
    for value in &description.resources {
        hash.value(value.as_ref())?;
    }
    hash.number(description.columns.len());
    for column in &description.columns {
        hash.field(column.name.as_bytes());
    }
    hash.number(description.scenes.len());
    for scene in &description.scenes {
        let (names, scene) = scene
            .as_ref()
            .map_err(|why| crate::Error::invalid(&description.name, why.to_string()))?;
        hash.field(scene.label.as_bytes());
        hash.field(&names.schema.to_le_bytes());
        let mut callbacks = Vec::new();
        scene.callback_names(&mut callbacks);
        hash.number(callbacks.len());
        for callback in callbacks {
            hash.field(callback.as_bytes());
        }
        hash.number(scene.resources.len());
        for value in &scene.resources {
            hash.value(value.as_ref())?;
        }
        hash.number(scene.phase_values.len());
        for value in &scene.phase_values {
            hash.value(value.as_ref())?;
        }
    }
    Ok(RuleSetIdentity(hash.0.finalize().into()))
}

struct Identity(Sha256);

impl Identity {
    fn field(&mut self, value: &[u8]) {
        self.number(value.len());
        self.0.update(value);
    }

    fn number(&mut self, value: usize) {
        self.0.update((value as u64).to_le_bytes());
    }

    fn value(&mut self, value: &dyn crate::runtime::Value) -> Result {
        self.field(&value.schema().to_le_bytes());
        let bytes = super::super::restart::encode(value).ok_or_else(|| {
            crate::Error::invalid(value.name(), "starting value exceeds identity limit")
        })?;
        self.field(&bytes);
        Ok(())
    }
}

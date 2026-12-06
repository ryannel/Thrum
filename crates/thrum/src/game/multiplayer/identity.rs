use sha2::{Digest, Sha256};
use thrum_core::sim::RuleSetIdentity;

use super::{Game, Result};

// Handshake identity is not a digest of a running world. In particular a
// seed, startup save, or the absence of a local host seat cannot change it.
pub(super) fn describe(game: &Game) -> Result<RuleSetIdentity> {
    let description = &game.description;
    let mut hash = Identity(Sha256::new());
    hash.field(b"thrum-sdk-match-3");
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
        hash.schedule(scene, description.rate);
        let mut callbacks = Vec::new();
        scene.auxiliary_callback_names(&mut callbacks);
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

    fn schedule(&mut self, scene: &crate::scene::Definition, rate: u32) {
        self.number(scene.first_phase.map_or(0, |phase| phase + 1));
        self.number(scene.main.len());
        for (phase, rule) in &scene.main {
            self.number(phase.map_or(0, |phase| phase + 1));
            self.rule(rule, rate);
        }
        self.rules(&scene.enter, rate);
        self.rules(&scene.exit, rate);
        self.number(scene.phases.len());
        for phase in &scene.phases {
            self.rules(&phase.enter, rate);
            self.rules(&phase.exit, rate);
            match &phase.duration {
                None => self.field(&[0]),
                Some(crate::scene::Duration::Fixed(duration)) => {
                    self.field(&[1]);
                    self.field(&duration.ticks(rate).to_le_bytes());
                }
                Some(crate::scene::Duration::Read(read)) => {
                    self.field(&[2]);
                    self.field(read.name.as_bytes());
                }
            }
            match &phase.expiry {
                None => self.field(&[0]),
                Some(crate::scene::Expiry::Phase(next)) => {
                    self.field(&[1]);
                    self.number(*next);
                }
                Some(crate::scene::Expiry::Run(rules)) => {
                    self.field(&[2]);
                    self.rules(rules, rate);
                }
            }
        }
    }

    fn rules(&mut self, rules: &[crate::rule::Rule], rate: u32) {
        self.number(rules.len());
        for rule in rules {
            self.rule(rule, rate);
        }
    }

    fn rule(&mut self, rule: &crate::rule::Rule, rate: u32) {
        self.field(rule.invoke.name.as_bytes());
        self.field(&[
            u8::from(rule.control),
            u8::from(rule.unpredicted),
            u8::from(rule.even_when_paused),
        ]);
        let cadence = rule
            .cadence
            .map_or(0, |interval| interval.ticks(rate).max(1));
        self.field(&cadence.to_le_bytes());
        self.number(rule.conditions.len());
        for condition in &rule.conditions {
            self.field(condition.name.as_bytes());
        }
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

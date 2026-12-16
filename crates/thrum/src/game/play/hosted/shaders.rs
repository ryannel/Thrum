//! The dev link queues source only. Validate and promote at the host's next
//! frame boundary, including the browser's asynchronous error-scope result.

use super::{FrameHost, Source, World};
use std::collections::BTreeMap;
use thrum_render::sprite::{SpriteShader, SpriteShaderUpdate};

pub(in crate::game::play) struct Promotion {
    id: u64,
    sources: BTreeMap<String, String>,
    update: SpriteShaderUpdate,
}

impl Promotion {
    fn prepare(
        id: u64,
        sources: BTreeMap<String, String>,
        slots: &[String],
    ) -> Result<Self, String> {
        let shaders = slots
            .iter()
            .map(|name| {
                let file = format!("assets/{name}.wgsl");
                let body = sources
                    .get(name)
                    .ok_or_else(|| format!("{file}:1:1: the game uses this shader"))?;
                SpriteShader::new(&file, body).map_err(|why| why.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            id,
            sources,
            update: SpriteShaderUpdate::new(shaders),
        })
    }
}

pub(super) fn apply(host: &mut FrameHost<World, Source>) {
    let source = host.continuous_source_mut();
    let mut candidate = if let Some(active) = source.assets.pending_shader.take() {
        active
    } else {
        let request = source
            .game
            .borrow_mut()
            .dev_link
            .as_mut()
            .and_then(|link| link.pending_shader.take());
        let Some((id, sources)) = request else {
            return;
        };
        if source.assets.shader_names.is_empty() {
            reply(source, id, Ok(()));
            return;
        }
        match Promotion::prepare(id, sources, &source.assets.shader_names) {
            Ok(pending) => Box::new(pending),
            Err(error) => return reply(source, id, Err(error)),
        }
    };
    match host.apply_sprite_shader(&mut candidate.update) {
        Ok(false) => host.continuous_source_mut().assets.pending_shader = Some(candidate),
        Ok(true) => {
            let source = host.continuous_source_mut();
            source.assets.catalog.shaders = candidate.sources;
            reply(source, candidate.id, Ok(()));
        }
        Err(error) => reply(host.source(), candidate.id, Err(error.to_string())),
    }
}

fn reply(source: &Source, id: u64, result: Result<(), String>) {
    let mut game = source.game.borrow_mut();
    let tick = game.runtime.tick();
    if let Some(link) = &mut game.dev_link {
        link.send(&match result {
            Ok(()) => {
                serde_json::json!({"id":id,"tick":tick,"result":{"world":"kept","tick":tick}})
            }
            Err(error) => {
                serde_json::json!({"id":id,"tick":tick,"error":error,"error_code":"T0617"})
            }
        });
        link.flush();
    }
}

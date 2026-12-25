//! Send the running window to a tick that was played already. The world is found again in a game of
//! its own, and goes into the window between two pictures, as an edited one does.
use super::{FrameHost, Source, TestGame, World, content};
use serde_json::Value;

fn prepare(source: &Source, tick: u64) -> crate::Result<(TestGame, Value)> {
    let mut current = source.game.borrow_mut();
    let handoff = current.inspect_loaded(|game| current.world_at(game, tick))?;
    let entry = current
        .dev_entry
        .ok_or_else(|| crate::Error::invalid("go", "a development entry is required"))?;
    let set = current.authority.program.library_set;
    let mut next = crate::library::with_set(set, entry);
    next.description.active_content =
        Some(std::sync::Arc::clone(&current.authority.program.content));
    let (mut game, outcome) = content::start(&current, next, handoff)?;
    if let Some(why) = outcome.diagnostic {
        return Err(crate::Error::invalid("go", why));
    }
    content::ready(&mut game, &current, &source.assets.catalog)?;
    let stands = current.stand_at(&mut game, tick)?;
    Ok((game, stands))
}

pub(super) fn apply(host: &mut FrameHost<World, Source>) {
    let asked = host
        .source()
        .game
        .borrow_mut()
        .dev_link
        .as_mut()
        .and_then(|link| link.pending_go.take());
    let Some((id, tick)) = asked else { return };
    let (next, stands) = match prepare(host.source(), tick) {
        Ok(found) => found,
        Err(error) => return content::reply(host.source(), id, Err(error)),
    };
    let own_pause = next.screen.tool_hold;
    content::install(host, next, None);
    let world = host.world_mut();
    world.game.borrow_mut().screen.tool_hold = own_pause;
    if let Some(entry) = &mut world.scene_entry {
        entry.publish(&world.game.borrow_mut());
    }
    content::reply(host.source(), id, Ok(stands));
}

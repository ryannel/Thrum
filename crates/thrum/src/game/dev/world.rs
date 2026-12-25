//! Everything that rules can read, in one reply, so that a tool can say what a change changed.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::TestGame;
use crate::{Result, runtime::collect_entities};

/// The most entities one reply describes. A bigger world is a longer read than a picture takes.
const MOST_ENTITIES: usize = 512;

impl TestGame {
    /// The digest, every resource, and every entity with its components.
    pub(super) fn dev_world(&self) -> Result<Value> {
        let state = &self.authority.state;
        let resources: BTreeMap<_, _> = state
            .dev_resources()
            .map(|(value, _)| Ok((value.name(), value.read_field(&[])?)))
            .collect::<Result<_>>()?;
        let world = self.runtime.read();
        let mut live = Vec::new();
        collect_entities(&world, &mut live);
        let columns = self.dev_entity_columns(&[])?;
        let prefabs: BTreeMap<_, _> = self.authority.program.prefabs.keys_and_names().collect();
        let entities: BTreeMap<_, _> = live
            .iter()
            .take(MOST_ENTITIES)
            .map(|&(id, handle)| {
                let mut row = self.dev_row(&world, handle, id, &columns);
                let made = self.dev_origin(&world, handle);
                let made = made.and_then(|key| prefabs.get(&key));
                (
                    format!("{:032x}", id.0),
                    json!({"prefab": made, "components": row["components"].take()}),
                )
            })
            .collect();
        Ok(json!({
            "digest": format!("{:016x}", self.digest()),
            "resources": resources,
            "entities": entities,
            "unread": live.len().saturating_sub(MOST_ENTITIES),
        }))
    }
}

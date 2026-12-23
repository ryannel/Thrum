//! What a running game is made of: the names and shapes a dev link request can use.

use serde_json::{Value, json};

use super::TestGame;
use crate::{Result, runtime::collect_entities};

impl TestGame {
    /// Scenes, prefabs, components, resources, action maps and settings, each by the name a
    /// request takes, with the shape of its fields and how many live entities it has.
    pub(super) fn dev_catalog(&self) -> Result<Value> {
        let program = &self.authority.program;
        let state = &self.authority.state;
        let world = self.runtime.read();
        let mut entities = Vec::new();
        collect_entities(&world, &mut entities);
        let (counts, unassigned) = self.dev_prefab_counts(None);
        let prefabs: Vec<_> = program
            .prefabs
            .entries()
            .map(|prefab| {
                let mut row = json!({"name": prefab.name(), "count": counts[prefab.name()]});
                // A prefab that needs values can only be spawned by a rule that supplies them.
                if !prefab.required().is_empty() {
                    row["spawnable"] = false.into();
                }
                row
            })
            .collect();
        let components: Vec<_> = program
            .columns
            .iter()
            .map(|column| {
                let count = entities
                    .iter()
                    .filter(|(_, handle)| world.has_component(*handle, column.key))
                    .count();
                json!({"name": column.name, "count": count, "fields": (column.shape)()})
            })
            .collect();
        let resources: Vec<_> = state
            .dev_resources()
            .map(|(value, read_only)| {
                let mut row = json!({"name": value.name(), "fields": value.shape()});
                if read_only {
                    row["read_only"] = true.into();
                }
                row
            })
            .collect();
        let settings: Vec<_> = self.dev_settings_value()?["controls"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|control| {
                let kept = [
                    "key", "kind", "value", "min", "max", "step", "choices", "owner",
                ];
                let row = kept
                    .into_iter()
                    .filter_map(|field| Some((field.to_owned(), control.get(field)?.clone())));
                Value::Object(row.collect())
            })
            .collect();
        Ok(json!({
            "scene": program.dev_place(state.scene, state.phase),
            "scenes": program.dev_scenes(),
            "prefabs": prefabs,
            "unassigned": unassigned,
            "components": components,
            "resources": resources,
            "actions": program.input.dev_actions(),
            "settings": settings,
        }))
    }
}

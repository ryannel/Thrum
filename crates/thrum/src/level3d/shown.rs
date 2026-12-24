//! What a level shows of itself: to a picture, and to whoever inspects it.

use super::{Drawn, Held, Solid};
use crate::LevelPiece;

impl Held {
    /// The ground as its water cut it, and that water, for a level that has any.
    pub(crate) fn land(&self) -> Option<&std::sync::Arc<super::Land>> {
        self.built.land.as_ref()
    }

    /// What the level shows, in recipe order. A piece keeps its name for as long as it stands, and
    /// changes only when a reload changes the rule that made it, or when water cuts the ground.
    pub(crate) fn drawn(&self) -> impl Iterator<Item = (LevelPiece, Drawn<'_>)> {
        let land = self.built.land.as_deref();
        self.recipe.pieces.iter().filter_map(move |piece| {
            let drawn = match &piece.solid {
                Solid::Terrain(terrain, _) => {
                    Drawn::Terrain(land.map_or(terrain, super::Land::ground), land)
                }
                Solid::Model(model, pose, _) => Drawn::Model(model, *pose),
                Solid::Box(..) | Solid::Water(_) => return None,
            };
            Some((piece.id, drawn))
        })
    }

    #[cfg(feature = "dev")]
    pub(crate) fn trace_pieces(&self) -> serde_json::Value {
        use crate::Data;
        use serde_json::json;

        let mut waters = self
            .built
            .land
            .iter()
            .flat_map(|land| land.reports())
            .map(super::survey::Report::read);
        let recipe = &*self.recipe;
        recipe
            .pieces
            .iter()
            .map(|piece| {
                let value = match &piece.solid {
                    Solid::Terrain(terrain, layer) => {
                        let look = terrain.shown();
                        let mut value = json!({
                            "terrain": format!("{terrain:?}"), "material": look.material.dev_read(),
                            "layer": layer.dev_read(),
                        });
                        for (name, material) in [("shore", look.shore), ("steep", look.steep)] {
                            if let Some(material) = material {
                                value[name] = material.dev_read();
                            }
                        }
                        value
                    }
                    Solid::Model(model, pose, layer) => json!({
                        "model": model.dev_read(), "pose": pose.dev_read(), "layer": layer.dev_read(),
                    }),
                    Solid::Box(centre, size, layer) => json!({
                        "box": centre.dev_read(), "size": size.dev_read(), "layer": layer.dev_read(),
                    }),
                    Solid::Water(_) => waters.next().unwrap_or_default(),
                };
                (piece.id.0.to_string(), value)
            })
            .chain(recipe.marks.iter().enumerate().map(|(index, (mark, at))| {
                let value = json!({"mark": mark.dev_read(), "at": at.dev_read()});
                (format!("mark {index}"), value)
            }))
            .collect()
    }
}

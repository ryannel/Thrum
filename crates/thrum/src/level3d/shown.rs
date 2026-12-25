//! What a level shows of itself: to a picture, and to whoever inspects it.

use std::sync::Arc;

use super::{Drawn, Flooded, Held, Solid, Wood};
use crate::LevelPiece;

impl Held {
    /// The ground as its water cut it, and that water, for a level that has any.
    pub(crate) fn flooded(&self) -> Option<&Arc<Flooded>> {
        self.built.flooded.as_ref()
    }

    /// What the level shows, in recipe order. A piece keeps its name for as long as it stands, and
    /// changes only when a reload changes the rule that made it, or when water cuts the ground.
    pub(crate) fn drawn(&self) -> impl Iterator<Item = (LevelPiece, Drawn<'_>)> {
        let cut = self.built.flooded.as_deref().map(Flooded::ground);
        self.recipe.pieces.iter().filter_map(move |piece| {
            let drawn = match &piece.solid {
                Solid::Terrain(terrain, _) => Drawn::Terrain(cut.unwrap_or(terrain)),
                Solid::Model(model, pose, _) => Drawn::Model(model, *pose),
                Solid::Box(..) | Solid::Water(_) | Solid::Plants(_) => return None,
            };
            Some((piece.id, drawn))
        })
    }

    /// The plants of each planting, where they stand. Water that comes makes another wood of it.
    pub(crate) fn woods(&self) -> impl Iterator<Item = &Arc<Wood>> {
        self.built.woods.iter().map(|(_, wood)| wood)
    }

    #[cfg(feature = "dev")]
    pub(crate) fn trace_pieces(&self) -> serde_json::Value {
        use crate::Data;
        use serde_json::json;

        let mut waters = self
            .built
            .flooded
            .iter()
            .flat_map(|flooded| flooded.reports())
            .map(super::survey::Report::read);
        let mut woods = self.woods().map(|wood| wood.report());
        let recipe = &*self.recipe;
        recipe
            .pieces
            .iter()
            .map(|piece| {
                let value = match &piece.solid {
                    Solid::Terrain(terrain, layer) => json!({
                        "terrain": format!("{terrain:?}"),
                        "soils": terrain.soils().iter().map(|soil| format!("{soil:?}")).collect::<Vec<_>>(),
                        "layer": layer.dev_read(),
                    }),
                    Solid::Model(model, pose, layer) => json!({
                        "model": model.dev_read(), "pose": pose.dev_read(), "layer": layer.dev_read(),
                    }),
                    Solid::Box(centre, size, layer) => json!({
                        "box": centre.dev_read(), "size": size.dev_read(), "layer": layer.dev_read(),
                    }),
                    Solid::Water(_) => waters.next().unwrap_or_default(),
                    Solid::Plants(_) => woods.next().unwrap_or_default(),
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

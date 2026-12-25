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
                Solid::Model(model, pose, _) if !model.standing.unseen => {
                    Drawn::Model(model, *pose)
                }
                _ => return None,
            };
            Some((piece.id, drawn))
        })
    }

    /// The plants of each planting, where they stand. Water that comes makes another wood of it.
    pub(crate) fn woods(&self) -> impl Iterator<Item = (LevelPiece, &Arc<Wood>)> {
        let pieces = &self.recipe.pieces;
        let woods = self.built.woods.iter();
        woods.map(|(planting, wood)| (pieces[*planting].id, wood))
    }

    /// Every shape that the level shows, solid or not. A model from a file is none of them: what fills
    /// the box around it is not known.
    #[cfg(feature = "play")]
    pub(crate) fn shapes(&self) -> impl Iterator<Item = super::Placed> {
        use crate::frame::model::Solid::Asset;
        self.drawn().filter_map(|(_, drawn)| match drawn {
            Drawn::Model(model, pose) if !matches!(model.solid, Asset(_)) => {
                Some(super::Placed::new(model, pose))
            }
            _ => None,
        })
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
        let mut woods = self.woods().map(|(_, wood)| wood.report());
        let recipe = &*self.recipe;
        recipe
            .pieces
            .iter()
            .map(|piece| {
                let mut value = match &piece.solid {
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
                    Solid::Lamp(light, pose) => json!({
                        "lamp": light.dev_read(), "pose": pose.dev_read(),
                    }),
                    Solid::File(known) => json!({
                        "file": known.level.dev_read(), "objects": known.objects.len(),
                    }),
                };
                if piece.solid.layer().is_some() {
                    value["friction"] = piece.feel.friction.dev_read();
                    value["bounce"] = piece.feel.bounce.dev_read();
                }
                (piece.id.0.to_string(), value)
            })
            .chain(recipe.every_mark().enumerate().map(|(index, (mark, pose))| {
                let value = json!({"mark": mark.dev_read(), "at": pose.position.dev_read()});
                (format!("mark {index}"), value)
            }))
            .collect()
    }
}

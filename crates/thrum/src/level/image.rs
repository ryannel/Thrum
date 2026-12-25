use std::{mem::size_of, sync::Arc};

use thrum_core::profile::{StateDecodeError, StateReader};

use super::{Catalog, FEEL, Feel, LevelPiece, Piece, Recipe, SolidPiece};
use crate::{Data, data::DataReader};

impl Recipe {
    /// Identity of the collision geometry the live recipe actually uses.
    /// Tuning, cosmetic glyphs and unloaded maps never force a scene entry.
    pub(crate) fn solid_layouts(
        &self,
        tiles: &crate::Tileset,
        content: &Catalog,
    ) -> std::collections::BTreeMap<u128, u64> {
        let mut layouts = std::collections::BTreeMap::new();
        for piece in &self.pieces {
            let SolidPiece::Map(key, _) = piece.solid else {
                continue;
            };
            let Some(map) = content.tiles.get(&key) else {
                continue;
            };
            layouts.entry(key).or_insert_with(|| {
                let mut digest = thrum_core::profile::Digest::default();
                let mut sink = crate::data::DataWriter::new(&mut digest);
                for (cell, glyph) in map.cells() {
                    if let Some((solid, one_way)) = tiles.glyphs.get(&glyph).and_then(|g| g.solid) {
                        (map.centre(cell) * tiles.size).write(&mut sink);
                        tiles.size.write(&mut sink);
                        solid.layer.write(&mut sink);
                        one_way.write(&mut sink);
                        if !solid.feel.is_plain() {
                            solid.feel.write(&mut sink);
                        }
                    }
                }
                digest.finish()
            });
        }
        layouts
    }

    pub(crate) fn rebuild(
        &self,
        tiles: &crate::Tileset,
        content: &Catalog,
    ) -> Result<super::Derived, StateDecodeError> {
        super::Built::compile(self, tiles, content)
            .map(|built| super::Derived(Arc::new(built)))
            .map_err(|_| StateDecodeError::Invalid)
    }

    /// Read the level at a committed endpoint. The active scene and the local
    /// catalog supply the validation limits. Only stable map and sheet names
    /// cross the image boundary, never a derived collision index.
    pub(crate) fn read_image(
        reader: &mut StateReader<'_>,
        scene_limit: usize,
        content: &Catalog,
    ) -> Result<Self, StateDecodeError> {
        let mut input = DataReader::new(reader);
        let invalid = |_| StateDecodeError::Invalid;
        let next = u64::read(&mut input).map_err(invalid)?;
        let count = u64::read(&mut input).map_err(invalid)?;
        let count = usize::try_from(count).map_err(|_| StateDecodeError::Limit)?;
        if count > scene_limit {
            return Err(StateDecodeError::Limit);
        }
        input.0.charge_allocation(
            count
                .checked_mul(size_of::<Piece>())
                .ok_or(StateDecodeError::Limit)?,
        )?;
        let mut pieces = Vec::with_capacity(count);
        let mut last_id = 0;
        for _ in 0..count {
            let id = LevelPiece::read(&mut input).map_err(invalid)?;
            if id.0 <= last_id || id.0 > next {
                return Err(StateDecodeError::Invalid);
            }
            last_id = id.0;
            let solid = SolidPiece::read(&mut input).map_err(invalid)?;
            let marks = u8::read(&mut input).map_err(invalid)?;
            if marks > 1 | FEEL {
                return Err(StateDecodeError::Invalid);
            }
            let has_sheet = marks & 1 != 0;
            let sheet = match solid {
                SolidPiece::Map(key, _) if has_sheet && content.tiles.contains_key(&key) => {
                    Some(read_sheet(&mut input)?)
                }
                SolidPiece::Map(key, _) => {
                    if let Some(map_name) = crate::data::lookup_old_map_name(key) {
                        crate::data::record_image_issue(format!(
                            "map '{map_name}' in the level recipe is gone"
                        ));
                    } else {
                        crate::data::record_image_issue("a map in the level recipe is gone");
                    }
                    return Err(StateDecodeError::Invalid);
                }
                _ if has_sheet => return Err(StateDecodeError::Invalid),
                _ => None,
            };
            let made = crate::made::Made::default();
            let mut feel = Feel::default();
            if marks & FEEL != 0 {
                feel = Feel::read(&mut input).map_err(invalid)?;
                if feel.is_plain() || feel.fault().is_some() {
                    return Err(StateDecodeError::Invalid);
                }
            }
            pieces.push(Piece {
                id,
                solid,
                sheet,
                made,
                feel,
            });
        }
        Ok(Self { next, pieces })
    }
}

fn read_sheet(input: &mut DataReader<'_, '_>) -> Result<Arc<str>, StateDecodeError> {
    let len = u64::read(input).map_err(|_| StateDecodeError::Invalid)?;
    let len = usize::try_from(len).map_err(|_| StateDecodeError::Limit)?;
    input.0.charge_allocation(len)?;
    let bytes = input.0.read_slice(len)?;
    let valid = std::str::from_utf8(bytes).map_err(|_| StateDecodeError::Invalid)?;
    Ok(Arc::from(valid))
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::StateBytes;

    use super::*;
    use crate::{Layer, Rect, Tileset, data::DataWriter, vec2};

    fn bytes(recipe: &Recipe) -> Vec<u8> {
        let mut bytes = StateBytes::new(1_024);
        bytes.record(|digest| recipe.encode(&mut DataWriter::new(digest)));
        bytes.into_bytes().unwrap()
    }

    fn level() -> Recipe {
        Recipe {
            next: 5,
            pieces: vec![
                Piece {
                    id: LevelPiece(3),
                    solid: SolidPiece::Rect(
                        Rect::new(vec2(12, 0), vec2(15, 2)),
                        Layer::new("wall"),
                    ),
                    sheet: None,
                    made: crate::made::Made::default(),
                    feel: Feel {
                        friction: crate::num(0.02),
                        bounce: crate::num(0.8),
                    },
                },
                Piece {
                    id: LevelPiece(4),
                    solid: SolidPiece::Map(2, vec2(1, 0)),
                    sheet: Some(Arc::from("snow")),
                    made: crate::made::Made::default(),
                    feel: Feel::default(),
                },
            ],
        }
    }

    #[test]
    fn level_baseline_keeps_the_dynamic_wall_and_selected_sheet() {
        let level = level();
        let data = bytes(&level);
        let mut reader = StateReader::new(&data, 1_024).unwrap();
        let mut content = Catalog::default();
        content.tiles.insert(2, crate::Tilemap::from_rows(["#"]));
        let copy = Recipe::read_image(&mut reader, 2, &content).unwrap();
        assert_eq!(copy, level);
        assert!(reader.is_finished());

        let tiles = Tileset::new("original").solid('#', Layer::new("wall"));
        let built = super::super::Built::compile(&copy, &tiles, &content).unwrap();
        assert_eq!(built.bounds, Rect::new(vec2(1, 0), vec2(15, 2)));
        assert_eq!(built.solids.len(), 2);

        #[cfg(all(
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        ))]
        assert_eq!(copy.drawn_layers(&tiles).next().unwrap().1.sheet, "snow");
    }

    #[test]
    fn level_baseline_refuses_unregistered_maps_out_of_order_pieces_and_exhausted_budget() {
        let mut level = level();
        let data = bytes(&level);
        let mut content = Catalog::default();
        let read = |data: &[u8], limit, content: &Catalog| {
            Recipe::read_image(&mut StateReader::new(data, 1_024).unwrap(), limit, content)
        };
        assert_eq!(read(&data, 1, &content), Err(StateDecodeError::Limit));
        assert_eq!(read(&data, 2, &content), Err(StateDecodeError::Invalid));

        content.tiles.insert(2, crate::Tilemap::from_rows(["#"]));
        let truncated = &data[..data.len() - 1];
        assert!(read(truncated, 2, &content).is_err());
        assert_eq!(
            Recipe::read_image(
                &mut StateReader::new(&data, data.len()).unwrap(),
                2,
                &content
            ),
            Err(StateDecodeError::Limit)
        );

        level.pieces[1].id = level.pieces[0].id;
        assert_eq!(
            read(&bytes(&level), 2, &content),
            Err(StateDecodeError::Invalid)
        );
    }
}

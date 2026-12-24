use std::mem::size_of;

use thrum_core::profile::{StateDecodeError, StateReader};

use super::{
    BOX, DRESSED_TERRAIN, Floor, Held, MADE_TERRAIN, MODEL, Piece, Recipe, Solid, TERRAIN, Terrain,
    WATER, Water, terrain::Dress,
};
use crate::{
    Data, LevelPiece, Num,
    data::{DataReader, DataWriter},
    space3d::finite,
};

impl Recipe {
    /// Write the level so that another machine can build it. A digest names a terrain by its
    /// hash, and an image carries its heights.
    pub(crate) fn write_image(&self, writer: &mut DataWriter<'_, '_>) {
        self.next.write(writer);
        (self.pieces.len() as u64).write(writer);
        for piece in &self.pieces {
            piece.id.write(writer);
            piece.solid.write(writer);
            if let Solid::Terrain(terrain, _) = &piece.solid {
                terrain.cell().write(writer);
                (terrain.size().0 as u64).write(writer);
                (terrain.heights().len() as u64).write(writer);
                for height in terrain.heights() {
                    height.write(writer);
                }
            }
        }
        self.write_marks(writer);
    }

    /// Read the level at a committed endpoint. The active scene supplies the limit.
    pub(crate) fn read_image(
        reader: &mut StateReader<'_>,
        limit: usize,
    ) -> Result<Self, StateDecodeError> {
        let mut input = DataReader::new(reader);
        let next = word(&mut input)?;
        let held = count::<Piece>(&mut input, limit)?;
        let mut pieces = Vec::with_capacity(held);
        let mut last = 0;
        for _ in 0..held {
            let id: LevelPiece = value(&mut input)?;
            if id.0 <= last || id.0 > next {
                return Err(StateDecodeError::Invalid);
            }
            last = id.0;
            let solid = Solid::read(&mut input)?;
            pieces.push(Piece { id, solid });
        }
        let held = count::<(crate::Mark, crate::Vec3)>(&mut input, limit)?;
        let mut marks = Vec::with_capacity(held);
        for _ in 0..held {
            let mark = value(&mut input)?;
            let at = value(&mut input)?;
            if !finite(at) {
                return Err(StateDecodeError::Invalid);
            }
            marks.push((mark, at));
        }
        Ok(Self {
            next,
            pieces,
            marks,
        })
    }

    /// Hold the level that was read, with its collision built again.
    pub(crate) fn hold(self, floor: Floor) -> Result<Held, StateDecodeError> {
        Held::build(self, floor).map_err(|_| StateDecodeError::Invalid)
    }
}

impl Solid {
    fn read(input: &mut DataReader<'_, '_>) -> Result<Self, StateDecodeError> {
        Ok(match value::<u8>(input)? {
            kind @ (TERRAIN | MADE_TERRAIN | DRESSED_TERRAIN) => {
                let id: u128 = value(input)?;
                let look = match kind {
                    TERRAIN => Terrain::plain().into(),
                    MADE_TERRAIN => value::<crate::Material>(input)?.into(),
                    _ => Dress::read(input).map_err(|_| StateDecodeError::Invalid)?,
                };
                let layer = value(input)?;
                let cell = value(input)?;
                let width = usize::try_from(word(input)?).map_err(|_| StateDecodeError::Limit)?;
                let held = count::<Num>(input, usize::MAX)?;
                let heights = (0..held)
                    .map(|_| value(input))
                    .collect::<Result<Vec<_>, _>>()?;
                let terrain = Terrain::read(cell, width, heights)
                    .filter(|terrain| terrain.id() == id)
                    .ok_or(StateDecodeError::Invalid)?;
                Self::Terrain(terrain.dressed(look), layer)
            }
            MODEL => Self::Model(value(input)?, value(input)?, value(input)?),
            BOX => Self::Box(value(input)?, value(input)?, value(input)?),
            WATER => Self::Water(Water::read(input)?),
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

fn value<T: Data>(input: &mut DataReader<'_, '_>) -> Result<T, StateDecodeError> {
    T::read(input).map_err(|_| StateDecodeError::Invalid)
}

fn word(input: &mut DataReader<'_, '_>) -> Result<u64, StateDecodeError> {
    value(input)
}

/// Read a count of entries that will be held, charging for them first.
fn count<T>(input: &mut DataReader<'_, '_>, limit: usize) -> Result<usize, StateDecodeError> {
    let count = usize::try_from(word(input)?).map_err(|_| StateDecodeError::Limit)?;
    if count > limit {
        return Err(StateDecodeError::Limit);
    }
    input.0.charge_allocation(
        count
            .checked_mul(size_of::<T>())
            .ok_or(StateDecodeError::Limit)?,
    )?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::StateBytes;

    use super::{
        super::{Built, Drawn},
        *,
    };
    use crate::{Layer, Mark, Model, Transform3d, vec3};

    fn level() -> Recipe {
        let solid = Layer::new("solid");
        let hill = Terrain::from_heights([[0, 1, 0], [0, 2, 1]], 4).material(crate::Color::GREEN);
        let pieces = [
            Solid::Terrain(hill, solid),
            Solid::Model(Model::cylinder(1, 2), Transform3d::at(1, 2, 3), Some(solid)),
            Solid::Model(Model::sphere(1), Transform3d::ORIGIN, None),
            Solid::Box(vec3(0, 1, 0), vec3(1, 2, 3), Layer::new("edge")),
        ];
        Recipe {
            next: 9,
            pieces: (3..)
                .zip(pieces)
                .map(|(id, solid)| Piece {
                    id: LevelPiece(id),
                    solid,
                })
                .collect(),
            marks: vec![(Mark::new("start"), vec3(4, 0, 1))],
        }
    }

    #[test]
    fn a_level_image_carries_every_piece_and_builds_the_same_level() {
        let level = level();
        let mut bytes = StateBytes::new(4_096);
        bytes.record(|digest| level.write_image(&mut DataWriter::new(digest)));
        let bytes = bytes.into_bytes().unwrap();
        let read = |bytes: &[u8], limit| {
            Recipe::read_image(&mut StateReader::new(bytes, 4_096).unwrap(), limit)
        };
        assert_eq!(read(&bytes, 4).unwrap(), level);
        assert!(matches!(read(&bytes, 3), Err(StateDecodeError::Limit)));
        assert!(read(&bytes[..bytes.len() - 1], 4).is_err());

        let mut plain = level.clone();
        plain.pieces.truncate(1);
        let Solid::Terrain(hill, _) = &mut plain.pieces[0].solid else {
            panic!("the first piece is the hill");
        };
        *hill = hill.clone().material(Terrain::plain());
        let mut old = StateBytes::new(4_096);
        old.record(|digest| plain.write_image(&mut DataWriter::new(digest)));
        assert_eq!(read(&old.into_bytes().unwrap(), 1).unwrap(), plain);

        let floor = Floor(Some(Layer::new("floor")));
        let (here, there) = (level.clone().hold(floor), read(&bytes, 4).unwrap());
        let (here, there) = (here.unwrap().built, there.hold(floor).unwrap().built);
        assert_eq!(here.bounds, there.bounds);
        assert_eq!(here.sources.len(), 4, "the ground and three solid pieces");
        let held = level.clone().hold(floor).unwrap();
        let drawn: Vec<_> = held
            .drawn()
            .map(|(piece, drawn)| match drawn {
                Drawn::Terrain(terrain, _) => (piece.0, terrain.origin()),
                Drawn::Model(model, pose) => {
                    assert!(model.size.x > 0);
                    (piece.0, pose.position)
                }
            })
            .collect();
        let hill = vec3(-4, 0, -2);
        assert_eq!(drawn, [(3, hill), (4, vec3(1, 2, 3)), (5, vec3(0, 0, 0))]);

        // Taking one piece away builds nothing that still stands.
        let mut fewer = level.clone();
        fewer.pieces.remove(1);
        let next = Built::compile(&fewer, floor, &here).unwrap();
        for source in &next.sources {
            let kept = here
                .kept(&source.solid, source.bit, &mut 0)
                .expect("unchanged piece");
            assert_eq!(kept.world_bounds(), source.fixed.world_bounds());
        }
        assert_eq!(next.sources.len(), 3);
    }
}

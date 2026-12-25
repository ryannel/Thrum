use std::{mem::size_of, sync::Arc};

use thrum_core::profile::{StateDecodeError, StateReader};

use thrum_land::Map;

use super::{
    BOX, FEEL, FILE, FROM_FILE, Feel, Floor, FromFile, Held, Known, LAMP, MADE_TERRAIN, MODEL,
    PLANTS, Piece, Recipe, SOIL_TERRAIN, Soil, SoilAsset, Solid, TERRAIN, Terrain, WATER, Water,
    file::Taken, plants::Plants,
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
            if let Some(from) = piece.from {
                piece.id.write(writer);
                FROM_FILE.write(writer);
                from.object.write(writer);
                from.print.write(writer);
            }
            piece.write_whole(writer);
            if let Solid::File(known) = &piece.solid {
                known.write_image(writer);
            }
            if let Solid::Terrain(terrain, _) = &piece.solid {
                terrain.cell().write(writer);
                (terrain.size().0 as u64).write(writer);
                (terrain.count() as u64).write(writer);
                writer
                    .digest
                    .bytes(&thrum_land::to_bytes(&terrain.heights()));
                if terrain.whole().is_none() {
                    write_soils(terrain.soils(), writer);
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
        // What a level file brought takes none of the scene's own.
        let held = count::<Piece>(&mut input, limit.saturating_add(FILE_PIECES))?;
        let mut pieces: Vec<Piece> = Vec::with_capacity(held);
        let mut last = 0;
        for _ in 0..held {
            let id: LevelPiece = value(&mut input)?;
            if id.0 <= last || id.0 > next {
                return Err(StateDecodeError::Invalid);
            }
            last = id.0;
            let made = crate::made::Made::default();
            let mut kind = value(&mut input)?;
            let mut from = None;
            if kind == FROM_FILE {
                let (object, print) = (word(&mut input)?, word(&mut input)?);
                from = Some(FromFile { object, print });
                if value::<LevelPiece>(&mut input)? != id {
                    return Err(StateDecodeError::Invalid);
                }
                kind = value(&mut input)?;
            }
            let mut feel = Feel::default();
            if kind == FEEL {
                feel = value(&mut input)?;
                if feel.is_plain() || feel.fault().is_some() {
                    return Err(StateDecodeError::Invalid);
                }
                kind = value(&mut input)?;
            }
            let solid = Solid::read(kind, &mut input)?;
            pieces.push(Piece {
                id,
                solid,
                made,
                feel,
                from,
            });
        }
        if pieces.iter().filter(|piece| piece.coded()).count() > limit {
            return Err(StateDecodeError::Limit);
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
    fn read(kind: u8, input: &mut DataReader<'_, '_>) -> Result<Self, StateDecodeError> {
        Ok(match kind {
            TERRAIN | MADE_TERRAIN | SOIL_TERRAIN => {
                let id: u128 = value(input)?;
                let material = if kind == MADE_TERRAIN {
                    value(input)?
                } else {
                    Terrain::plain()
                };
                let soils: u64 = if kind == SOIL_TERRAIN {
                    value(input)?
                } else {
                    0
                };
                let layer = value(input)?;
                let cell = value(input)?;
                let width = usize::try_from(word(input)?).map_err(|_| StateDecodeError::Limit)?;
                let held = count::<Num>(input, usize::MAX)?;
                let heights = input.0.read_slice(held * size_of::<Num>())?;
                let terrain = Terrain::read(cell, width, heights)
                    .filter(|terrain| terrain.id() == id)
                    .ok_or(StateDecodeError::Invalid)?;
                if kind != SOIL_TERRAIN {
                    return Ok(Self::Terrain(terrain.material(material), layer));
                }
                let terrain = read_soils(input)?
                    .into_iter()
                    .fold(terrain.bare(), Terrain::soil);
                if terrain.soils_name() != soils || terrain.check().is_err() {
                    return Err(StateDecodeError::Invalid);
                }
                Self::Terrain(terrain, layer)
            }
            MODEL => Self::Model(value(input)?, value(input)?, value(input)?),
            BOX => Self::Box(value(input)?, value(input)?, value(input)?),
            WATER => Self::Water(Water::read(input)?),
            PLANTS => Self::Plants(Plants::read(input)?),
            LAMP => Self::Lamp(value(input)?, value(input)?),
            FILE => Self::File(Arc::new(Known::read_image(input)?)),
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl Known {
    /// Write what its digest names by one number.
    fn write_image(&self, writer: &mut DataWriter<'_, '_>) {
        (self.marks.len() as u64).write(writer);
        for (mark, pose) in &self.marks {
            mark.write(writer);
            pose.write(writer);
        }
        (self.objects.len() as u64).write(writer);
        for taken in &self.objects {
            taken.object.write(writer);
            taken.spawned.write(writer);
            taken.place.write(writer);
            taken.rest.write(writer);
        }
    }

    fn read_image(input: &mut DataReader<'_, '_>) -> Result<Self, StateDecodeError> {
        let (level, print) = (value(input)?, word(input)?);
        let held = count::<(crate::Mark, crate::Transform3d)>(input, FILE_PIECES)?;
        let marks = (0..held)
            .map(|_| Ok((value(input)?, value(input)?)))
            .collect::<Result<_, StateDecodeError>>()?;
        let held = count::<Taken>(input, FILE_PIECES)?;
        let objects = (0..held)
            .map(|_| {
                Ok(Taken {
                    object: word(input)?,
                    spawned: value(input)?,
                    place: word(input)?,
                    rest: word(input)?,
                })
            })
            .collect::<Result<Vec<_>, StateDecodeError>>()?;
        if !objects.is_sorted_by_key(|taken| taken.object) {
            return Err(StateDecodeError::Invalid);
        }
        Ok(Self {
            level,
            print,
            marks,
            objects,
        })
    }
}

/// The most objects of a level file that an image is read with.
const FILE_PIECES: usize = 1 << 17;

/// Write each soil, and the picture of one that is painted.
fn write_soils(soils: &[Soil], writer: &mut DataWriter<'_, '_>) {
    (soils.len() as u64).write(writer);
    for soil in soils {
        soil.write(writer);
        if let Some(map) = soil.map() {
            map.size().write(writer);
            for grey in map.grey() {
                grey.write(writer);
            }
        }
    }
}

fn read_soils(input: &mut DataReader<'_, '_>) -> Result<Vec<Soil>, StateDecodeError> {
    let held = count::<Soil>(input, 128)?;
    let mut soils = Vec::with_capacity(held);
    for _ in 0..held {
        let made_of: SoilAsset = value(input)?;
        let covers: Num = value(input)?;
        let ranges: [Option<[Num; 2]>; 4] = value(input)?;
        let map = value::<Option<u128>>(input)?;
        let grass = value(input)?;
        let painted = match map {
            Some(id) => {
                let [width, height]: [u32; 2] = value(input)?;
                let pixels = usize::try_from(u64::from(width) * u64::from(height));
                let pixels = pixels.map_err(|_| StateDecodeError::Limit)?;
                input.0.charge_allocation(pixels)?;
                let grey = (0..pixels)
                    .map(|_| value(input))
                    .collect::<Result<Vec<u8>, _>>()?;
                let map = Map::from_grey(width, height, grey).ok_or(StateDecodeError::Invalid)?;
                Some((id, map))
            }
            None => None,
        };
        soils.push(Soil::from_parts(made_of, covers, ranges, painted, grass));
    }
    Ok(soils)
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
    use crate::{Color, Layer, Mark, Model, Transform3d, vec3};

    fn level() -> Recipe {
        let solid = Layer::new("solid");
        let hill = Terrain::from_heights([[0, 1, 0], [0, 2, 1]], 4).material(Color::GREEN);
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
                    made: crate::made::Made::default(),
                    feel: Feel {
                        friction: Num::from(id.min(1)) / 2,
                        bounce: Num::ZERO,
                    },
                    from: None,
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

        let flat = crate::Ground::flat().on(Layer::new("floor"));
        let floor = Floor::of(Some(&flat)).unwrap();
        let (here, there) = (level.clone().hold(floor.clone()), read(&bytes, 4).unwrap());
        let (here, there) = (
            here.unwrap().built,
            there.hold(floor.clone()).unwrap().built,
        );
        assert_eq!(here.bounds, there.bounds);
        assert_eq!(here.sources.len(), 4, "the ground and three solid pieces");
        let held = level.clone().hold(floor.clone()).unwrap();
        let drawn: Vec<_> = held
            .drawn()
            .map(|(piece, drawn)| match drawn {
                Drawn::Terrain(terrain) => (piece.0, terrain.origin()),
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
                .kept(
                    &source.solid,
                    source.bit,
                    None,
                    source.inside.as_ref(),
                    &mut 0,
                )
                .expect("unchanged piece");
            assert_eq!(kept.world_bounds(), source.fixed.world_bounds());
        }
        assert_eq!(next.sources.len(), 3);
    }

    #[test]
    fn what_a_file_brought_is_whole_in_an_image_and_one_number_in_a_digest() {
        let house = Solid::Model(Model::cuboid(1, 1, 1), Transform3d::ORIGIN, None);
        let lamp = crate::Light3d::point(Color::WHITE, 4);
        let known = Known {
            level: crate::LevelAsset::new("yard"),
            print: 5,
            marks: vec![(Mark::new("start"), Transform3d::at(1, 0, 0))],
            objects: vec![Taken {
                object: 7,
                spawned: true,
                place: 8,
                rest: 9,
            }],
        };
        let solids = [
            Solid::File(Arc::new(known)),
            house,
            Solid::Lamp(lamp, Transform3d::at(0, 3, 0)),
        ];
        let pieces = solids.into_iter().zip(1..);
        let level = Recipe {
            next: 3,
            pieces: pieces
                .map(|(solid, id)| Piece {
                    id: LevelPiece(id),
                    solid,
                    made: crate::made::Made::default(),
                    feel: Feel::default(),
                    from: (id > 1).then_some(FromFile {
                        object: id,
                        print: 11,
                    }),
                })
                .collect(),
            marks: Vec::new(),
        };
        let written = |write: &dyn Fn(&mut DataWriter<'_, '_>)| {
            let mut bytes = StateBytes::new(4_096);
            bytes.record(|digest| write(&mut DataWriter::new(digest)));
            bytes.into_bytes().unwrap()
        };
        let image = written(&|writer| level.write_image(writer));
        // The limit is on what the scene's own rules add.
        let read = Recipe::read_image(&mut StateReader::new(&image, 4_096).unwrap(), 0);
        assert_eq!(read.unwrap(), level);
        let digest = written(&|writer| level.encode(writer));
        assert_eq!(digest.len(), 16 + (8 + 1 + 16 + 8) + 2 * (8 + 1 + 16) + 8);
    }

    #[test]
    fn a_level_image_refuses_a_river_that_goes_on_for_ever() {
        let read = |far: Num| {
            let level = Recipe {
                next: 1,
                pieces: vec![Piece {
                    made: crate::made::Made::default(),
                    id: LevelPiece(1),
                    solid: Solid::Water(Water::river([(Num::ZERO, Num::ZERO), (far, far)])),
                    feel: Feel::default(),
                    from: None,
                }],
                marks: Vec::new(),
            };
            let mut bytes = StateBytes::new(4_096);
            bytes.record(|digest| level.write_image(&mut DataWriter::new(digest)));
            let bytes = bytes.into_bytes().unwrap();
            Recipe::read_image(&mut StateReader::new(&bytes, 4_096).unwrap(), 1).map(|_| ())
        };
        assert_eq!(read(Num::from(32_768)), Ok(()));
        assert_eq!(read(Num::from(1e30)), Err(StateDecodeError::Invalid));
    }

    #[test]
    fn a_level_image_carries_the_soils_and_the_map_one_is_painted_by() {
        use crate::MapAsset;

        /// Two pixels: white in the west and black in the east.
        const FILE: [u8; 68] = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1,
            8, 0, 0, 0, 0, 209, 73, 32, 86, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 248, 207, 0,
            0, 2, 1, 1, 0, 161, 30, 92, 117, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        let map = MapAsset::new("mud", 7, &FILE);
        let hill = Terrain::from_heights([[0, 0, 3], [0, 0, 3], [0, 0, 3]], 2)
            .material(SoilAsset::GRASS)
            .steep(SoilAsset::ROCK)
            .soil(Soil::new(SoilAsset::MUD).painted(map).repeats(4))
            .soil(
                Soil::new(SoilAsset::GRASS)
                    .above(9, 12)
                    .grass(0.9)
                    .flowers(Color::WHITE, 6),
            );
        let mut level = Recipe {
            next: 1,
            pieces: vec![Piece {
                id: LevelPiece(1),
                solid: Solid::Terrain(hill, Layer::new("rock")),
                made: crate::made::Made::default(),
                feel: Feel::default(),
                from: None,
            }],
            marks: Vec::new(),
        };
        let write = |level: &Recipe| {
            let mut bytes = StateBytes::new(4_096);
            bytes.record(|digest| level.write_image(&mut DataWriter::new(digest)));
            bytes.into_bytes().unwrap()
        };
        let read = |bytes: &[u8]| Recipe::read_image(&mut StateReader::new(bytes, 4_096)?, 1);
        let there = read(&write(&level)).unwrap();
        assert_eq!(there, level);
        let held = there.clone().hold(Floor::default()).unwrap();
        let soil = |x: i32| held.view(None, Num::ZERO).soil_at(vec3(x, 0, 0));
        assert_eq!(
            [soil(-2), soil(2)],
            [SoilAsset::MUD, SoilAsset::ROCK].map(Some)
        );

        // Another soil is another ground.
        let Solid::Terrain(hill, _) = &mut level.pieces[0].solid else {
            panic!("a hill");
        };
        *hill = hill.clone().shore(SoilAsset::SAND);
        assert_ne!(read(&write(&level)).unwrap(), there);
    }
}

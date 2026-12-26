//! What a game's rules know of its model files.
//!
//! A picture of a model is cooked into a store that only a screen reads. The rules of a game run
//! where there is no screen, on a server and in a test, and have to know the same model: which of
//! it is solid, and what a level made in a modelling program holds. That is this file. The game
//! command writes it beside the game's other generated names, the game carries its bytes, and a
//! running game reads it again after a save.
//!
//! The format is little-endian words with nothing in it that a reader has to work out: a mesh is
//! its corners and triangles, a hull its corners and faces.

mod bytes;
#[cfg(test)]
mod tests;

pub use bytes::Broken;

use bytes::{Reader, Writer};

/// Everything the models and levels of one game say to its rules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scenery {
    /// How solid each model is.
    pub models: Vec<Solids>,
    /// Every level file.
    pub levels: Vec<Level>,
}

/// How solid one model is, in its own frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solids {
    /// The model's name in the catalog.
    pub model: String,
    /// The surface of what stands still. Nothing where the maker said that nothing is solid.
    pub surface: Option<Surface>,
    /// The hulls of what moves.
    pub hulls: Vec<Hull>,
    /// How far the surface strays from what is drawn, in metres, at most.
    pub away: f32,
    /// Who shaped it.
    pub by: By,
    /// One number for what it was made from, so that it need not be made again.
    pub source: u64,
}

/// Where the solid shape of a model comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    /// Its own triangles.
    #[default]
    Triangles,
    /// Its triangles, with fewer of them.
    Fewer,
    /// Shapes the maker put in the file for it.
    Maker,
}

/// A triangle mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    /// Corners in metres.
    pub corners: Vec<[f32; 3]>,
    /// Each triangle by the places of its corners, counter-clockwise from the front.
    pub triangles: Vec<[u32; 3]>,
}

/// A convex solid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hull {
    /// Corners in metres.
    pub corners: Vec<[f32; 3]>,
    /// Each face by the places of its corners, counter-clockwise from outside.
    pub faces: Vec<Vec<u8>>,
}

/// A level file: everything in it by name, where it stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    /// The level's name in the catalog.
    pub name: String,
    /// The models it draws. Copies of one share an entry.
    pub models: Vec<LevelModel>,
    /// What stands in it, in the order of the file.
    pub things: Vec<Thing>,
    /// One number for what it was made from, so that it need not be made again.
    pub source: u64,
}

/// One model a level draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelModel {
    /// Its name in the catalog and the store.
    pub name: String,
    /// Least corner of the box it fills.
    pub low: [f32; 3],
    /// Greatest corner of the box it fills.
    pub high: [f32; 3],
    /// Whether a copy of it is drawn. One that is only solid has no picture.
    pub drawn: bool,
}

/// One object of a level.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// Its name in the modelling program.
    pub name: String,
    /// The names of what it hangs under, outermost first.
    pub under: Vec<String>,
    /// Where it stands.
    pub place: Place,
    /// What it is.
    pub kind: Kind,
    /// The properties its maker gave it.
    pub values: Vec<(String, Value)>,
}

/// Where an object of a level stands, which way it is turned and how large it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Metres from the level's origin.
    pub at: [f32; 3],
    /// A unit quaternion, x, y, z and w.
    pub turn: [f32; 4],
    /// Its size on its own axes, against the model's.
    pub size: [f32; 3],
}

impl Default for Place {
    fn default() -> Self {
        Self {
            at: [0.0; 3],
            turn: [0.0, 0.0, 0.0, 1.0],
            size: [1.0; 3],
        }
    }
}

/// What an object of a level is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kind {
    /// A place with a name.
    #[default]
    Mark,
    /// A copy of one of the level's models.
    Model {
        /// Which one.
        model: u32,
        /// How solid the maker wants this copy.
        solid: Wish,
    },
    /// A lamp.
    Lamp(Lamp),
    /// A camera.
    Camera {
        /// The angle it sees from bottom to top, in radians.
        tall: f32,
        /// How near it sees, in metres.
        near: f32,
    },
}

/// How solid a maker wants an object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wish {
    /// As it looks.
    #[default]
    AsItLooks,
    /// The box around it.
    Box,
    /// Not at all.
    Nothing,
    /// Solid, and not drawn.
    Unseen,
}

/// A lamp of a level.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lamp {
    /// Red, green and blue of its light, linear.
    pub color: [f32; 3],
    /// How bright it is towards what it lights, in candela.
    pub candela: f32,
    /// How far it reaches in metres, or nothing where the file sets no end to it.
    pub reach: Option<f32>,
    /// The half angles of a spot where it starts to fade and where it ends, in radians.
    pub cone: Option<[f32; 2]>,
}

/// The value of a property.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// True or false.
    Bool(bool),
    /// A whole number.
    Whole(i64),
    /// A number.
    Number(f64),
    /// Words.
    Words(String),
    /// Several values in order.
    List(Vec<Value>),
    /// Values by name.
    Group(Vec<(String, Value)>),
}

impl Level {
    /// How far an object reaches from the level's origin along any axis, in metres.
    #[must_use]
    pub fn reach(&self, thing: &Thing) -> f32 {
        let Place { at, turn, size } = thing.place;
        let model = match thing.kind {
            Kind::Model { model, .. } => self.models.get(model as usize),
            _ => None,
        };
        let [low, high] = model.map_or([[0.0; 3]; 2], |model| [model.low, model.high]);
        let farthest =
            |place: [f32; 3]| place.iter().fold(0.0_f32, |far, axis| far.max(axis.abs()));
        (0..8).fold(0.0, |far, corner| {
            let own = std::array::from_fn(|axis| {
                let end = if corner >> axis & 1 == 0 { low } else { high };
                end[axis] * size[axis]
            });
            let turned = turned(own, turn);
            far.max(farthest(std::array::from_fn(|axis| {
                at[axis] + turned[axis]
            })))
        })
    }
}

/// A place turned by a unit quaternion.
fn turned(at: [f32; 3], [x, y, z, w]: [f32; 4]) -> [f32; 3] {
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let once = cross([x, y, z], at).map(|axis| axis * 2.0);
    let twice = cross([x, y, z], once);
    std::array::from_fn(|axis| at[axis] + w * once[axis] + twice[axis])
}

const MAGIC: [u8; 4] = *b"THRW";
/// Raised when what a file says, or how it is made, changes.
pub const VERSION: u32 = 1;

impl Scenery {
    /// The file's bytes.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Writer::default();
        out.raw(&MAGIC);
        out.word(VERSION);
        out.list(&self.models, |out, model| {
            out.words(&model.model);
            out.option(model.surface.as_ref(), |out, surface| {
                out.list(&surface.corners, |out, corner| out.numbers(corner));
                out.list(&surface.triangles, |out, triangle| {
                    for corner in triangle {
                        out.word(*corner);
                    }
                });
            });
            out.list(&model.hulls, |out, hull| {
                out.list(&hull.corners, |out, corner| out.numbers(corner));
                out.list(&hull.faces, |out, face| {
                    out.list(face, |out, corner| out.raw(&[*corner]));
                });
            });
            out.numbers(&[model.away]);
            out.raw(&[match model.by {
                By::Triangles => 0,
                By::Fewer => 1,
                By::Maker => 2,
            }]);
            out.long(model.source);
        });
        out.list(&self.levels, |out, level| {
            out.words(&level.name);
            out.list(&level.models, |out, model| {
                out.words(&model.name);
                out.numbers(&model.low);
                out.numbers(&model.high);
                out.raw(&[u8::from(model.drawn)]);
            });
            out.list(&level.things, Writer::thing);
            out.long(level.source);
        });
        out.bytes
    }

    /// Read a file.
    ///
    /// # Errors
    /// Reports a file that another version wrote, or one that is cut short or no such file.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Broken> {
        let mut from = Reader::new(bytes);
        if from.raw::<4>()? != MAGIC {
            return Err(Broken::Other);
        }
        let version = from.word()?;
        if version != VERSION {
            return Err(Broken::Version(version));
        }
        let models = from.list(|from| {
            Ok(Solids {
                model: from.words()?,
                surface: from.option(|from| {
                    Ok(Surface {
                        corners: from.list(Reader::numbers)?,
                        triangles: from
                            .list(|from| Ok([from.word()?, from.word()?, from.word()?]))?,
                    })
                })?,
                hulls: from.list(|from| {
                    Ok(Hull {
                        corners: from.list(Reader::numbers)?,
                        faces: from.list(|from| from.list(|from| Ok(from.raw::<1>()?[0])))?,
                    })
                })?,
                away: from.numbers::<1>()?[0],
                by: match from.raw::<1>()?[0] {
                    0 => By::Triangles,
                    1 => By::Fewer,
                    2 => By::Maker,
                    _ => return Err(Broken::Other),
                },
                source: from.long()?,
            })
        })?;
        let levels = from.list(|from| {
            Ok(Level {
                name: from.words()?,
                models: from.list(|from| {
                    Ok(LevelModel {
                        name: from.words()?,
                        low: from.numbers()?,
                        high: from.numbers()?,
                        drawn: from.raw::<1>()?[0] != 0,
                    })
                })?,
                things: from.list(Reader::thing)?,
                source: from.long()?,
            })
        })?;
        from.end()?;
        Ok(Self { models, levels })
    }
}

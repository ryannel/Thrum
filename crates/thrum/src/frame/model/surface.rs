//! Surfaces made by rule: what lies on a shape, in what colours, at what size and how old.
use crate::{
    Angle, Color, Data, Material, Num, SoilAsset, SpriteAsset,
    data::{DataReader, DataWriter, InvalidData},
    level3d::MadeOf,
};

/// What is laid on a shape. The numbers are in saves.
#[derive(Data, Copy, Eq)]
pub(crate) enum Pattern {
    /// Nothing: one material, which only the years change.
    Coat,
    Stripes,
    Checks,
    Paper,
    Wood,
    Planks,
    Tiles,
    Brick,
    Stone,
    Plaster,
    Cloth,
    Rust,
    /// The pictures of a soil, over and over.
    Soil,
    /// A picture of the game's own, once in the middle of each side.
    Hung,
    /// The same, over and over.
    Papered,
}

/// What a [`Material`] lays on its shape. Its first colour is the material's.
#[derive(Data, Copy)]
pub(crate) struct Laid {
    pub(crate) pattern: Pattern,
    /// The identity of the picture, or zeros.
    picture: [u32; 4],
    pub(crate) second: Color,
    pub(crate) size: Num,
    pub(crate) turn: Angle,
    pub(crate) age: Num,
}

impl Laid {
    /// The identity in the asset catalog of the picture that it shows.
    pub(crate) fn picture(&self) -> u128 {
        (0..4).fold(0, |id, part| {
            id | u128::from(self.picture[part]) << (32 * part)
        })
    }
}

/// What covers a model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cover {
    /// One material all over.
    Plain,
    /// An asset's own materials, with the colour multiplied over theirs.
    Own,
    Laid(Laid),
}

impl Cover {
    pub(crate) const fn laid(&self) -> Option<&Laid> {
        match self {
            Self::Laid(laid) => Some(laid),
            _ => None,
        }
    }
}

/// The first byte is the one that said, before there were surfaces, whether a material was an asset's
/// own.
impl Data for Cover {
    const SCHEMA: &'static str = "thrum::Cover";
    const MAX_ENCODED_BYTES: usize = 1 + Laid::MAX_ENCODED_BYTES;

    fn same_encoding(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Laid(a), Self::Laid(b)) => a.same_encoding(b),
            _ => self == other,
        }
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        match self {
            Self::Plain => 0_u8.write(writer),
            Self::Own => 1_u8.write(writer),
            Self::Laid(laid) => {
                2_u8.write(writer);
                laid.write(writer);
            }
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(match u8::read(reader)? {
            0 => Self::Plain,
            1 => Self::Own,
            2 => Self::Laid(Laid::read(reader)?),
            _ => return Err(InvalidData),
        })
    }
}

fn darker(color: Color, by: Num) -> Color {
    let [r, g, b, a] = color.0;
    Color([r * by, g * by, b * by, a])
}

/// Surfaces that need no picture. Each lies on any shape and on any piece of a level at its true size in
/// metres, goes on from one piece of a level to the next, and has a relief that takes the light.
impl Material {
    fn lay(self, pattern: Pattern, second: Color, size: Num) -> Self {
        Self {
            cover: Cover::Laid(Laid {
                pattern,
                picture: [0; 4],
                second,
                size,
                turn: Angle::ZERO,
                age: Num::ZERO,
            }),
            ..self
        }
    }

    /// Upright stripes of two colours, a tenth of a metre wide each.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _wall = Model::cuboid(6, 3, 0.2)
    ///     .material(Material::stripes(Color::hex(0x6d7f6a), Color::hex(0x87967f)));
    /// ```
    pub fn stripes(first: Color, second: Color) -> Self {
        Self::matte(first).lay(Pattern::Stripes, second, Num::ratio(1, 10))
    }

    /// Smooth squares of two colours, 0.4 m wide each, as a stone floor has.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _hall = Model::cuboid(6, 0.1, 6).material(Material::checks(Color::WHITE, Color::hex(0x22201f)));
    /// ```
    pub fn checks(first: Color, second: Color) -> Self {
        let polished = Self::matte(first).roughness(Num::ratio(3, 10));
        polished.lay(Pattern::Checks, second, Num::ratio(2, 5))
    }

    /// Wallpaper with a figure of flowers in the second colour, which comes again every 0.4 m.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _wall = Model::cuboid(6, 3, 0.2)
    ///     .material(Material::paper(Color::hex(0x5c2f33), Color::hex(0x9a7550)));
    /// ```
    pub fn paper(first: Color, second: Color) -> Self {
        Self::matte(first).lay(Pattern::Paper, second, Num::ratio(2, 5))
    }

    /// One piece of wood, its grain along its longest side: a table's top, a post or a door.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _leg = Model::cuboid(0.08, 0.7, 0.08).material(Material::wood(Color::hex(0x7a5233)));
    /// ```
    pub fn wood(color: Color) -> Self {
        let waxed = Self::matte(color).roughness(Num::ratio(3, 5));
        waxed.lay(Pattern::Wood, darker(color, Num::ratio(3, 10)), Num::ONE)
    }

    /// Boards of many lengths and tones, side by side and 0.14 m wide.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let floor = Material::planks(Color::hex(0x7a5233)).aged(0.4);
    /// let _upright = floor.turned(Angle::degrees(90));
    /// ```
    pub fn planks(color: Color) -> Self {
        let waxed = Self::matte(color).roughness(Num::ratio(11, 20));
        let gap = darker(color, Num::ratio(1, 10));
        waxed.lay(Pattern::Planks, gap, Num::ratio(7, 50))
    }

    /// Glazed square tiles of 0.15 m, with joints of the second colour.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _bath = Material::tiles(Color::hex(0xdfe6e2)).and(Color::hex(0x7d8480)).sized(0.1);
    /// ```
    pub fn tiles(color: Color) -> Self {
        let glazed = Self::matte(color).roughness(Num::ratio(9, 50));
        glazed.lay(Pattern::Tiles, Color::hex(0x8f_89_7e), Num::ratio(3, 20))
    }

    /// Bricks 0.22 m long, in mortar of the second colour.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _cellar = Material::brick(Color::hex(0x8a4634)).aged(0.6);
    /// ```
    pub fn brick(color: Color) -> Self {
        let mortar = Color::hex(0xa3_9a_8c);
        Self::matte(color).lay(Pattern::Brick, mortar, Num::ratio(11, 50))
    }

    /// Hewn stones of many sizes, about half a metre long, in mortar of the second colour.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _tower = Material::stone(Color::hex(0x8c877c)).sized(0.7);
    /// ```
    pub fn stone(color: Color) -> Self {
        let mortar = Color::hex(0x5f_59_4f);
        Self::matte(color).lay(Pattern::Stone, mortar, Num::ratio(1, 2))
    }

    /// Plaster as a trowel left it. As it ages it cracks and comes away from what the second colour is.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _ceiling = Material::plaster(Color::hex(0xd8cfbf)).and(Color::hex(0x7d5a44)).aged(0.5);
    /// ```
    pub fn plaster(color: Color) -> Self {
        let under = Color::hex(0x6b_5f_52);
        Self::matte(color).lay(Pattern::Plaster, under, Num::ratio(8, 5))
    }

    /// Woven cloth. With a second colour it is checked, in squares of 0.05 m.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _sack = Material::cloth(Color::hex(0x9c8560));
    /// let _tablecloth = Material::cloth(Color::RED).and(Color::WHITE);
    /// ```
    pub fn cloth(color: Color) -> Self {
        let dull = Self::matte(color).roughness(Num::ratio(19, 20));
        dull.lay(Pattern::Cloth, color, Num::ratio(1, 20))
    }

    /// Metal that half rusted away: less of it with a smaller [`aged`](Self::aged), more with a larger. The
    /// second colour is the rust's.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _pipe = Material::rust(Color::GREY).aged(0.3);
    /// ```
    pub fn rust(metal: Color) -> Self {
        let rust = Color::hex(0x8f_4f_2b);
        let bare = Self::metal(metal).roughness(Num::ratio(2, 5));
        bare.lay(Pattern::Rust, rust, Num::ONE)
            .aged(Num::ratio(1, 2))
    }

    /// A picture of the game's own, one metre wide in the middle of each side of the shape and as high as
    /// its file has it: a poster, a painting, a sign. [`sized`](Self::sized) sets its width, and
    /// [`repeated`](Self::repeated) lays it over and over instead. What it does not cover is of the second
    /// colour, and so is what its file leaves clear.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # mod art { pub const PORTRAIT: thrum::SpriteAsset = thrum::SpriteAsset::new("portrait"); }
    /// let _portrait = Model::cuboid(0.6, 0.8, 0.03).material(Material::picture(art::PORTRAIT).sized(0.6));
    /// ```
    pub fn picture(picture: SpriteAsset) -> Self {
        let paper = Self::matte(Color::WHITE).roughness(Num::ratio(7, 10));
        paper
            .lay(Pattern::Hung, Color::hex(0xd8_d2_c6), Num::ONE)
            .showing(picture.id)
    }

    fn showing(mut self, id: u128) -> Self {
        if let Cover::Laid(laid) = &mut self.cover {
            laid.picture = std::array::from_fn(|part| {
                u32::try_from(id >> (32 * part) & u128::from(u32::MAX)).unwrap_or(0)
            });
        }
        self
    }

    /// Lay a [`picture`](Self::picture) over and over, as a paper that the game brings.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # mod art { pub const VINES: thrum::SpriteAsset = thrum::SpriteAsset::new("vines"); }
    /// let _wall = Material::picture(art::VINES).sized(0.5).repeated();
    /// ```
    #[must_use]
    pub fn repeated(self) -> Self {
        self.with(|laid| {
            if laid.pattern == Pattern::Hung {
                laid.pattern = Pattern::Papered;
            }
        })
    }

    fn with(mut self, change: impl FnOnce(&mut Laid)) -> Self {
        if let Cover::Laid(laid) = &mut self.cover {
            change(laid);
        }
        self
    }

    /// Set a surface's second colour: the joints of tiles, the mortar of bricks and stones, what is under
    /// plaster, or the other threads of cloth.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _white_joints = Material::brick(Color::hex(0x3a3634)).and(Color::hex(0xd6d0c4));
    /// ```
    #[must_use]
    pub fn and(self, second: Color) -> Self {
        self.with(|laid| laid.second = second)
    }

    /// Set the size of a surface's pieces in metres: how wide a stripe, a board, a tile or a picture is, how
    /// long a brick or a stone, and how far it is until a paper, plaster or a soil comes again.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _small_tiles = Material::tiles(Color::WHITE).sized(0.05);
    /// ```
    #[must_use]
    pub fn sized(self, metres: impl Into<Num>) -> Self {
        let metres = metres.into();
        self.with(|laid| laid.size = metres.max(Num::ratio(1, 1000)))
    }

    /// Set how old a surface is, from new at 0 to worn out at 1. It gets stained and scratched, its edges
    /// wear first, its joints open, plaster cracks and metal rusts. A plain material ages too.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _old_door = Material::matte(Color::hex(0x35503f)).aged(0.7);
    /// ```
    #[must_use]
    pub fn aged(self, share: impl Into<Num>) -> Self {
        let share = share.into().max(Num::ZERO).min(Num::ONE);
        let laid = match self.cover {
            Cover::Plain if self.metal => {
                let as_rust = Self::rust(self.color);
                Self {
                    cover: as_rust.cover,
                    ..self
                }
            }
            Cover::Plain => self.lay(Pattern::Coat, self.color, Num::ONE),
            Cover::Own | Cover::Laid(_) => self,
        };
        laid.with(|laid| laid.age = share)
    }

    /// Turn a surface on its shape, to the left for a positive angle. Boards lie level until then.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _upright_boards = Material::planks(Color::hex(0x6b4a2f)).turned(Angle::degrees(90));
    /// ```
    #[must_use]
    pub fn turned(self, angle: Angle) -> Self {
        self.with(|laid| laid.turn = angle)
    }
}

/// A soil on a shape, such as a rock or a heap of sand: its picture covers 2.5 m, comes again after that,
/// and stands upright on a wall.
impl From<SoilAsset> for Material {
    fn from(soil: SoilAsset) -> Self {
        match soil.0 {
            MadeOf::Plain(material) => material,
            MadeOf::Pictures(name) => Self::matte(Color::WHITE)
                .roughness(1)
                .lay(Pattern::Soil, soil.colour(), Num::ratio(5, 2))
                .showing(name.id),
        }
    }
}

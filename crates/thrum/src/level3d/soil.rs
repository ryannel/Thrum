use std::{fmt, sync::Arc};

use thrum_core::profile::{Number, StateEncode};
use thrum_land::{Map, Patches};

use super::grass::Grass;
use crate::{
    Angle, Color, Data, Material, Num,
    data::{DataWriter, schema_id},
    frame::model::Name,
    num,
};

/// What ground is made of: a soil from the game's asset catalog, one that Thrum makes itself, a
/// colour or a [`Material`].
///
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn height(x: Num, z: Num) -> Num { (x + z) / 8 }
/// fn slope(scene: &mut Scene) {
///     scene.ground(Terrain::shaped(256, 1, height).material(SoilAsset::GRASS).on(GROUND));
/// }
/// fn footstep(level: Level3d, walker: Single<&Transform3d, With<Player>>) -> bool {
///     level.soil_at(walker.position) == Some(SoilAsset::GRASS)
/// }
/// ```
#[derive(Data, Copy)]
pub struct SoilAsset(pub(crate) MadeOf);

#[derive(Data, Copy)]
pub(crate) enum MadeOf {
    /// Pictures: from the catalog, or made by Thrum.
    Pictures(Name),
    /// One material all over.
    Plain(Material),
}

impl SoilAsset {
    /// Meadow grass, short and a little dry.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn height(x: Num, _z: Num) -> Num { x / 8 }
    /// fn meadow() -> Terrain { Terrain::shaped(256, 1, height).material(SoilAsset::GRASS) }
    /// ```
    pub const GRASS: Self = Self::new("thrum/grass");
    /// Grey rock, split and weathered.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _cliffs = Soil::new(SoilAsset::ROCK).steep(24, 34);
    /// ```
    pub const ROCK: Self = Self::new("thrum/rock");
    /// Wet brown mud with stones in it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _bare = Soil::new(SoilAsset::MUD).patchy(40, 0.3);
    /// ```
    pub const MUD: Self = Self::new("thrum/mud");
    /// Wind-packed snow.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _tops = Soil::new(SoilAsset::SNOW).above(220, 260);
    /// ```
    pub const SNOW: Self = Self::new("thrum/snow");
    /// Rippled sand.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _beach = Soil::new(SoilAsset::SAND).below(3, 1);
    /// ```
    pub const SAND: Self = Self::new("thrum/sand");
    /// Loose grey stones.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _shingle = Soil::new(SoilAsset::GRAVEL).below(4, 2);
    /// ```
    pub const GRAVEL: Self = Self::new("thrum/gravel");

    /// Name a soil of the asset catalog. The catalog writes this.
    ///
    /// ```
    /// const MOSS: thrum::SoilAsset = thrum::SoilAsset::new("soils/moss");
    /// ```
    pub const fn new(name: &'static str) -> Self {
        Self(MadeOf::Pictures(Name {
            id: schema_id(name, &[]),
            label: Some(name),
        }))
    }

    /// The catalog's name for it, unless it is one material.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) const fn name(self) -> Option<&'static str> {
        match self.0 {
            MadeOf::Pictures(name) => name.label,
            MadeOf::Plain(_) => None,
        }
    }

    /// Its colour from far off.
    pub(crate) fn colour(self) -> Color {
        self.material().color
    }

    /// The one material that is most like it.
    pub(crate) fn material(self) -> Material {
        if let MadeOf::Plain(material) = self.0 {
            return material;
        }
        let made = Self::MADE.iter().find(|(made, _)| *made == self);
        Material::matte(Color::hex(made.map_or(0x76_73_6c, |&(_, colour)| colour)))
    }

    /// The soils that Thrum makes itself, in the order the picture knows them by, and the colour of
    /// each from far off.
    pub(crate) const MADE: [(Self, u32); 6] = [
        (Self::GRASS, 0x56_60_3a),
        (Self::ROCK, 0x76_73_6c),
        (Self::MUD, 0x4d_41_36),
        (Self::SNOW, 0xdf_e4_ea),
        (Self::SAND, 0xb5_9a_72),
        (Self::GRAVEL, 0x7d_7a_74),
    ];
}

impl fmt::Display for SoilAsset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            MadeOf::Pictures(name) => write!(f, "{name:?}"),
            MadeOf::Plain(material) => write!(f, "{:?}", material.color.0.map(Num::float)),
        }
    }
}

impl From<Material> for SoilAsset {
    fn from(material: Material) -> Self {
        Self(MadeOf::Plain(material))
    }
}

impl From<Color> for SoilAsset {
    fn from(color: Color) -> Self {
        Material::matte(color).into()
    }
}

/// A grey picture that says where a [`Soil`] lies, such as `art::MUD_MAP`, from
/// `assets/mud.map.png`. It covers the whole ground, with north at its top.
///
/// ```
/// use thrum::{MapAsset, prelude::*};
/// fn path(map: MapAsset) -> Soil { Soil::new(SoilAsset::MUD).painted(map) }
/// ```
#[derive(Clone, Copy)]
pub struct MapAsset {
    name: &'static str,
    /// Hash of the file.
    id: u128,
    file: &'static [u8],
}

impl MapAsset {
    /// Name a map of the asset catalog, with the hash of its file and the file itself, a PNG. The
    /// catalog writes this.
    ///
    /// ```
    /// const PATH: thrum::MapAsset = thrum::MapAsset::new("path", 0x1c5e, b"the bytes of path.map.png");
    /// ```
    pub const fn new(name: &'static str, id: u128, file: &'static [u8]) -> Self {
        Self { name, id, file }
    }
}

impl fmt::Debug for MapAsset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// One soil of a [`Terrain`](crate::Terrain), and where it lies over the soils before it: wherever
/// all that is asked of it is true.
///
/// ```
/// use thrum::prelude::*;
/// fn height(x: Num, z: Num) -> Num { x * z / 100 }
/// fn hill() -> Terrain {
///     Terrain::shaped(256, 1, height)
///         .material(SoilAsset::GRASS)
///         .soil(Soil::new(SoilAsset::MUD).patchy(40, 0.3))
///         .soil(Soil::new(SoilAsset::ROCK).steep(24, 34))
///         .soil(Soil::new(SoilAsset::SNOW).above(120, 150))
/// }
/// ```
#[derive(Clone, PartialEq)]
pub struct Soil {
    pub(crate) made_of: SoilAsset,
    /// Metres of ground its picture covers.
    pub(crate) covers: Num,
    steep: Option<[Num; 2]>,
    above: Option<[Num; 2]>,
    below: Option<[Num; 2]>,
    patchy: Option<[Num; 2]>,
    painted: Option<Painted>,
    /// What was said of the grass on it, if anything was.
    pub(super) grass: Option<Grass>,
}

/// A map that was read, or why it was not.
#[derive(Clone)]
struct Painted {
    id: u128,
    map: Result<Arc<Map>, String>,
}

/// The name of the map that water makes as it is poured.
const SHORE: u128 = 0x73_686f_7265;

impl PartialEq for Painted {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl fmt::Debug for Soil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.made_of)?;
        for (name, range) in [
            ("steep", self.steep),
            ("above", self.above),
            ("below", self.below),
            ("patchy", self.patchy),
        ] {
            if let Some([from, to]) = range.map(|range| range.map(Num::float)) {
                write!(f, " {name}({from}, {to})")?;
            }
        }
        if let Some(painted) = &self.painted {
            if painted.id == SHORE {
                write!(f, " beside water")?;
            } else {
                write!(f, " painted({:032x})", painted.id)?;
            }
        }
        if let Some(grass) = &self.grass {
            write!(f, " {grass}")?;
        }
        Ok(())
    }
}

fn pair(from: impl Into<Num>, to: impl Into<Num>) -> [Num; 2] {
    [from.into(), to.into()]
}

impl Soil {
    /// A soil that lies everywhere, until it is told where.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _snow = Soil::new(SoilAsset::SNOW).above(220, 260);
    /// ```
    pub fn new(made_of: impl Into<SoilAsset>) -> Self {
        Self {
            made_of: made_of.into(),
            covers: Num::ratio(5, 2),
            steep: None,
            above: None,
            below: None,
            patchy: None,
            painted: None,
            grass: None,
        }
    }

    /// A soil that lies beside water and under it, and so nowhere until some is poured.
    pub(super) fn beside_water(made_of: impl Into<SoilAsset>) -> Self {
        let nowhere = Map::from_grey(1, 1, vec![0]).expect("one pixel is a map");
        Self {
            painted: Some(Painted {
                id: SHORE,
                map: Ok(Arc::new(nowhere)),
            }),
            ..Self::new(made_of)
        }
    }

    /// Lay it on slopes: none under `from` degrees, more and more up to `to`, and all above.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _rock = Soil::new(SoilAsset::ROCK).steep(24, 34);
    /// ```
    #[must_use]
    pub fn steep(mut self, from: impl Into<Num>, to: impl Into<Num>) -> Self {
        self.steep = Some(pair(from, to));
        self
    }

    /// The name of the pictures it is made of, or none for one material all over.
    pub(super) const fn pictures(&self) -> Option<u128> {
        match self.made_of.0 {
            MadeOf::Pictures(name) => Some(name.id),
            MadeOf::Plain(_) => None,
        }
    }

    /// Whether it lies where the ground is steep.
    #[cfg(feature = "play")]
    pub(crate) const fn is_steep(&self) -> bool {
        self.steep.is_some()
    }

    /// Lay it on high ground: none under a height of `from` metres, more and more up to `to`, and
    /// all above.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _snow = Soil::new(SoilAsset::SNOW).above(220, 260);
    /// ```
    #[must_use]
    pub fn above(mut self, from: impl Into<Num>, to: impl Into<Num>) -> Self {
        self.above = Some(pair(from, to));
        self
    }

    /// Lay it on low ground: none over a height of `from` metres, more and more down to `to`, and
    /// all below.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _shingle = Soil::new(SoilAsset::GRAVEL).below(4, 2);
    /// ```
    #[must_use]
    pub fn below(mut self, from: impl Into<Num>, to: impl Into<Num>) -> Self {
        self.below = Some(pair(from, to));
        self
    }

    /// Lay it where a grey picture over the whole ground is white. North is at the picture's top.
    ///
    /// ```
    /// use thrum::{MapAsset, prelude::*};
    /// fn path(map: MapAsset) -> Soil { Soil::new(SoilAsset::MUD).painted(map) }
    /// ```
    #[must_use]
    pub fn painted(mut self, map: MapAsset) -> Self {
        let read = Map::from_png(map.file).map(Arc::new);
        self.painted = Some(Painted {
            id: map.id,
            map: read.map_err(|error| format!("the map {}: {error}", map.name)),
        });
        self
    }

    /// Lay it in patches some `wide` metres across, over a `share` of the ground from 0 to 1.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _bare = Soil::new(SoilAsset::MUD).patchy(40, 0.3);
    /// ```
    #[must_use]
    pub fn patchy(mut self, wide: impl Into<Num>, share: impl Into<Num>) -> Self {
        self.patchy = Some(pair(wide, share));
        self
    }

    /// Say how many metres of ground its picture covers. It is 2.5 m until then.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _coarse = Soil::new(SoilAsset::ROCK).repeats(4);
    /// ```
    #[must_use]
    pub fn repeats(mut self, metres: impl Into<Num>) -> Self {
        self.covers = metres.into();
        self
    }

    /// What is wrong with it.
    pub(super) fn fault(&self) -> Option<String> {
        let soil = self.made_of;
        let ranges = [self.steep, self.above, self.below, self.patchy];
        let mut numbers = ranges.iter().flatten().flatten();
        if numbers.any(|number| !number.0.is_finite()) {
            return Some(format!("{self:?} has a number that is not finite"));
        }
        if !(self.covers.0.is_finite() && self.covers > 0) {
            return Some(format!("{soil} repeats every {} m", self.covers.float()));
        }
        if let Some([wide, _]) = self.patchy
            && wide <= 0
        {
            return Some(format!("{soil} lies in patches of {} m", wide.float()));
        }
        if let Some(fault) = self.grass_fault() {
            return Some(fault);
        }
        let map = self.painted.as_ref()?.map.as_ref();
        map.err().map(|error| format!("{soil}: {error}"))
    }

    /// Where it lies, as the ground works it out, beside water that has this `shore`.
    pub(super) fn lies(&self, shore: Option<&Arc<Map>>) -> thrum_land::Soil {
        let beside = self
            .painted
            .as_ref()
            .is_some_and(|painted| painted.id == SHORE);
        let near = shore.filter(|_| beside).map(Arc::clone);
        let raw = |[a, b]: [Num; 2]| [a.0, b.0];
        let sorted = |range: Option<[Num; 2]>| range.map(|[a, b]| raw([a.min(b), a.max(b)]));
        thrum_land::Soil {
            steep: sorted(self.steep.map(|range| range.map(rise))),
            above: sorted(self.above),
            below: sorted(self.below).map(|[low, high]| [high, low]),
            painted: self
                .painted
                .as_ref()
                .filter(|_| near.is_none())
                .and_then(|painted| painted.map.as_ref().ok().map(Arc::clone)),
            patches: self
                .patchy
                .map(|[wide, share]| Patches::new(wide.0, share.0)),
            near,
        }
    }

    /// Whether it is one material that lies everywhere, as ground had before it had soils.
    pub(super) fn plain(&self) -> Option<Material> {
        let MadeOf::Plain(material) = self.made_of.0 else {
            return None;
        };
        (*self == Self::new(material)).then_some(material)
    }

    /// Write it for a digest, which names its map.
    pub(super) fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.made_of.write(writer);
        self.covers.write(writer);
        for range in [self.steep, self.above, self.below, self.patchy] {
            range.write(writer);
        }
        self.painted
            .as_ref()
            .map(|painted| painted.id)
            .write(writer);
        self.grass.write(writer);
    }

    /// The map it is painted by, and the map's name.
    pub(super) fn map(&self) -> Option<&Arc<Map>> {
        self.painted.as_ref()?.map.as_ref().ok()
    }

    /// A soil from what [`Self::write`] wrote and the map it named.
    pub(super) fn from_parts(
        made_of: SoilAsset,
        covers: Num,
        [steep, above, below, patchy]: [Option<[Num; 2]>; 4],
        painted: Option<(u128, Map)>,
        grass: Option<Grass>,
    ) -> Self {
        let painted = painted.map(|(id, map)| Painted {
            id,
            map: Ok(Arc::new(map)),
        });
        Self {
            made_of,
            covers,
            steep,
            above,
            below,
            patchy,
            painted,
            grass,
        }
    }
}

/// Metres risen over a metre on a slope of some degrees. A cliff is as steep as one of 89.
fn rise(degrees: Num) -> Num {
    let slope = Angle::degrees(degrees.max(Num::ZERO).min(Num::from(89)));
    slope.sin() / slope.cos()
}

/// Round hills and sharp ridges from a seed, for the height of a [`Terrain`](crate::Terrain). The
/// same seed gives the same land on every machine.
///
/// ```
/// use thrum::prelude::*;
/// const LAND: Noise = Noise::new(44);
/// fn height(x: Num, z: Num) -> Num {
///     LAND.hills(x, z, 900) * 120 + LAND.ridges(x, z, 3_000) * 300
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noise(thrum_land::Noise);

impl Noise {
    /// The noise of a seed.
    ///
    /// ```
    /// const LAND: thrum::Noise = thrum::Noise::new(44);
    /// ```
    pub const fn new(seed: u32) -> Self {
        Self(thrum_land::Noise::new(seed))
    }

    /// Round hills about `wide` metres apart, from -1 in the deepest hollow to 1 on the highest top,
    /// with smaller ones upon them.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const LAND: Noise = Noise::new(7);
    /// fn height(x: Num, z: Num) -> Num { LAND.hills(x, z, 300) * 25 }
    /// ```
    pub fn hills(self, x: impl Into<Num>, z: impl Into<Num>, wide: impl Into<Num>) -> Num {
        let [x, z, wide] = apart(x, z, wide);
        Num(self.0.hills(x, z, wide))
    }

    /// Ridges with crests about `wide` metres apart, from -1 in the valleys to 1 on the crests.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const LAND: Noise = Noise::new(7);
    /// fn height(x: Num, z: Num) -> Num { LAND.ridges(x, z, 1_500) * 200 }
    /// ```
    pub fn ridges(self, x: impl Into<Num>, z: impl Into<Num>, wide: impl Into<Num>) -> Num {
        let [x, z, wide] = apart(x, z, wide);
        Num(self.0.ridges(x, z, wide))
    }
}

/// A point, and a width of a centimetre at least.
fn apart(x: impl Into<Num>, z: impl Into<Num>, wide: impl Into<Num>) -> [Number; 3] {
    let wide = wide.into().max(num(0.01));
    [x.into().0, z.into().0, wide.0]
}

/// The name of a set of soils.
pub(super) fn name(soils: &[Soil]) -> u64 {
    let mut digest = thrum_core::profile::Digest::default();
    let mut writer = DataWriter::new(&mut digest);
    for soil in soils {
        soil.write(&mut writer);
    }
    digest.finish()
}

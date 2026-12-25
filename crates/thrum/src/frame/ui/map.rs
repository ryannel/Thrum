//! A map in the corner: a piece of the world from above, with what is in it.

use crate::{Color, SpriteAsset, Vec2, Vec3};

use super::{
    BoxView, Element, Ui,
    nest::{At, Kind, length, sound},
    words::words_of,
};

/// Which piece of the world a map shows, and in what frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Chart {
    /// The place in its middle, to the right and up.
    pub(crate) middle: [f32; 2],
    /// How much of the world is between its left and its right.
    pub(crate) across: f32,
    /// How far what it shows is turned anticlockwise, in radians.
    pub(crate) turned: f32,
    pub(crate) round: bool,
    pub(crate) side: f32,
}

/// One thing on a map.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    pub(crate) shows: Shows,
    /// Where its middle is, to the right and up in the world.
    pub(crate) at: [f32; 2],
    pub(crate) color: Color,
    /// In points, for what keeps its size. A share of the world has its own.
    pub(crate) size: f32,
    pub(crate) turned: f32,
    /// Whether it waits at the edge when it is off the map.
    pub(crate) kept: bool,
    pub(crate) words: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shows {
    Dot,
    Picture(SpriteAsset),
    /// So much of the world, plain or with a picture of it.
    Area([f32; 2], Option<SpriteAsset>),
}

/// A place on a map: a [`Vec2`] or `[f32; 2]` of a 2D scene, or a [`Vec3`] or `[f32; 3]` of a 3D one
/// from above, where north, `-z`, is up.
///
/// ```
/// let [flat, deep] = [thrum::MapPlace::from([3.0, 4.0]), thrum::MapPlace::from([3.0, 9.0, -4.0])];
/// assert_eq!(flat, deep);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapPlace([f32; 2]);

impl From<[f32; 2]> for MapPlace {
    fn from(place: [f32; 2]) -> Self {
        Self(place.map(|side| sound(side, 0.0)))
    }
}

impl From<Vec2> for MapPlace {
    fn from(place: Vec2) -> Self {
        [place.x.float(), place.y.float()].into()
    }
}

impl From<[f32; 3]> for MapPlace {
    fn from([x, _, z]: [f32; 3]) -> Self {
        [x, -z].into()
    }
}

impl From<Vec3> for MapPlace {
    fn from(place: Vec3) -> Self {
        place.f32().into()
    }
}

/// How far anticlockwise a way in the world is from north, in radians.
fn turn(MapPlace([right, up]): MapPlace) -> f32 {
    if right == 0.0 && up == 0.0 {
        0.0
    } else {
        (-right).atan2(up)
    }
}

/// What a map shows, given to the function that describes it.
///
/// ```
/// use thrum::prelude::*;
/// fn walls(map: &mut Map<'_, '_>) { map.area([0.0, 0.0], [8.0, 1.0], Color::WHITE); }
/// ```
pub struct Map<'u, 'a> {
    ui: &'u mut Ui<'a>,
}

impl<'a> Map<'_, 'a> {
    #[cfg_attr(feature = "dev", track_caller)]
    fn mark_of(&mut self, shows: Shows, at: MapPlace, words: String) -> MarkView<'a> {
        let group = self.ui.index();
        let mut state = self.ui.state.borrow_mut();
        let element = state.draft[group].add(Element::Mark(Mark {
            shows,
            at: at.0,
            color: Color::WHITE,
            size: if matches!(shows, Shows::Dot) {
                8.0
            } else {
                18.0
            },
            turned: 0.0,
            kept: false,
            words,
        }));
        MarkView {
            at: At {
                state: self.ui.state,
                group,
                element,
            },
        }
    }

    fn area_of(&mut self, corners: [MapPlace; 2], picture: Option<SpriteAsset>) -> MarkView<'a> {
        let [from, to] = corners.map(|corner| corner.0);
        let middle = std::array::from_fn(|axis| f32::midpoint(from[axis], to[axis]));
        let size = std::array::from_fn(|axis| (to[axis] - from[axis]).abs());
        self.mark_of(Shows::Area(size, picture), MapPlace(middle), String::new())
    }

    /// Show a dot of this colour at a place in the world.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn coin(map: &mut Map<'_, '_>, at: Vec2) { map.dot(at, Color::GOLD); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn dot(&mut self, place: impl Into<MapPlace>, color: Color) -> MarkView<'a> {
        self.mark_of(Shows::Dot, place.into(), String::new())
            .tint(color)
    }

    /// Show a picture of the game's art with its middle at a place in the world. It is known by its
    /// name, as other pictures are.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn home(map: &mut Map<'_, '_>) { map.mark(SpriteAsset::new("map/house"), [0.0, 0.0]); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn mark(&mut self, picture: SpriteAsset, place: impl Into<MapPlace>) -> MarkView<'a> {
        self.mark_of(Shows::Picture(picture), place.into(), words_of(picture))
    }

    /// Fill the world between two corners with a colour: a wall, a lake, a room.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn lake(map: &mut Map<'_, '_>) { map.area([4.0, 4.0], [9.0, 7.0], Color::BLUE); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn area(
        &mut self,
        from: impl Into<MapPlace>,
        to: impl Into<MapPlace>,
        color: Color,
    ) -> MarkView<'a> {
        self.area_of([from.into(), to.into()], None).tint(color)
    }

    /// Show a picture of the world between two corners, drawn from above with its top to the north.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ground(map: &mut Map<'_, '_>) { map.picture(SpriteAsset::new("map/valley"), [-64.0, -64.0], [64.0, 64.0]); }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn picture(
        &mut self,
        picture: SpriteAsset,
        from: impl Into<MapPlace>,
        to: impl Into<MapPlace>,
    ) -> MarkView<'a> {
        self.area_of([from.into(), to.into()], Some(picture))
    }
}

/// Something on a map just described, which may say more about itself.
///
/// ```
/// use thrum::prelude::*;
/// fn me(map: &mut Map<'_, '_>) {
///     let view: thrum::MarkView<'_> = map.mark(SpriteAsset::new("map/arrow"), [0.0, 0.0]);
///     view.called("You");
/// }
/// ```
pub struct MarkView<'a> {
    at: At<'a>,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "a mark is already described, and each word says more about it"
)]
impl MarkView<'_> {
    fn change(self, change: impl FnOnce(&mut Mark)) -> Self {
        self.at.change(|element| {
            if let Element::Mark(mark) = element {
                change(mark);
            }
        });
        self
    }

    /// How large it is, in points, however much of the world the map shows. A dot is 8 and a picture
    /// 18 unless they say so.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn town(map: &mut Map<'_, '_>) { map.dot([0.0, 0.0], Color::WHITE).size(12.0); }
    /// ```
    pub fn size(self, points: f32) -> Self {
        self.change(|mark| mark.size = length(points))
    }

    /// Multiply its colours by this one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn foe(map: &mut Map<'_, '_>) { map.mark(SpriteAsset::new("map/arrow"), [2.0, 2.0]).tint(Color::RED); }
    /// ```
    pub fn tint(self, tint: Color) -> Self {
        self.change(|mark| mark.color = tint)
    }

    /// Turn it so that what is drawn pointing up points this way in the world, as an arrow for the
    /// way a player looks.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn me(map: &mut Map<'_, '_>, at: &Pose3d) {
    ///     map.mark(SpriteAsset::new("map/arrow"), at.position).facing(at.rotation.forward());
    /// }
    /// ```
    pub fn facing(self, way: impl Into<MapPlace>) -> Self {
        self.change(|mark| mark.turned = turn(way.into()))
    }

    /// Have it wait at the edge of the map, in its direction, while it is off the map.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn goal(map: &mut Map<'_, '_>) { map.mark(SpriteAsset::new("map/flag"), [90.0, 0.0]).kept_on_map(); }
    /// ```
    pub fn kept_on_map(self) -> Self {
        self.change(|mark| mark.kept = true)
    }

    /// Say what it is, for a player who cannot see it and for the tools.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn camp(map: &mut Map<'_, '_>) { map.dot([3.0, 1.0], Color::RED).called("Camp"); }
    /// ```
    pub fn called(self, words: impl Into<String>) -> Self {
        self.change(|mark| mark.words = words.into())
    }
}

/// A map just described, which may say more about itself.
///
/// ```
/// use thrum::prelude::*;
/// fn corner(mut ui: Ui) {
///     ui.top_right(|ui| {
///         let map: thrum::MapView<'_> = ui.map([0.0, 0.0], 40.0, |map| { map.dot([0.0, 0.0], Color::WHITE); });
///         map.round();
///     });
/// }
/// ```
pub struct MapView<'a>(BoxView<'a>);

#[expect(
    clippy::return_self_not_must_use,
    reason = "a map is already described, and each word says more about it"
)]
impl MapView<'_> {
    fn chart(self, change: impl FnOnce(&mut Chart)) -> Self {
        self.0.at.nest(|nest| {
            if let Kind::Map(chart) = &mut nest.kind {
                change(chart);
            }
        });
        self
    }

    /// Show it in a disc instead of a square.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn corner(mut ui: Ui) { ui.top_right(|ui| ui.map([0.0, 0.0], 40.0, |_| {}).round()); }
    /// ```
    pub fn round(self) -> Self {
        self.chart(|chart| chart.round = true)
    }

    /// How long its sides are, in points. They are 148 unless it says so.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn large(mut ui: Ui) { ui.modal("Map", |ui| ui.map([0.0, 0.0], 200.0, |_| {}).size(420.0)); }
    /// ```
    pub fn size(self, points: f32) -> Self {
        self.chart(|chart| chart.side = length(points).max(8.0))
    }

    /// Turn the world on it so that this way is up, as the way a player looks. North is up unless it
    /// says so.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ahead_is_up(mut ui: Ui, me: Query<&Pose3d, With<Player>>) {
    ///     for at in &me {
    ///         ui.top_right(|ui| ui.map(at.position, 40.0, |_| {}).facing(at.rotation.forward()));
    ///     }
    /// }
    /// ```
    pub fn facing(self, way: impl Into<MapPlace>) -> Self {
        self.chart(|chart| chart.turned = -turn(way.into()))
    }

    /// Draw it and all that is on it at this opacity, from 0 to 1.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn faint(mut ui: Ui) { ui.top_right(|ui| ui.map([0.0, 0.0], 40.0, |_| {}).alpha(0.7)); }
    /// ```
    pub fn alpha(self, alpha: f32) -> Self {
        Self(self.0.alpha(alpha))
    }
}

impl<'a> Ui<'a> {
    /// Show a map: the piece of the world round `middle`, so many of its units across, from above.
    /// `content` says what is on it, the lowest first. What is past its edge is not drawn.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn corner(mut ui: Ui, me: Screen<[f32; 2]>) {
    ///     ui.top_right(|ui| ui.map(*me, 40.0, |map| {
    ///         map.area([-20.0, -20.0], [20.0, -18.0], Color::rgb(0.4, 0.4, 0.4));
    ///         map.mark(SpriteAsset::new("map/arrow"), *me).called("You");
    ///     }).round());
    /// }
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn map<R>(
        &mut self,
        middle: impl Into<MapPlace>,
        across: f32,
        content: impl FnOnce(&mut Map<'_, 'a>) -> R,
    ) -> MapView<'a> {
        let chart = Chart {
            middle: middle.into().0,
            across: sound(across, 1.0).max(1e-3),
            turned: 0.0,
            round: false,
            side: 148.0,
        };
        MapView(self.nest(Kind::Map(chart), |ui| {
            content(&mut Map { ui });
        }))
    }
}

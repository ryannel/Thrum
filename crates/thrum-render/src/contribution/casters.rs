//! What a contribution tells the Sun's maps about its casters, and what it draws them with.

use super::{SceneShadowSurface, SceneSurface, SecondaryShadowCascade, ShadowBounds, SunLayerKey};

/// How far what casts inside a box went.
#[derive(Clone, Copy)]
pub(crate) struct CastersMoved {
    pub(crate) bounds: ShadowBounds,
    pub(crate) metres: f32,
    /// It will be somewhere else again in the next picture.
    pub(crate) sways: bool,
}

/// Which casters a contribution drew somewhere else in the last submitted picture.
///
/// The Sun's maps are kept between pictures. A map is drawn again only where a caster moved by
/// enough of its texels to see, so say where that is and how far it was. A caster you leave out
/// keeps its old shadow.
#[derive(Clone, Default)]
pub struct CasterChanges {
    moved: Vec<CastersMoved>,
    detail: Vec<ShadowBounds>,
    unknown: bool,
}

impl CasterChanges {
    /// What casts inside `bounds` moved by at most `metres`. The box holds it both where it was
    /// and where it is.
    pub fn moved(&mut self, bounds: ShadowBounds, metres: f32) {
        self.went(bounds, metres, false);
    }

    /// The same for casters that go on moving, as leaves do in wind.
    ///
    /// Keeping a map gains nothing where they alone have it drawn again at once. Such a map is
    /// drawn for this picture only, and then [`SecondaryShadowCascade::overlaps`] also leaves out
    /// the casters whose shadow falls where the camera does not look.
    pub fn swayed(&mut self, bounds: ShadowBounds, metres: f32) {
        self.went(bounds, metres, true);
    }

    fn went(&mut self, bounds: ShadowBounds, metres: f32, sways: bool) {
        if metres > 0.0 {
            self.moved.push(CastersMoved {
                bounds,
                metres,
                sways,
            });
        }
    }

    /// Something inside `bounds` came, went or took another shape.
    pub fn replaced(&mut self, bounds: ShadowBounds) {
        self.moved(bounds, f32::INFINITY);
    }

    /// What casts inside `bounds` now does so at another level of detail. Its shadow is much the
    /// same, so the maps take it up within half a second rather than at once.
    pub fn other_detail(&mut self, bounds: ShadowBounds) {
        self.detail.push(bounds);
    }

    /// Anything may have changed anywhere. Every map is drawn whole, in this picture and the next.
    pub fn everything(&mut self) {
        self.unknown = true;
    }

    pub(crate) fn boxes(&self) -> &[CastersMoved] {
        &self.moved
    }

    pub(crate) fn details(&self) -> &[ShadowBounds] {
        &self.detail
    }

    pub(crate) fn unknown(&self) -> bool {
        self.unknown
    }
}

/// One `T` for each way a scene asks for its casters' depth, such as the pipeline that draws them.
/// They differ in depth format and in what becomes of a caster outside the range of the map.
pub struct CasterTargets<T> {
    sun: Option<T>,
    /// Only where the near view under water needs another than the Sun's other maps.
    submerged: Option<T>,
    lamp: Option<T>,
}

impl<T> Default for CasterTargets<T> {
    /// None, for a contribution that casts nothing.
    fn default() -> Self {
        Self {
            sun: None,
            submerged: None,
            lamp: None,
        }
    }
}

impl<T> CasterTargets<T> {
    /// Make what draws casters into every map the scene has, the faces round its lamps included.
    pub fn new(
        surface: &SceneSurface<'_>,
        mut make: impl FnMut(&SceneShadowSurface<'_>) -> T,
    ) -> Self {
        Self {
            lamp: surface.lamp_shadow.as_ref().map(&mut make),
            ..Self::without_lamps(surface, make)
        }
    }

    /// The same for casters that let the light of lamps through.
    pub fn without_lamps(
        surface: &SceneSurface<'_>,
        mut make: impl FnMut(&SceneShadowSurface<'_>) -> T,
    ) -> Self {
        Self {
            sun: surface.shadow.as_ref().map(&mut make),
            submerged: surface.submerged_shadow.as_ref().map(&mut make),
            lamp: None,
        }
    }

    /// The one for a pass, or the Sun's where a contribution is asked for all of its casters at
    /// once.
    #[must_use]
    pub fn get(&self, pass: Option<&SecondaryShadowCascade>) -> Option<&T> {
        match pass {
            Some(pass) if pass.lamp.is_some() => self.lamp.as_ref(),
            Some(pass) if pass.key == SunLayerKey::Refracted => {
                self.submerged.as_ref().or(self.sun.as_ref())
            }
            _ => self.sun.as_ref(),
        }
    }

    /// Whether the scene draws any casters.
    #[must_use]
    pub fn any(&self) -> bool {
        self.iter().next().is_some()
    }

    /// Every one the scene has.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.sun.iter().chain(&self.submerged).chain(&self.lamp)
    }
}

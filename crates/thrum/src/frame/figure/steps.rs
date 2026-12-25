//! The feet of figures as they come down, for a frame function to sound and to mark.
use std::sync::Arc;

use crate::{
    Entity, Layer, Num, SoilAsset, Vec3,
    frame::{EventCursor, FrameArgument, FrameContext, Need, NeedKind},
};

/// One foot of a [`Figure`](crate::Figure) that came down.
///
/// ```
/// use thrum::prelude::*;
/// const STONE: Layer = Layer::new("stone");
/// const CLICKS: [SoundAsset; 2] = [SoundAsset::new("stone_1"), SoundAsset::new("stone_2")];
/// const SOFT: [SoundAsset; 2] = [SoundAsset::new("grass_1"), SoundAsset::new("grass_2")];
/// const PRINT: SpriteAsset = SpriteAsset::new("marks/shoe");
/// fn steps(steps: Footsteps, mut audio: Audio, mut draw: Draw3d) {
///     for step in steps.read() {
///         let sounds = if step.under.layer == Some(STONE) { &CLICKS } else { &SOFT };
///         let loud = 0.2 + 0.1 * step.speed.f32() + 0.2 * step.fell.f32();
///         audio.play_any(sounds).at(step.place).volume(loud.min(1.0));
///         if step.under.soil == Some(SoilAsset::MUD) {
///             draw.decal(PRINT, step.place, step.normal).size(0.12).towards(step.facing);
///         }
///     }
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footstep {
    /// The figure whose foot it is.
    ///
    /// ```
    /// fn whose(step: &thrum::Footstep) -> thrum::Entity { step.who }
    /// ```
    pub who: Entity,
    /// Which of its legs, in the order in which a [`FigureLook`](crate::FigureLook) has its feet.
    ///
    /// ```
    /// fn first(step: &thrum::Footstep) -> bool { step.foot == 0 }
    /// ```
    pub foot: usize,
    /// Where the sole came down.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const DUST: EffectAsset = EffectAsset::new("dust");
    /// fn dust(steps: Footsteps, mut draw: Draw3d) {
    ///     for step in steps.read() { draw.burst(DUST, step.place); }
    /// }
    /// ```
    pub place: Vec3,
    /// The way out of the ground there.
    ///
    /// ```
    /// fn level(step: &thrum::Footstep) -> bool { step.normal.y > 0.99 }
    /// ```
    pub normal: Vec3,
    /// The way that the figure faces. A mark's [`towards`](crate::DecalDraw::towards) takes it.
    ///
    /// ```
    /// fn heads_north(step: &thrum::Footstep) -> bool { step.facing.z < -0.7 }
    /// ```
    pub facing: Vec3,
    /// How fast the figure went over the ground, in metres a second.
    ///
    /// ```
    /// fn runs(step: &thrum::Footstep) -> bool { step.speed > 3 }
    /// ```
    pub speed: Num,
    /// How fast it came down out of a jump or a fall, in metres a second, and zero for a step.
    ///
    /// ```
    /// fn lands_hard(step: &thrum::Footstep) -> bool { step.fell > 6 }
    /// ```
    pub fell: Num,
    /// What it came down on.
    ///
    /// ```
    /// fn on_a_lift(step: &thrum::Footstep) -> bool { step.under.entity.is_some() }
    /// ```
    pub under: Underfoot,
}

/// What a foot came down on.
///
/// ```
/// use thrum::prelude::*;
/// const WOOD: Layer = Layer::new("wood");
/// fn creaks(under: &thrum::Underfoot) -> bool { under.layer == Some(WOOD) }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Underfoot {
    /// The layer of what is there, whether the level's or an entity's.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const METAL: Layer = Layer::new("metal");
    /// fn rings(step: &thrum::Footstep) -> bool { step.under.layer == Some(METAL) }
    /// ```
    pub layer: Option<Layer>,
    /// The entity that it is, and nothing where it is the level.
    ///
    /// ```
    /// fn under(step: &thrum::Footstep) -> Option<thrum::Entity> { step.under.entity }
    /// ```
    pub entity: Option<Entity>,
    /// What the ground is made of there, on a [`Terrain`](crate::Terrain) with soils.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn crunches(step: &thrum::Footstep) -> bool { step.under.soil == Some(SoilAsset::GRAVEL) }
    /// ```
    pub soil: Option<SoilAsset>,
}

/// The feet that came down since the last picture: a frame argument. Every foot is in it once,
/// however many pictures a second there are. A figure far from the camera has its steps too.
///
/// ```
/// use thrum::prelude::*;
/// const STEP: SoundAsset = SoundAsset::new("step");
/// fn heard(steps: Footsteps, mut audio: Audio) {
///     for step in steps.read() { audio.play(STEP).at(step.place).volume(0.4); }
/// }
/// ```
pub struct Footsteps(Arc<[Footstep]>);

impl Footsteps {
    /// Go through them, those of one figure in the order in which they came down.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn count(steps: Footsteps) -> usize { steps.read().count() }
    /// ```
    pub fn read(&self) -> impl Iterator<Item = &Footstep> {
        self.0.iter()
    }
}

impl FrameArgument for Footsteps {
    type Scratch = ();
    type Item<'a> = Self;

    fn needs(needs: &mut Vec<Need>) {
        needs.push(Need::of::<Self>(NeedKind::Deep));
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        Ok(Self(Arc::clone(&context.looks.borrow().steps)))
    }
}

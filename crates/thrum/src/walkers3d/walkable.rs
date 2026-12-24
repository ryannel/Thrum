//! What a rule may ask of the ground walkers walk on, and the workers that make it.

use std::sync::Mutex;

use thrum_core::sim::Executor;
use thrum_nav::Spot;

use crate::{
    __derive::{Context, Param, ParameterList, ReadContext, ReadOnly},
    Layers, Level3d, Num, Random, Result, Vec3,
    space3d::{from_point, point},
};

use super::{WalkersGround3d, ground::On};

/// The workers that make ground, as a step takes them.
#[doc(hidden)]
///
/// ```
/// let _loan = <thrum::walkers3d::Workers as thrum::__derive::Param>::State::default();
/// ```
#[derive(Clone, Copy)]
pub struct Workers(pub(super) Executor);

// SAFETY: This parameter lends no references to a component column.
#[expect(unsafe_code, reason = "trusted SDK value adapter")]
unsafe impl Param for Workers {
    type State = ();
    type Item<'t> = Self;
    fn describe(_: &str, _: &mut ParameterList) {}
    fn read((): &mut (), _: &ReadContext<'_>) -> Result {
        Ok(())
    }
    fn item((): &mut (), context: &ReadContext<'_>) -> Self {
        Self(context.executor)
    }
}

impl ReadOnly for Workers {}

/// The ground walkers can walk on, for a rule that chooses places. In an `on_enter` rule after the
/// one that builds the level, it makes the ground it is asked about. In play it knows what is made
/// so far, nearest the walkers first.
///
/// It answers for the scene's first sort of walker, or for one of 0.35 by 1.8 m on every layer. Say
/// another size with [`sized`](Self::sized) and other layers with [`on`](Self::on).
/// ```
/// use thrum::prelude::*;
/// const GROUND: Layer = Layer::new("ground");
/// fn fill(walkable: Walkable3d, mut entities: Entities, mut random: Random) {
///     for _ in 0..20 {
///         let place = walkable.somewhere(Vec3::ZERO, 12, &mut random);
///         entities.spawn((
///             Transform3d::from(place),
///             Collider3d::capsule(0.35, 1.8).standing(),
///             Walker3d::new(),
///         ));
///     }
/// }
/// fn square(scene: &mut Scene) {
///     scene.ground(Ground::flat().on(GROUND));
///     scene.on_enter(fill);
///     scene.rules(walkers3d::step);
/// }
/// Game::new("Square").scene(square).test().unwrap().step().unwrap();
/// ```
pub struct Walkable3d<'t> {
    ground: &'t Mutex<WalkersGround3d>,
    level: Level3d<'t>,
    workers: Workers,
    size: Option<(Num, Num)>,
    on: Option<On>,
}

/// How far across the ground a place may be from it, to be on it still, and how far above or below.
const NEAR: [Num; 2] = [crate::num(2.0), crate::num(2.0)];

impl Walkable3d<'_> {
    /// Ask for a body of this radius and height, as its collider has them.
    /// ```
    /// use thrum::prelude::*;
    /// fn den(walkable: Walkable3d) -> Option<Vec3> { walkable.sized(0.6, 1.1).nearest(vec3(8, 0, 2)) }
    /// ```
    #[must_use]
    pub fn sized(mut self, radius: impl Into<Num>, height: impl Into<Num>) -> Self {
        self.size = Some((radius.into(), height.into()));
        self
    }

    /// Ask for one who walks on these layers.
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// fn post(walkable: Walkable3d) -> Option<Vec3> { walkable.on(GROUND).nearest(Vec3::ZERO) }
    /// ```
    #[must_use]
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        let walker = super::Walker3d::new().on(layers);
        self.on = Some(walker.on);
        self
    }

    /// The sort asked about, with the ground round some places made if the scene is being entered.
    fn with<R>(
        &self,
        places: &[(Vec3, Num)],
        ask: impl FnOnce(&mut WalkersGround3d, usize) -> Option<R>,
    ) -> Option<R> {
        let mut ground = self
            .ground
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let first = (ground.sorts() > 0).then(|| ground.sort(0));
        let (radius, height) = self
            .size
            .or(first.map(|sort| (sort.radius, sort.height)))
            .unwrap_or((crate::num(0.35), crate::num(1.8)));
        let on = self.on.or(first.map(|sort| sort.on)).unwrap_or_default();
        super::ground::agent(radius, height)?;
        let sort = ground.sort_of(radius, height, &on)?;
        ground.ready(&self.level, Some(self.workers.0));
        for &(at, within) in places {
            ground.ask(&self.level, self.workers.0, sort, at, within);
        }
        ask(&mut ground, sort)
    }

    /// The nearest place a walker can stand, if there is one within two metres.
    /// ```
    /// use thrum::prelude::*;
    /// fn drop_off(walkable: Walkable3d, cart: &Transform3d) -> Vec3 {
    ///     walkable.nearest(cart.position).unwrap_or(cart.position)
    /// }
    /// ```
    pub fn nearest(&self, place: Vec3) -> Option<Vec3> {
        self.with(&[(place, NEAR[0])], |ground, sort| {
            spot(ground, sort, place).map(|spot| from_point(spot.at))
        })
    }

    /// A place to walk to within a distance of another, any as likely as the next. It can be reached
    /// from there without leaving the circle, and is the place itself when there is no ground.
    /// ```
    /// use thrum::prelude::*;
    /// fn stroll(walkable: Walkable3d, mut random: Random) -> Vec3 {
    ///     walkable.somewhere(vec3(4, 0, 0), 8, &mut random)
    /// }
    /// ```
    pub fn somewhere(&self, near: Vec3, within: impl Into<Num>, random: &mut Random) -> Vec3 {
        let within = within.into().max(0);
        let found = self.with(&[(near, within)], |ground, sort| {
            let spot = spot(ground, sort, near)?;
            let draw = || random.between(Num::ZERO, Num::ONE).0;
            Some(from_point(
                ground.ground(sort).somewhere(spot, within.0, draw),
            ))
        });
        found.unwrap_or(near)
    }

    /// How many metres it is to walk from one place to another, or nothing when no way leads there.
    /// This looks for the way each time, so ask it seldom.
    /// ```
    /// use thrum::prelude::*;
    /// fn near(walkable: Walkable3d, from: Vec3, to: Vec3) -> bool {
    ///     walkable.way(from, to).is_some_and(|metres| metres < 30)
    /// }
    /// ```
    pub fn way(&self, from: Vec3, to: Vec3) -> Option<Num> {
        let apart = from.distance(to);
        self.with(&[(from.lerp(to, 0.5), apart)], |ground, sort| {
            let [from, to] = [from, to].map(|place| spot(ground, sort, place));
            let (from, to) = (from?, to?);
            let ground = ground.ground(sort);
            if ground.island(from.poly) != ground.island(to.poly) {
                return None;
            }
            let mut tree = thrum_nav::Tree::new(ground, to.poly);
            tree.grow_to(ground, from.poly, &mut u32::MAX.clone());
            tree.walk(ground, from, to.at).map(Num)
        })
    }
}

fn spot(ground: &WalkersGround3d, sort: usize, place: Vec3) -> Option<Spot> {
    let near = NEAR.map(|reach| reach.0);
    ground.ground(sort).nearest(point(place), near, |_| true)
}

#[doc(hidden)]
///
/// ```
/// use thrum::prelude::*;
/// let _scratch = <Walkable3d as thrum::__derive::Param>::State::default();
/// ```
#[derive(Default)]
pub struct WalkableLoan {
    ground: Mutex<WalkersGround3d>,
    level: <Level3d<'static> as Param>::State,
    workers: Option<Workers>,
}

// SAFETY: Each invocation lends only its own scratch.
#[expect(unsafe_code, reason = "trusted SDK resource adapter")]
unsafe impl Param for Walkable3d<'_> {
    type State = WalkableLoan;
    type Item<'t> = Walkable3d<'t>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.resource::<WalkersGround3d>(name, true);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        let ground = context.candidate.state.resource::<WalkersGround3d>();
        let ground = ground.ok_or_else(|| super::unstepped(context.name))?;
        *state.ground.get_mut().expect("the ground is not lent") = ground.clone();
        Level3d::read(&mut state.level, context)?;
        state.workers = Some(Workers(context.executor));
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, context: &ReadContext<'_>) -> Self::Item<'t> {
        Walkable3d {
            ground: &state.ground,
            level: Level3d::item(&mut state.level, context),
            workers: state.workers.expect("the workers were prepared"),
            size: None,
            on: None,
        }
    }
    fn journal(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        Level3d::journal(&mut state.level, context)
    }
    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        let ground = std::mem::take(state.ground.get_mut().expect("the ground is not lent"));
        context.candidate.state.resources.replace(ground);
        Ok(())
    }
}

use std::{
    any::Any,
    cell::RefCell,
    collections::BTreeMap,
    fmt::Debug,
    ops::{Add, Sub},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

use smallvec::SmallVec;

use crate::{Entity, Num, Transform2d, Transform3d, Vec2, Vec3, runtime::Candidate};

/// A position a path runs through, in the plane or in space, with the transform that holds it.
pub(crate) trait Point:
    Copy + Debug + PartialEq + Add<Output = Self> + Sub<Output = Self> + 'static
{
    type Transform: Any;
    type Rows: Tracked<Self>;

    fn of(at: &Self::Transform) -> Self;
    fn set(self, at: &mut Self::Transform);
    fn toward(self, to: Self, fraction: Num) -> Self;
    fn pending(writes: &Writes) -> &Pending<Self>;
    fn prior(scope: &Scope) -> Option<&Paths<Self>>;
    fn rows(candidate: &Candidate) -> MutexGuard<'_, Self::Rows>;
}

/// The store that keeps the paths of one space for the current tick.
pub(crate) trait Tracked<P> {
    fn start_position(&self, entity: Entity) -> Option<P>;
    fn paths(&mut self) -> &mut Arc<Paths<P>>;
}

impl Point for Vec2 {
    type Transform = Transform2d;
    type Rows = super::SpaceRows;

    fn of(at: &Transform2d) -> Self {
        at.position
    }
    fn set(self, at: &mut Transform2d) {
        at.position = self;
    }
    fn toward(self, to: Self, fraction: Num) -> Self {
        self.lerp(to, fraction)
    }
    fn pending(writes: &Writes) -> &Pending<Self> {
        &writes.two
    }
    fn prior(scope: &Scope) -> Option<&Paths<Self>> {
        scope.two.as_deref()
    }
    fn rows(candidate: &Candidate) -> MutexGuard<'_, Self::Rows> {
        candidate.space.lock().expect("transform paths")
    }
}

impl Point for Vec3 {
    type Transform = Transform3d;
    type Rows = crate::space3d::SpaceRows;

    fn of(at: &Transform3d) -> Self {
        at.position
    }
    fn set(self, at: &mut Transform3d) {
        at.position = self;
    }
    fn toward(self, to: Self, fraction: Num) -> Self {
        self.lerp(to, fraction)
    }
    fn pending(writes: &Writes) -> &Pending<Self> {
        &writes.three
    }
    fn prior(scope: &Scope) -> Option<&Paths<Self>> {
        scope.three.as_deref()
    }
    fn rows(candidate: &Candidate) -> MutexGuard<'_, Self::Rows> {
        candidate.space3d.lock().expect("transform paths")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Waypoint<P = Vec2> {
    pub(crate) time: Num,
    pub(crate) position: P,
}

pub(crate) type Legs<P = Vec2> = SmallVec<[Waypoint<P>; 8]>;

#[derive(Clone, Debug)]
pub(crate) struct Path<P = Vec2> {
    pub(crate) start: P,
    pub(crate) end: P,
    // An empty list represents one leg for the whole tick. A nonempty
    // list contains the interior waypoints, including the start of a rest.
    pub(crate) bends: Legs<P>,
}

impl<P: Point> Path<P> {
    pub(crate) fn straight(start: P, end: P) -> Self {
        Self {
            start,
            end,
            bends: Legs::new(),
        }
    }

    pub(crate) fn at(&self, time: Num) -> P {
        self.waypoints()
            .zip(self.waypoints().skip(1))
            .find(|(_, next)| time <= next.time)
            .map_or(self.end, |(previous, next)| {
                if time == previous.time {
                    previous.position
                } else if time == next.time {
                    next.position
                } else {
                    previous.position.toward(
                        next.position,
                        (time - previous.time) / (next.time - previous.time),
                    )
                }
            })
    }

    pub(crate) fn waypoints(&self) -> impl Iterator<Item = Waypoint<P>> + '_ {
        std::iter::once(Waypoint {
            time: Num::ZERO,
            position: self.start,
        })
        .chain(self.bends.iter().copied())
        .chain(std::iter::once(Waypoint {
            time: Num::ONE,
            position: self.end,
        }))
    }

    pub(crate) fn add(self, next: Self) -> Self {
        if self.start == self.end && self.bends.is_empty() {
            return next;
        }
        if next.start == next.end && next.bends.is_empty() {
            return self;
        }
        let mut result = Self::straight(self.start, next.end);
        for time in times(&self, &next) {
            result.bends.push(Waypoint {
                time,
                position: self.at(time) + (next.at(time) - next.start),
            });
        }
        result
    }

    pub(crate) fn compact(&mut self) {
        if self
            .bends
            .iter()
            .all(|point| point.position == self.start.toward(self.end, point.time))
        {
            self.bends.clear();
        }
    }
}

pub(crate) fn times<'a, P>(
    first: &'a Path<P>,
    second: &'a Path<P>,
) -> impl Iterator<Item = Num> + 'a {
    let mut first = first.bends.iter().map(|point| point.time).peekable();
    let mut second = second.bends.iter().map(|point| point.time).peekable();
    std::iter::from_fn(move || match (first.peek(), second.peek()) {
        (Some(a), Some(b)) if a == b => {
            second.next();
            first.next()
        }
        (Some(a), Some(b)) if a < b => first.next(),
        (_, Some(_)) => second.next(),
        (Some(_), None) => first.next(),
        (None, None) => None,
    })
}

#[derive(Clone)]
pub(crate) struct Traced<P = Vec2> {
    pub(crate) path: Path<P>,
    pub(crate) pose: P,
    pub(crate) cut: bool,
}

pub(crate) struct Update<P> {
    prior: P,
    replace: bool,
    path: Path<P>,
}

pub(crate) type Paths<P = Vec2> = BTreeMap<Entity, Traced<P>>;

pub(crate) struct Pending<P> {
    updates: Mutex<BTreeMap<usize, SmallVec<[Update<P>; 1]>>>,
    active: AtomicBool,
}

impl<P> Default for Pending<P> {
    fn default() -> Self {
        Self {
            updates: Mutex::default(),
            active: AtomicBool::new(false),
        }
    }
}

impl<P> Pending<P> {
    fn clear(&self) {
        if self.active.swap(false, Ordering::Relaxed) {
            self.updates.lock().expect("transform path writes").clear();
        }
    }
}

#[derive(Default)]
pub(crate) struct Writes {
    two: Pending<Vec2>,
    three: Pending<Vec3>,
}

impl Writes {
    pub(crate) fn clear(&self) {
        self.two.clear();
        self.three.clear();
    }
}

#[derive(Clone)]
pub(crate) struct Scope {
    writes: Arc<Writes>,
    two: Option<Arc<Paths<Vec2>>>,
    three: Option<Arc<Paths<Vec3>>>,
}

impl Scope {
    pub(crate) fn new(candidate: &Candidate) -> Self {
        fn prior<P: Point>(candidate: &Candidate) -> Option<Arc<Paths<P>>> {
            let mut rows = P::rows(candidate);
            let paths = rows.paths();
            (!paths.is_empty()).then(|| Arc::clone(paths))
        }
        Self {
            writes: Arc::clone(&candidate.path_writes),
            two: prior(candidate),
            three: prior(candidate),
        }
    }
}

thread_local! {
    static WRITES: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

pub(crate) fn writes() -> Option<Scope> {
    WRITES.with(|writes| writes.borrow().clone())
}

pub(crate) fn scope<R>(scope: Scope, run: impl FnOnce() -> R) -> R {
    struct Restore(Option<Scope>);
    impl Drop for Restore {
        fn drop(&mut self) {
            WRITES.with(|slot| slot.replace(self.0.take()));
        }
    }
    if WRITES.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(&current.writes, &scope.writes))
    }) {
        return run();
    }
    let _restore = Restore(WRITES.with(|slot| slot.replace(Some(scope))));
    run()
}

fn address<T>(at: &T) -> usize {
    std::ptr::from_ref(at).addr()
}

/// Whether a component is a transform whose paths are kept.
pub(crate) fn tracks<T: Any>() -> bool {
    let id = std::any::TypeId::of::<T>();
    id == std::any::TypeId::of::<Transform2d>() || id == std::any::TypeId::of::<Transform3d>()
}

pub(crate) fn lend<T: Any>(value: &T, entity: Entity) {
    let value: &dyn Any = value;
    if let Some(at) = value.downcast_ref::<Transform2d>() {
        lend_transform::<Vec2>(at, entity);
    } else if let Some(at) = value.downcast_ref::<Transform3d>() {
        lend_transform::<Vec3>(at, entity);
    }
}

fn lend_transform<P: Point>(at: &P::Transform, entity: Entity) {
    WRITES.with(|slot| {
        if let Some(scope) = slot.borrow().as_ref()
            && P::prior(scope).is_some_and(|prior| prior.contains_key(&entity))
        {
            let pending = P::pending(&scope.writes);
            pending
                .updates
                .lock()
                .expect("transform path writes")
                .entry(address(at))
                .or_default();
            pending.active.store(true, Ordering::Relaxed);
        }
    });
}

fn record<P: Point>(at: &P::Transform, path: &Path<P>, replace: bool) {
    WRITES.with(|slot| {
        let slot = slot.borrow();
        let Some(scope) = slot.as_ref() else { return };
        let pending = P::pending(&scope.writes);
        let prior = P::of(at);
        let exceptional = replace || prior != path.start || !path.bends.is_empty();
        if !exceptional && !pending.active.load(Ordering::Relaxed) {
            return;
        }
        let mut updates = pending.updates.lock().expect("transform path writes");
        let entry = if exceptional {
            pending.active.store(true, Ordering::Relaxed);
            Some(updates.entry(address(at)).or_default())
        } else {
            updates.get_mut(&address(at))
        };
        if let Some(entry) = entry {
            entry.push(Update {
                prior,
                path: path.clone(),
                replace,
            });
        }
    });
}

pub(crate) fn follow<P: Point>(at: &mut P::Transform, path: &Path<P>, position: P) {
    record(at, path, false);
    position.set(at);
}

pub(crate) fn teleport<P: Point>(at: &mut P::Transform, point: P) {
    record(at, &Path::straight(point, point), true);
    point.set(at);
}

pub(crate) fn submit<T: Any>(value: &T, entity: Entity, candidate: &mut Candidate) {
    let value: &dyn Any = value;
    if let Some(at) = value.downcast_ref::<Transform2d>() {
        submit_transform::<Vec2>(at, entity, candidate);
    } else if let Some(at) = value.downcast_ref::<Transform3d>() {
        submit_transform::<Vec3>(at, entity, candidate);
    }
}

fn submit_transform<P: Point>(at: &P::Transform, entity: Entity, candidate: &Candidate) {
    let pending = P::pending(&candidate.path_writes);
    if !pending.active.load(Ordering::Relaxed) {
        return;
    }
    let mut rows = P::rows(candidate);
    let updates = pending
        .updates
        .lock()
        .expect("transform path writes")
        .remove(&address(at));
    if !rows.paths().contains_key(&entity) && updates.is_none() {
        return;
    }
    let baseline = rows.start_position(entity);
    let position = P::of(at);
    let paths = Arc::make_mut(rows.paths());
    let previous = paths.remove(&entity);
    let Some(updates) = updates.filter(|updates| !updates.is_empty()) else {
        if let Some(previous) = previous {
            keep_path(paths, entity, previous, baseline, position);
        }
        return;
    };
    let mut cut = previous.as_ref().is_some_and(|trace| trace.cut);
    let mut path = previous.map(|trace| trace.path);
    for Update {
        prior,
        path: next,
        replace,
    } in updates
    {
        path = Some(if !replace && prior == next.start {
            let earlier = match path {
                Some(earlier) if earlier.end == prior => earlier,
                Some(earlier) => Path::straight(earlier.start, prior),
                None => Path::straight(baseline.unwrap_or(prior), prior),
            };
            earlier.add(next)
        } else {
            cut = true;
            next
        });
    }
    let path = path.expect("a recorded transform update");
    let pose = path.end;
    keep_path(
        paths,
        entity,
        Traced { path, pose, cut },
        baseline,
        position,
    );
}

fn keep_path<P: Point>(
    paths: &mut BTreeMap<Entity, Traced<P>>,
    entity: Entity,
    mut trace: Traced<P>,
    baseline: Option<P>,
    position: P,
) {
    if trace.pose != position {
        trace.path = Path::straight(trace.path.start, position);
        trace.pose = position;
    }
    trace.path.compact();
    if trace.cut || trace.path.start != baseline.unwrap_or(position) || !trace.path.bends.is_empty()
    {
        paths.insert(entity, trace);
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    const SOLID: Layer = Layer::new("solid");

    #[derive(Resource)]
    struct Case(u32);

    #[expect(clippy::needless_pass_by_value, reason = "rules take Res by value")]
    fn prepare(case: Res<'_, Case>, mut level: LevelMut2d<'_>, mut entities: Entities<'_>) {
        let start = match case.0 {
            1 => {
                level.add_rect(Rect::new(vec2(-5, -1), vec2(5, 0)), SOLID);
                vec2(0, 0.1)
            }
            3 | 4 => {
                level.add_rect(Rect::new(vec2(1.1, -5), vec2(2, 5)), SOLID);
                Vec2::ZERO
            }
            _ => Vec2::ZERO,
        };
        entities.spawn((Transform2d::at(start.x, start.y), Collider2d::circle(0.1)));
    }

    #[expect(clippy::needless_pass_by_value, reason = "rules take Res by value")]
    fn step(
        case: Res<'_, Case>,
        level: Level2d<'_>,
        mover: Single<'_, (&mut Transform2d, &Collider2d)>,
    ) {
        let (at, body) = mover.into_inner();
        if case.0 == 2 {
            let carry = level.move_shape(at.position, body, vec2(2, 0)).on(SOLID);
            at.follow(&carry);
        }
        let delta = match case.0 {
            1 => vec2(2, -1),
            3 => vec2(3, 3),
            4 => vec2(4, 0),
            _ => vec2(0, 1),
        };
        let moved = level.move_shape(at.position, body, delta).on(SOLID);
        at.follow(&moved);
    }

    #[expect(clippy::needless_pass_by_value, reason = "rules take Res by value")]
    fn last_rule(case: Res<'_, Case>, space: Space2d<'_>) {
        let paths = &space.view.paths;
        let legs = paths
            .values()
            .map(|trace| 1 + trace.path.bends.len())
            .sum::<usize>();
        let expected = if case.0 >= 3 { (1, 2) } else { (0, 0) };
        assert_eq!((paths.len(), legs), expected);
        println!(
            "case={} last_rule paths={} legs={legs}",
            case.0,
            paths.len()
        );
    }

    #[test]
    fn follow_storage_record() -> Result {
        println!("Transform2d bytes: {}", size_of::<Transform2d>());
        assert_eq!(size_of::<Transform2d>(), 16);
        for case in 0_u32..5 {
            let mut game = Game::new("Follow storage")
                .tick_rate(1)
                .resource(Case(case))
                .scene(|scene: &mut Scene| {
                    scene.on_enter(prepare);
                    scene.rules((step, last_rule));
                })
                .test()?;
            game.step()?;
            assert_eq!(game.stored_paths(), 0);
            println!("case={case} after_commit paths=0 legs=0");
            let endpoint = game.digest();
            game.rewind(1)?;
            assert_eq!(game.stored_paths(), 0);
            assert!(game.replay_next()?);
            assert_eq!(game.digest(), endpoint);
            assert_eq!(game.stored_paths(), 0);
        }
        Ok(())
    }
}

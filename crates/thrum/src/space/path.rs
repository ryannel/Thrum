use std::{
    any::{Any, TypeId},
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use smallvec::SmallVec;

use crate::{Entity, Num, Transform2d, Transform3d, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Waypoint {
    pub(super) time: Num,
    pub(super) position: Vec2,
}

pub(super) type Legs = SmallVec<[Waypoint; 5]>;

#[derive(Clone, Debug)]
pub(super) struct Path {
    pub(super) start: Vec2,
    pub(super) end: Vec2,
    // An empty list represents one leg for the whole tick. A nonempty
    // list contains the interior waypoints, including the start of a rest.
    pub(super) bends: Legs,
}

impl Path {
    pub(super) fn straight(start: Vec2, end: Vec2) -> Self {
        Self {
            start,
            end,
            bends: Legs::new(),
        }
    }

    pub(super) fn at(&self, time: Num) -> Vec2 {
        self.waypoints()
            .zip(self.waypoints().skip(1))
            .find(|(_, next)| time <= next.time)
            .map_or(self.end, |(previous, next)| {
                if time == previous.time {
                    previous.position
                } else if time == next.time {
                    next.position
                } else {
                    previous.position.lerp(
                        next.position,
                        (time - previous.time) / (next.time - previous.time),
                    )
                }
            })
    }

    pub(super) fn waypoints(&self) -> impl Iterator<Item = Waypoint> + '_ {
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

    pub(super) fn add(self, next: Self) -> Self {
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

    pub(super) fn compact(&mut self) {
        if self
            .bends
            .iter()
            .all(|point| point.position == self.start.lerp(self.end, point.time))
        {
            self.bends.clear();
        }
    }
}

pub(super) fn times<'a>(first: &'a Path, second: &'a Path) -> impl Iterator<Item = Num> + 'a {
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
pub(super) struct Traced {
    pub(super) path: Path,
    pub(super) pose: Vec2,
    pub(super) cut: bool,
}

pub(crate) struct Update {
    prior: Vec2,
    replace: bool,
    path: Path,
}

pub(super) type Paths = BTreeMap<Entity, Traced>;

#[derive(Default)]
pub(crate) struct Writes {
    pending: Mutex<BTreeMap<usize, SmallVec<[Update; 1]>>>,
    /// Addresses of the 3D transforms that teleported.
    jumps: Mutex<BTreeSet<usize>>,
    active: AtomicBool,
}

impl Writes {
    pub(crate) fn clear(&self) {
        if self.active.swap(false, Ordering::Relaxed) {
            self.pending.lock().expect("transform path writes").clear();
            self.jumps.lock().expect("transform jumps").clear();
        }
    }
}

#[derive(Clone)]
pub(crate) struct Scope {
    writes: Arc<Writes>,
    prior: Option<Arc<Paths>>,
}

impl Scope {
    pub(crate) fn new(candidate: &crate::runtime::Candidate) -> Self {
        let rows = candidate.space.lock().expect("motion scratch");
        let prior = (!rows.paths.is_empty()).then(|| Arc::clone(&rows.paths));
        Self {
            writes: Arc::clone(&candidate.path_writes),
            prior,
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

fn as_transform<T: Any>(value: &T) -> Option<&Transform2d> {
    let value: &dyn Any = value;
    value.downcast_ref()
}

pub(crate) fn lend<T: Any>(value: &T, entity: Entity) {
    WRITES.with(|slot| {
        if let Some(scope) = slot.borrow().as_ref()
            && scope
                .prior
                .as_deref()
                .is_some_and(|prior| prior.contains_key(&entity))
            && let Some(at) = as_transform(value)
        {
            scope
                .writes
                .pending
                .lock()
                .expect("transform path writes")
                .entry(address(at))
                .or_default();
            scope.writes.active.store(true, Ordering::Relaxed);
        }
    });
}

fn record(at: &Transform2d, path: &Path, replace: bool) {
    WRITES.with(|slot| {
        let slot = slot.borrow();
        let Some(scope) = slot.as_ref() else { return };
        let writes = &scope.writes;
        let exceptional = replace || at.position != path.start || !path.bends.is_empty();
        if !exceptional && !writes.active.load(Ordering::Relaxed) {
            return;
        }
        let mut pending = writes.pending.lock().expect("transform path writes");
        let entry = if exceptional {
            writes.active.store(true, Ordering::Relaxed);
            Some(pending.entry(address(at)).or_default())
        } else {
            pending.get_mut(&address(at))
        };
        if let Some(entry) = entry {
            entry.push(Update {
                prior: at.position,
                path: path.clone(),
                replace,
            });
        }
    });
}

pub(crate) fn follow(at: &mut Transform2d, moved: &super::Moved2d) {
    record(at, &moved.path, false);
    at.position = moved.position;
}

pub(crate) fn teleport(at: &mut Transform2d, point: Vec2) {
    record(at, &Path::straight(point, point), true);
    at.position = point;
}

pub(crate) fn submit<T: Any>(value: &T, entity: Entity, candidate: &mut crate::runtime::Candidate) {
    if !candidate.path_writes.active.load(Ordering::Relaxed) {
        return;
    }
    if let Some(at) = as_transform(value) {
        submit_transform(at, entity, candidate);
    } else if TypeId::of::<T>() == TypeId::of::<Transform3d>() {
        submit_jump(address(value), entity, candidate);
    }
}

/// Remember that a 3D transform jumps, for the picture that shows it.
pub(crate) fn cut(at: &Transform3d) {
    WRITES.with(|slot| {
        if let Some(scope) = slot.borrow().as_ref() {
            scope
                .writes
                .jumps
                .lock()
                .expect("transform jumps")
                .insert(address(at));
            scope.writes.active.store(true, Ordering::Relaxed);
        }
    });
}

fn submit_jump(address: usize, entity: Entity, candidate: &mut crate::runtime::Candidate) {
    let jumped = candidate
        .path_writes
        .jumps
        .lock()
        .expect("transform jumps")
        .remove(&address);
    if jumped {
        candidate
            .space
            .lock()
            .expect("transform paths")
            .jumps
            .push(entity);
    }
}

// Keep the path maps and their update machinery in the engine. A game
// compiling a typed rule only needs the activity and type checks above.
fn submit_transform(at: &Transform2d, entity: Entity, candidate: &mut crate::runtime::Candidate) {
    let mut rows = candidate.space.lock().expect("transform paths");
    let updates = candidate
        .path_writes
        .pending
        .lock()
        .expect("transform path writes")
        .remove(&address(at));
    if !rows.paths.contains_key(&entity) && updates.is_none() {
        return;
    }
    let baseline = rows.start_position(entity);
    let paths = Arc::make_mut(&mut rows.paths);
    let previous = paths.remove(&entity);
    let Some(updates) = updates.filter(|updates| !updates.is_empty()) else {
        if let Some(previous) = previous {
            keep_path(paths, entity, previous, baseline, at.position);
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
        at.position,
    );
}

fn keep_path(
    paths: &mut BTreeMap<Entity, Traced>,
    entity: Entity,
    mut trace: Traced,
    baseline: Option<Vec2>,
    position: Vec2,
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

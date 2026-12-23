use thrum_core::profile::Number;

use super::{
    MoveContact, MoveSettings, MoveSurface, Path, Surface,
    scene::{Hit, Scene, inward},
};
use crate::{MAX_HALF_GAP_MOTION, SweepGap, Vector3, n};

/// The most times a move travels and meets something new.
const ROUNDS: usize = 4;

/// The most surfaces a move turns along where it stands. They spend no rounds, so that a corner
/// of the ground, where many faces meet, cannot use up a walk before it begins.
const TOUCHES: usize = 12;

#[derive(Debug, Clone, Default)]
pub(super) struct Planes {
    planes: [Option<(MoveSurface, Vector3)>; ROUNDS + TOUCHES + 3],
}

impl Planes {
    pub(super) fn push(&mut self, surface: MoveSurface, grounded: bool, settings: MoveSettings) {
        let normal = if surface.class == Surface::Floor
            && settings.classify(surface.normal) != Surface::Floor
        {
            // The rim of a stair supports as the level top it belongs to.
            settings.up
        } else if grounded
            && surface.class == Surface::Wall
            && surface.normal.dot(settings.up) > Number::ZERO
        {
            settings
                .horizontal(surface.normal)
                .unit()
                .unwrap_or(surface.normal)
        } else {
            surface.normal
        };
        self.add(surface, normal);
    }

    /// Stop a velocity at every plane, with floors ending a fall and nothing more.
    pub(super) fn stop(&self, velocity: Vector3, settings: MoveSettings) -> Vector3 {
        let mut walls = Self::default();
        let mut floor = false;
        for &(surface, normal) in self.planes.iter().flatten() {
            if surface.class == Surface::Floor {
                floor = true;
            } else {
                walls.add(surface, normal);
            }
        }
        let landed = |velocity: Vector3| {
            let fall = velocity.dot(settings.up);
            if floor && fall < Number::ZERO {
                velocity - settings.up * fall
            } else {
                velocity
            }
        };
        landed(clip(landed(velocity), &walls, settings))
    }

    fn add(&mut self, surface: MoveSurface, normal: Vector3) {
        for entry in &mut self.planes {
            if let Some((_, previous)) = entry {
                if *previous == normal {
                    return;
                }
            } else {
                *entry = Some((surface, normal));
                return;
            }
        }
    }
}

pub(super) fn clip(motion: Vector3, planes: &Planes, settings: MoveSettings) -> Vector3 {
    let mut clipped = motion;
    for _ in 0..ROUNDS {
        let mut changed = false;
        for &(surface, normal) in planes.planes.iter().flatten() {
            if inward(clipped, normal) {
                let axis =
                    if surface.class == Surface::Floor && normal.dot(settings.up) > Number::ZERO {
                        settings.up
                    } else {
                        normal
                    };
                clipped = clipped - axis * (clipped.dot(normal) / axis.dot(normal));
                changed = true;
            }
        }
        if !changed {
            return clipped;
        }
    }
    // A rounded or acute crease can converge slowly under sequential
    // projection. Test exact crease directions against the whole set.
    let mut best = Vector3::ZERO;
    let mut distance = motion.dot(motion);
    for (index, &(_, first)) in planes.planes.iter().flatten().enumerate() {
        for &(_, second) in planes.planes.iter().flatten().skip(index + 1) {
            if let Some(crease) = first.cross(second).unit() {
                let candidate = crease * motion.dot(crease);
                let offset = (candidate - motion).length();
                if offset * offset < distance
                    && planes
                        .planes
                        .iter()
                        .flatten()
                        .all(|&(_, normal)| !inward(candidate, normal))
                {
                    best = candidate;
                    distance = offset * offset;
                }
            }
        }
    }
    best
}

pub(super) struct Step {
    path: Path,
    remaining: Vector3,
}

pub(super) struct Slide {
    pub(super) planes: Planes,
    pub(super) blocked: bool,
}

/// Take a contact. The rim of a step too high for the foot at `from` is a wall.
fn contact(
    scene: &Scene<'_>,
    path: &mut Path,
    hit: Hit,
    remaining: Vector3,
    from: Option<Vector3>,
) -> MoveSurface {
    let mut surface = scene.surface(hit.target, hit.sweep.normal, hit.sweep.point);
    if from.is_some_and(|from| scene.ledge(from, surface.normal, || surface.point)) {
        surface.class = Surface::Wall;
    }
    path.contact(MoveContact {
        surface,
        depth: hit.sweep.depth,
        mover_position: path.position(),
        fraction: path.time(),
        motion_left: remaining,
    });
    surface
}

/// Take the contact that ends a step or a snap, which `landing` found to be a floor.
fn land(scene: &Scene<'_>, path: &mut Path, hit: Hit, remaining: Vector3) {
    path.contact(MoveContact {
        surface: MoveSurface {
            class: Surface::Floor,
            ..scene.surface(hit.target, hit.sweep.normal, hit.sweep.point)
        },
        depth: hit.sweep.depth,
        mover_position: path.position(),
        fraction: path.time(),
        motion_left: remaining,
    });
}

/// Where a slide's steps are measured from.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Foot {
    /// In the air, where no rim is a step.
    Air,
    /// On a floor, from wherever the slide has reached.
    Ground,
    /// Raised over a step, from the pose the step began at.
    Raised(Vector3),
}

pub(super) fn slide(
    scene: &Scene<'_>,
    path: &mut Path,
    motion: Vector3,
    foot: Foot,
    step: &mut Option<Step>,
) -> Slide {
    let grounded = foot != Foot::Air;
    let from = |path: &Path| match foot {
        Foot::Air => None,
        Foot::Ground => Some(path.position()),
        Foot::Raised(from) => Some(from),
    };
    let settings = scene.settings;
    let mut remaining = motion;
    let mut state = Slide {
        blocked: false,
        planes: Planes::default(),
    };
    let (mut rounds, mut touches) = (0, 0);
    while rounds < ROUNDS && remaining != Vector3::ZERO {
        let start = path.position();
        if touches < TOUCHES
            && let Some(hit) = scene.touching(start, remaining)
        {
            touches += 1;
            let surface = contact(scene, path, hit, remaining, from(path));
            state.blocked = true;
            remember_step(step, path, remaining, surface, grounded, settings);
            let floor = surface.class == Surface::Floor;
            if hit.sweep.depth > Number::ZERO && !floor {
                // The measured exit plane takes precedence over classification
                // for motion that would go deeper into an initial overlap.
                state.planes.add(
                    MoveSurface {
                        class: Surface::Wall,
                        ..surface
                    },
                    surface.normal,
                );
            } else {
                state.planes.push(surface, grounded, settings);
            }
            remaining = clip(remaining, &state.planes, settings);
            continue;
        }
        rounds += 1;
        let adjusted = scene.set_out(start, remaining, from(path));
        let motion = scene.domain_motion(adjusted, remaining);
        state.blocked |= motion != remaining;
        let hit = scene.cast(adjusted, motion, None);
        let fraction = hit.map_or(Number::ONE, |hit| hit.sweep.fraction);
        let end = scene.safe_end(adjusted, motion * fraction);
        if end != adjusted + motion * fraction {
            // A rejected endpoint cannot contribute a hit or spend time that
            // belonged to the rest of the checked motion.
            state.blocked = true;
            let share = if motion == Vector3::ZERO {
                Number::ZERO
            } else {
                ((end - adjusted).length() / motion.length()).min(fraction)
            };
            path.travel(end, path.time() + (Number::ONE - path.time()) * share);
            break;
        }
        let time = path.time() + (Number::ONE - path.time()) * fraction;
        if end != start {
            path.travel(end, time);
        }
        let Some(hit) = hit else { break };
        remaining = motion * (Number::ONE - fraction);
        let surface = contact(scene, path, hit, remaining, from(path));
        state.blocked |= inward(motion, surface.normal);
        remember_step(step, path, remaining, surface, grounded, settings);
        state.planes.push(surface, grounded, settings);
        remaining = clip(remaining, &state.planes, settings);
    }
    state
}

fn remember_step(
    step: &mut Option<Step>,
    path: &Path,
    remaining: Vector3,
    surface: MoveSurface,
    grounded: bool,
    settings: MoveSettings,
) {
    if grounded
        && settings.step_height > Number::ZERO
        && surface.class == Surface::Wall
        && step.is_none()
    {
        *step = Some(Step {
            path: path.clone(),
            remaining,
        });
    }
}

impl Slide {
    pub(super) fn try_step(&mut self, scene: &Scene<'_>, path: &mut Path, step: &Step) {
        let settings = scene.settings;
        let foot = step.path.position();
        let level_motion = settings.horizontal(step.remaining);
        let Some(forward) = level_motion.unit() else {
            return;
        };
        // Rise from a gap that rounding on the way up cannot close against the wall.
        let start = scene.set_out(foot, level_motion, Some(foot));
        let level_motion = level_motion - settings.horizontal(start - foot);
        // Under a low ceiling, rise as far as there is room.
        let rise = scene.domain_motion(
            start,
            settings.up * settings.step_height.min(n(MAX_HALF_GAP_MOTION)),
        );
        let room = scene
            .cast(start, rise, None)
            .map_or(Number::ONE, |hit| hit.sweep.fraction);
        let raised = scene.safe_end(start, rise * room);
        if (raised - start).dot(settings.up) <= Number::ZERO {
            return;
        }
        // Cross far enough to stand over the edge from the gap a wall holds, however slow the walk.
        let least = SweepGap::Tolerance.units();
        let level_motion = if level_motion.dot(forward) < least {
            scene.domain_motion(raised, forward * least)
        } else {
            level_motion
        };
        let mut crossing = Path::new(raised);
        let trial = slide(
            scene,
            &mut crossing,
            level_motion,
            Foot::Raised(foot),
            &mut None,
        );
        if crossing.legs().is_empty() {
            return;
        }
        let Some((end, hit, remaining)) =
            landing(scene, crossing.position(), start - raised, Some(foot))
        else {
            return;
        };
        // Along a plain wall the trial comes out where the slide did, give or take rounding.
        let gained = (end - path.position()).dot(forward);
        if gained <= Number::ONE / n(1 << 12) {
            return;
        }
        *path = step.path.clone();
        path.append_step(&crossing, end);
        land(scene, path, hit, remaining);
        self.planes = trial.planes;
        self.blocked = trial.blocked;
    }
}

pub(super) fn try_snap(scene: &Scene<'_>, path: &mut Path) {
    let settings = scene.settings;
    if settings.snap_distance == Number::ZERO
        || path.legs().is_empty()
        || scene.resting(path.position()).floor.is_some()
    {
        return;
    }
    let descent = -settings.up * settings.snap_distance.min(n(MAX_HALF_GAP_MOTION));
    if let Some((end, hit, remaining)) = landing(scene, path.position(), descent, None) {
        path.append_snap(end);
        land(scene, path, hit, remaining);
    }
}

/// Go down to a floor. A step names the pose its rise is measured from, and a snap needs none.
fn landing(
    scene: &Scene<'_>,
    start: Vector3,
    motion: Vector3,
    from: Option<Vector3>,
) -> Option<(Vector3, Hit, Vector3)> {
    let motion = scene.domain_motion(start, motion);
    let hit = scene.cast(start, motion, None)?;
    let travelled = motion * hit.sweep.fraction;
    let end = scene.safe_end(start, travelled);
    let (normal, point) = (hit.sweep.normal, || hit.sweep.point);
    if scene.support(from.unwrap_or(end), hit.struck, normal, point) != Surface::Floor
        || from.is_some_and(|from| scene.ledge(from, normal, point))
    {
        return None;
    }
    (end == start + travelled && end != start).then_some((
        scene.stand(end),
        hit,
        motion * (Number::ONE - hit.sweep.fraction),
    ))
}

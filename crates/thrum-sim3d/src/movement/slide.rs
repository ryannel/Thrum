use thrum_core::profile::Number;

use super::{
    MoveContact, MoveSettings, MoveSurface, Path, Surface,
    scene::{Hit, Scene, inward},
};
use crate::{MAX_HALF_GAP_MOTION, Vector3, n};

const ROUNDS: usize = 4;

#[derive(Clone, Default)]
pub(super) struct Planes {
    planes: [Option<(MoveSurface, Vector3)>; ROUNDS + 3],
}

impl Planes {
    pub(super) fn push(&mut self, surface: MoveSurface, grounded: bool, settings: MoveSettings) {
        let normal = if grounded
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

fn contact(scene: &Scene<'_>, path: &mut Path, hit: Hit, remaining: Vector3) -> MoveSurface {
    let surface = scene.surface(hit.target, hit.hit.normal, hit.hit.point);
    path.contact(MoveContact {
        surface,
        depth: hit.hit.depth,
        mover_position: path.position(),
        fraction: path.time(),
        motion_left: remaining,
    });
    surface
}

pub(super) fn slide(
    scene: &Scene<'_>,
    path: &mut Path,
    motion: Vector3,
    grounded: bool,
    step: &mut Option<Step>,
) -> Slide {
    let settings = scene.settings;
    let mut remaining = motion;
    let mut state = Slide {
        blocked: false,
        planes: Planes::default(),
    };
    for _ in 0..ROUNDS {
        if remaining == Vector3::ZERO {
            break;
        }
        let start = path.position();
        if let Some(hit) = scene.touching(start, remaining) {
            let surface = contact(scene, path, hit, remaining);
            state.blocked = true;
            remember_step(step, path, remaining, surface, grounded, settings);
            if hit.hit.depth > Number::ZERO {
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
        let adjusted = scene.set_out(start, remaining);
        let motion = scene.domain_motion(adjusted, remaining);
        state.blocked |= motion != remaining;
        let hit = scene.cast(adjusted, motion, None);
        let fraction = hit.map_or(Number::ONE, |hit| hit.hit.fraction);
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
        let surface = contact(scene, path, hit, remaining);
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
        let start = step.path.position();
        let level_motion = settings.horizontal(step.remaining);
        let Some(forward) = level_motion.unit() else {
            return;
        };
        let rise = settings.up * settings.step_height.min(n(MAX_HALF_GAP_MOTION));
        if scene.domain_motion(start, rise) != rise || scene.cast(start, rise, None).is_some() {
            return;
        }
        let raised = scene.safe_end(start, rise);
        if raised != start + rise {
            return;
        }
        let mut crossing = Path::new(raised);
        let trial = slide(scene, &mut crossing, level_motion, false, &mut None);
        if crossing.legs().is_empty() {
            return;
        }
        let Some((end, hit, remaining)) = landing(scene, crossing.position(), -rise) else {
            return;
        };
        if (end - start).dot(forward) <= (path.position() - start).dot(forward) {
            return;
        }
        *path = step.path.clone();
        path.append_step(&crossing, end);
        contact(scene, path, hit, remaining);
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
    if let Some((end, hit, remaining)) = landing(scene, path.position(), descent) {
        path.append_snap(end);
        contact(scene, path, hit, remaining);
    }
}

fn landing(scene: &Scene<'_>, start: Vector3, motion: Vector3) -> Option<(Vector3, Hit, Vector3)> {
    let motion = scene.domain_motion(start, motion);
    let hit = scene.cast(start, motion, None)?;
    if scene.settings.classify(hit.hit.normal) != Surface::Floor {
        return None;
    }
    let travelled = motion * hit.hit.fraction;
    let end = scene.safe_end(start, travelled);
    (end == start + travelled && end != start).then_some((
        end,
        hit,
        motion * (Number::ONE - hit.hit.fraction),
    ))
}

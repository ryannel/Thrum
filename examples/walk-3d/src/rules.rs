use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        EntityWriter, Executor, GameRuntime, HistoryGame, InputFrame, ReadPermit, RegisteredSystem,
        RegisteredWorldError, Stage, StructuralPermit, SystemId, SystemSpec, TickGame, WorldRead,
        WritePermit,
    },
};
use thrum_sim3d::{
    Collider, ColliderIndex, FixedLevel, Heightfield, MoveScene, MoveSettings, RayMode, Shape,
    Vector3 as V, move_shape,
};

use crate::{
    level::{Course, LANES, n},
    witness::{Observations, fixed_probes, movement},
};

pub(super) type Frames = [InputFrame<()>; 3];
const GATE_ID: StableId = StableId(4);

#[derive(Clone, Copy)]
struct Character {
    anchor: V,
    kind: u32,
}

impl Character {
    fn shape(self) -> Shape {
        let radius = N::ONE / n(2);
        match self.kind {
            0 => Shape::Sphere {
                center: self.anchor,
                radius,
            },
            1 => Shape::Capsule {
                ends: [self.anchor, self.anchor + V::AXES[1]],
                radius,
            },
            _ => Shape::Cuboid {
                center: self.anchor,
                half_edges: V::AXES.map(|axis| axis * radius),
            },
        }
    }
}

impl StateEncode for Character {
    fn encode(&self, digest: &mut Digest<'_>) {
        [self.anchor.x, self.anchor.y, self.anchor.z].encode(digest);
        self.kind.encode(digest);
    }
    fn is_finite(&self) -> bool {
        [self.anchor.x, self.anchor.y, self.anchor.z].is_finite()
    }
}
impl StateDecode for Character {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let [x, y, z] = <[N; 3]>::decode(reader)?;
        let kind = u32::decode(reader)?;
        if kind >= 3 {
            return Err(StateDecodeError::Invalid);
        }
        Ok(Self {
            anchor: V::new(x, y, z),
            kind,
        })
    }
}

#[derive(Clone, Copy)]
struct Job {
    handle: Handle,
    character: Character,
    motion: V,
    witnesses: [bool; 5],
    queries: u64,
}

impl Job {
    fn run(&mut self, level: &FixedLevel, index: &ColliderIndex, terrain: &Heightfield) {
        let shape = self.character.shape();
        let start = self.character.anchor;
        let result = move_shape(
            shape,
            self.motion,
            self.motion,
            MoveScene {
                fixed: Some((level, 1)),
                indexes: &[],
            },
            MoveSettings {
                step_height: N::ONE / n(2),
                snap_distance: N::ONE / n(2),
                ..MoveSettings::default()
            },
        )
        .expect("valid walk move");
        self.witnesses = movement(
            self.character.kind as usize,
            start,
            self.motion,
            &result,
            terrain,
        );
        self.character.anchor = result.end;
        self.queries = self.probes(shape.translated(result.end - start), level, index);
    }

    fn probes(self, shape: Shape, level: &FixedLevel, index: &ColliderIndex) -> u64 {
        let mut neighbors = Vec::new();
        let mut rays = Vec::new();
        let mut fixed = Vec::new();
        // Ask about neighbouring characters from the new pose, against the tick's start index.
        let anchor = self.character.anchor;
        let probe = Shape::Sphere {
            center: anchor,
            radius: n(14),
        };
        let omit = Some(self.handle.slot);
        index
            .overlap(probe, omit, &mut neighbors)
            .expect("character overlap");
        index
            .ray(
                anchor + V::AXES[1] * n(4),
                -V::AXES[1] * n(8),
                RayMode::First,
                None,
                &mut rays,
            )
            .expect("character ray");
        level
            .overlap(shape.translated(-V::AXES[1] / n(8)), 1, &mut fixed)
            .expect("level overlap");
        let mut digest = Digest::default();
        (neighbors.len() as u64).encode(&mut digest);
        for entry in neighbors {
            entry.slot.encode(&mut digest);
            entry.distance_squared.encode(&mut digest);
        }
        (rays.len() as u64).encode(&mut digest);
        for entry in rays {
            entry.slot.encode(&mut digest);
            entry.hit.fraction.encode(&mut digest);
        }
        (fixed.len() as u64).encode(&mut digest);
        for entry in fixed {
            (entry.id.piece as u64).encode(&mut digest);
            entry
                .id
                .triangle
                .map_or(0, |id| id as u64 + 1)
                .encode(&mut digest);
            entry.distance_squared.encode(&mut digest);
        }
        digest.finish()
    }
}

#[derive(Default)]
pub(super) struct Candidate {
    jobs: Vec<Job>,
    index: ColliderIndex,
    level: Option<(bool, FixedLevel)>,
    batch: Vec<(Handle, Character)>,
    digest: u64,
    pub observations: Observations,
}

fn batch(candidate: &Candidate) -> &dyn Any {
    &candidate.batch
}
fn gate_bundle(
    _: &Candidate,
    _: usize,
    writer: &mut EntityWriter<'_>,
) -> Result<(), RegisteredWorldError> {
    // The gate marker occupies a slot in the registered world. The stable
    // identity selects the gate piece in the level recipe.
    writer.add(true)?;
    Ok(())
}

pub(super) struct Walk {
    read: ReadPermit<Character>,
    write: WritePermit<Character>,
    structure: StructuralPermit,
    course: Course,
    frames: Frames,
    pub gate_edit: Option<bool>,
    pub digest: u64,
}

impl Walk {
    fn simulate(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let gate = (0..4)
            .filter_map(|slot| world.live_at_slot(slot))
            .find(|live| live.stable_id() == GATE_ID);
        if let Some(add) = self.gate_edit {
            if add {
                assert!(gate.is_none(), "gate is absent before adding");
                edits.push(Edit::spawn(&self.structure, GATE_ID, 0, gate_bundle));
            } else {
                edits.push(Edit::despawn(
                    &self.structure,
                    gate.expect("gate to remove").handle(),
                ));
            }
            return Ok(());
        }
        let column = world.column(&self.read)?;
        let mut colliders = Vec::with_capacity(3);
        for slot in 0..3 {
            let handle = world.live_at_slot(slot).expect("seeded character").handle();
            let character = *column.at_slot(slot).expect("character component");
            let [x, _, z] = self.frames[character.kind as usize].axes.map(N::from_axis);
            candidate.jobs.push(Job {
                handle,
                character,
                motion: V::new(x * n(4), N::ZERO, z * n(4)),
                witnesses: [false; 5],
                queries: 0,
            });
            colliders.push(Collider {
                slot,
                shape: character.shape(),
            });
        }
        candidate.index.build(&colliders).expect("walk index");
        let gate_present = gate.is_some();
        if candidate
            .level
            .as_ref()
            .is_none_or(|(cached, _)| *cached != gate_present)
        {
            candidate.level = Some((gate_present, self.course.level(gate_present)));
        }
        let (_, level) = candidate.level.as_ref().expect("current level recipe");
        executor.for_each_mut(&mut candidate.jobs, |job| {
            job.run(level, &candidate.index, &self.course.terrain);
        });

        let mut observations = fixed_probes(level, &self.course.terrain);
        let mut digest = Digest::default();
        observations.ray_words.encode(&mut digest);
        gate_present.encode(&mut digest);
        for job in &candidate.jobs {
            job.queries.encode(&mut digest);
            candidate.batch.push((job.handle, job.character));
            observations.movement[job.character.kind as usize] = job.witnesses;
        }
        observations.parallel_jobs = if executor.mode()
            == thrum_core::sim::ExecutionMode::RayonForced
            && !cfg!(target_arch = "wasm32")
        {
            candidate.jobs.len()
        } else {
            0
        };
        candidate.observations = observations;
        candidate.digest = digest.finish();
        edits.push(Edit::replace_batch(&self.write, batch));
        Ok(())
    }
}

impl TickGame for Walk {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();
    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.jobs.clear();
        candidate.batch.clear();
        candidate.digest = self.digest;
        candidate.observations = Observations::default();
    }
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn profile_resources<'a>(&self, candidate: &'a Candidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.digest)
    }
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Candidate,
        _: u64,
        _: &mut EditWriter<'_, Candidate>,
    ) {
    }
    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &Candidate) {
        self.digest = candidate.digest;
    }
}

impl HistoryGame for Walk {
    type HistoryState = u64;
    type HistoryRecord = Frames;
    type TickRequest = Frames;
    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &u64 {
        &self.digest
    }
    fn restore_history_state(&mut self, state: &u64) {
        self.digest = *state;
    }
    fn new_history_record(&self) -> Frames {
        self.frames.clone()
    }
    fn record_history_tick(&self, request: &Frames, record: &mut Frames) {
        record.clone_from(request);
    }
    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &Frames,
    ) -> Result<(), Self::Error> {
        for (index, frame) in record.iter().enumerate() {
            if frame.tick != tick || frame.actor.0 != index as u64 || frame.validate_axes().is_err()
            {
                return Err(RegisteredWorldError::InvalidHandle);
            }
        }
        self.frames.clone_from(record);
        Ok(())
    }
}

pub(super) fn setup(frames: Frames) -> (GameRuntime<Walk>, Walk, Candidate) {
    let mut registry = ComponentRegistry::default();
    let character = registry
        .register_profile::<Character>(ComponentSchemaId(1))
        .expect("character schema");
    registry
        .register_profile::<bool>(ComponentSchemaId(2))
        .expect("gate marker schema");
    let id = SystemId(1);
    let mut runtime = GameRuntime::new_published(
        WorldEpoch(1),
        4,
        registry,
        vec![RegisteredSystem::new(
            SystemSpec {
                id,
                stage: Stage::Simulate,
                after: vec![],
                accesses: vec![
                    Access {
                        key: AccessKey::Component(character),
                        mode: AccessMode::Write,
                    },
                    Access {
                        key: AccessKey::External(1),
                        mode: AccessMode::Write,
                    },
                ],
            },
            Walk::simulate,
        )],
    )
    .expect("walk runtime");
    let mut game = Walk {
        read: runtime.read_permit(id).expect("character read"),
        write: runtime.write_permit(id).expect("character write"),
        structure: runtime
            .structural_permit(id, 1)
            .expect("gate structural edit"),
        course: Course::new(),
        frames,
        gate_edit: None,
        digest: 0,
    };
    for (kind, lane) in (0u32..).zip(LANES) {
        let anchor = V::new(n(-2), n(1) / n(2) + n(3) / n(256), n(lane));
        runtime
            .seed(StableId(u128::from(kind) + 1), |writer| {
                writer.add(Character { anchor, kind })?;
                Ok(())
            })
            .expect("seed character");
    }
    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut game, &mut candidate);
    (runtime, game, candidate)
}

//! The concrete 10k-entity V1 workload. Engine crates remain game agnostic.

use std::num::NonZeroU32;

use crate::simulation::{
    ComponentEntity, Ownership, Position, PublishedPage, SimAction, SimConfig, Simulation, Velocity,
};
use thrum_core::{ActorId, Origin, PeerId, StableId, WorldEpoch, sim::InputFrame};
use thrum_render::extract::{ExtractReport, RenderExtractor, SourceTick};

pub(crate) const ENTITY_COUNT: usize = 10_000;
pub(crate) const MOVING_COUNT: usize = 1_500;
pub(crate) const NEUTRAL_SUBJECT_SLOT: usize = 5050;
pub(crate) const REFLECTION_SUBJECT_SLOT: usize = 5052;
pub(crate) const REFLECTION_SUBJECT_POSITION: [f32; 3] = [-0.5, 0.009, 0.78];
pub(crate) const REFLECTION_SUBJECT_MATERIAL: u64 = 2;
pub(crate) const LOCAL_PEER: PeerId = PeerId(1);
pub(crate) const PEER_COUNT: usize = 4;
/// Moving-route proof overlay: static grid slots outside the moving prefix, the
/// controlled peers and the subjects, reseeded at valley metres in front of the
/// cooked sphere and rock. Heights are the terrain surface plus a 0.18 m half extent.
#[cfg(feature = "proving")]
pub(crate) const ROUTE_OVERLAY: [(usize, [f32; 3]); 11] = [
    (5060, [-0.6, 240.075, -3.5]),
    (5061, [0.6, 240.090, -3.5]),
    (5062, [-1.0, 240.097, -5.5]),
    (5063, [0.0, 240.111, -5.5]),
    (5064, [1.0, 240.122, -5.5]),
    (5065, [-1.0, 240.110, -7.0]),
    (5066, [0.0, 240.116, -7.0]),
    (5067, [1.0, 240.122, -7.0]),
    (5068, [-1.0, 240.124, -8.5]),
    (5069, [0.0, 240.121, -8.5]),
    (5070, [1.0, 240.121, -8.5]),
];
/// The night stop uses these same positions and colours for illumination and visible emitters.
#[cfg(feature = "proving")]
pub(crate) const NIGHT_LAMPS: [([f32; 3], [f32; 3]); 4] = [
    ([-1.35, 240.55, -3.0], [0.30, 0.13, 0.06]),
    ([1.35, 240.50, -3.0], [0.06, 0.19, 0.30]),
    ([-1.65, 240.55, -7.8], [0.08, 0.27, 0.12]),
    ([1.65, 240.55, -7.8], [0.29, 0.12, 0.22]),
];
/// First reserved entity of the four visible night-lamp emitters.
#[cfg(feature = "proving")]
pub(crate) const NIGHT_LAMP_FIRST_SLOT: usize = 5071;
#[cfg(feature = "proving")]
const FIRST_LAMP_MATERIAL: u64 = REFLECTION_SUBJECT_MATERIAL + 1;

/// The overlay slot whose cold basis mirrors local x (a negative determinant).
#[cfg(feature = "proving")]
pub(crate) const ROUTE_OVERLAY_MIRRORED_SLOT: usize = 5060;
/// M1's visible moving subject uses an existing automatic mover, not a render-only animation.
#[cfg(feature = "proving")]
pub(crate) const MOTION_SUBJECT_SLOT: usize = MOVING_COUNT - 1;
#[cfg(feature = "proving")]
pub(crate) const MOTION_SUBJECT_POSITION: [f32; 3] = [-6.0, 240.6, -5.0];

#[cfg(feature = "proving")]
fn route_overlay_position(index: usize) -> Option<[f32; 3]> {
    ROUTE_OVERLAY
        .iter()
        .find(|(slot, _)| *slot == index)
        .map(|(_, position)| *position)
}

pub(crate) fn binding(peer: PeerId) -> Ownership {
    Ownership {
        peer,
        connection_epoch: 1,
        actor: ActorId(peer.0),
    }
}

pub(crate) fn control_frame(
    peer: PeerId,
    axes: [f32; 3],
    tick: u64,
    sequence: u64,
) -> InputFrame<SimAction> {
    let owner = binding(peer);
    InputFrame::new(
        Origin {
            peer: owner.peer,
            connection_epoch: owner.connection_epoch,
            sequence,
        },
        owner.actor,
        tick,
        axes,
    )
}

/// The content a game host is prepared with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameContent {
    /// The original 10k diagnostic grid with its subjects and local lights.
    #[default]
    Grid,
    /// The dense flythrough field (about 100k instances, walls and a ground).
    #[cfg(feature = "proving")]
    Field,
    /// The populated showcase valley, with authored still props and closed drifts.
    Exit,
}

/// The moving-route proof overlay and its controls. Grid content only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RouteOverlay {
    /// No overlay: today's seeds, bases and lights, byte for byte.
    #[default]
    Off,
    /// Reseeded valley instances, one mirrored basis and the retuned light.
    #[cfg(feature = "proving")]
    Proof,
    /// M1 proof: the same static overlay plus one visible automatic mover.
    #[cfg(feature = "proving")]
    Motion,
    /// M3 temporal witness: moving prop/light and an authoritative replacement at tick 60.
    #[cfg(feature = "proving")]
    Reconstruction,
    /// The same instances and light with no mirrored basis (one-sided pipelines).
    #[cfg(feature = "proving")]
    Unmirrored,
    /// The proof overlay with the retuned light at zero intensity.
    #[cfg(feature = "proving")]
    LightOff,
    /// Valley night stop with four visible lamps around the contact props.
    #[cfg(feature = "proving")]
    LampStop,
    /// Night stop with visible emissive cores at the four point lights.
    #[cfg(feature = "proving")]
    NightLights,
    /// Diagnostic control: omit only the overlay's mirrored instance.
    #[cfg(feature = "draw-probe")]
    MirrorOmit,
    /// Diagnostic control: retain the overlay but omit the night star catalogue.
    #[cfg(feature = "draw-probe")]
    StarsOff,
}

impl GameContent {
    pub(crate) fn is_field(self) -> bool {
        #[cfg(feature = "proving")]
        {
            self == Self::Field
        }
        #[cfg(not(feature = "proving"))]
        {
            let _ = self;
            false
        }
    }

    /// Physical entity slots the content seeds and the renderer prepares.
    #[must_use]
    pub fn entity_count(self) -> usize {
        match self {
            Self::Grid | Self::Exit => ENTITY_COUNT,
            #[cfg(feature = "proving")]
            Self::Field => crate::field::ENTITY_COUNT,
        }
    }
}

pub(crate) fn simulation(
    content: GameContent,
    route_overlay: RouteOverlay,
) -> Result<Simulation, String> {
    selected_simulation(content, route_overlay, false)
}

pub(crate) fn selected_simulation(
    content: GameContent,
    route_overlay: RouteOverlay,
    clouds: bool,
) -> Result<Simulation, String> {
    weather_simulation(
        content,
        route_overlay,
        clouds.then(|| crate::simulation::Weather::new(crate::clouds::initial_state(), None)),
    )
}

pub(crate) fn weather_simulation(
    content: GameContent,
    route_overlay: RouteOverlay,
    clouds: Option<crate::simulation::Weather>,
) -> Result<Simulation, String> {
    let overlay = route_overlay != RouteOverlay::Off;
    match (content, overlay) {
        (GameContent::Grid, _) => grid_simulation(ENTITY_COUNT, route_overlay, clouds),
        #[cfg(feature = "proving")]
        (GameContent::Field, false) => field_simulation(clouds),
        (GameContent::Exit, false) => exit_simulation(
            clouds,
            #[cfg(feature = "proving")]
            crate::SunProofGeometry::Off,
        )
        .map_err(|error| error.to_string()),
        (_, true) => Err("the route overlay needs grid content".to_owned()),
    }
}

fn new_simulation(entity_count: usize, clouds: bool) -> Result<Simulation, String> {
    let make = if clouds {
        Simulation::new_clouded
    } else {
        Simulation::new
    };
    make(
        WorldEpoch(1),
        SimConfig {
            tick_hz: NonZeroU32::new(60).ok_or("invalid fixture tick rate")?,
            entity_capacity: entity_count + usize::from(clouds),
            peer_capacity: PEER_COUNT,
            actions_per_frame: 8,
            movement_speed: 6.0,
        },
    )
    .map_err(|error| format!("simulation setup: {error:?}"))
}

pub(crate) fn exit_simulation(
    clouds: Option<crate::simulation::Weather>,
    #[cfg(feature = "proving")] proof: crate::SunProofGeometry,
) -> Result<Simulation, crate::simulation::SimError> {
    let fixture = crate::exit_scene::layout();
    let mut sim = Simulation::new_exit(
        WorldEpoch(1),
        SimConfig {
            tick_hz: NonZeroU32::new(60).expect("exit tick rate"),
            entity_capacity: ENTITY_COUNT + usize::from(clouds.is_some()),
            peer_capacity: PEER_COUNT,
            actions_per_frame: 8,
            movement_speed: 6.0,
        },
        clouds.is_some(),
    )?;
    let forest = clouds
        .as_ref()
        .and_then(crate::simulation::Weather::forest_phase)
        .is_some();
    for (index, prop) in fixture.entities.iter().copied().enumerate() {
        // Keep the cooked slot mapping while omitting the V1 balloon show
        // from the weather-only proving ground, including its world work.
        let aloft = forest && prop.aloft();
        let drift = if aloft {
            None
        } else {
            fixture.loops.get(index).copied()
        };
        let position = prop.position();
        #[cfg(feature = "proving")]
        let (drift, position) = (
            proof.drift(index, drift),
            proof.position(index).unwrap_or(position),
        );
        sim.seed_drift(
            ComponentEntity {
                id: StableId(index as u128),
                position: drift.map_or(Position(position), |path| path.at(0)),
                velocity: Velocity::default(),
                health: 100,
                ownership: peer_ownership(ENTITY_COUNT, index)
                    .map_err(|_| crate::simulation::SimError::InvalidConfig)?,
                visual: (!aloft).then(|| prop.material()),
            },
            drift,
        )?;
    }
    sim.seed_weather(clouds)?;
    register_peers(&mut sim, ENTITY_COUNT)
        .map_err(|_| crate::simulation::SimError::InvalidOwnership)?;
    Ok(sim)
}

/// The exit scene's normal authority, without a renderer or optional weather.
///
/// # Errors
/// Returns setup or seeding failure.
#[doc(hidden)]
pub fn exit_authority() -> Result<Simulation, crate::simulation::SimError> {
    exit_simulation(
        None,
        #[cfg(feature = "proving")]
        crate::SunProofGeometry::Off,
    )
}

/// The last `PEER_COUNT` slots are owned by, and registered to, the peers.
pub(crate) fn peer_ownership(
    entity_count: usize,
    index: usize,
) -> Result<Option<Ownership>, String> {
    let peer_number = entity_count - index;
    if peer_number > PEER_COUNT {
        return Ok(None);
    }
    Ok(Some(binding(PeerId(
        u64::try_from(peer_number).map_err(|error| error.to_string())?,
    ))))
}

pub(crate) fn register_peers(sim: &mut Simulation, entity_count: usize) -> Result<(), String> {
    for peer_number in 1..=PEER_COUNT {
        let peer = PeerId(u64::try_from(peer_number).map_err(|error| error.to_string())?);
        let id = StableId(
            u128::try_from(entity_count - peer_number).map_err(|error| error.to_string())?,
        );
        let controlled = sim.handle(id).ok_or("seeded control identity missing")?;
        sim.register_peer(binding(peer), controlled)
            .map_err(|error| format!("register control peer {peer_number}: {error:?}"))?;
    }
    Ok(())
}

#[cfg(feature = "proving")]
fn field_simulation(clouds: Option<crate::simulation::Weather>) -> Result<Simulation, String> {
    let entity_count = crate::field::ENTITY_COUNT;
    #[cfg(not(feature = "proving"))]
    let _ = route_overlay;
    let mut sim = new_simulation(entity_count, clouds.is_some())?;
    for index in 0..entity_count {
        let entity = crate::field::entity(index);
        sim.seed(ComponentEntity {
            id: StableId(index as u128),
            position: Position(entity.position),
            velocity: Velocity(entity.velocity),
            health: 100,
            ownership: peer_ownership(entity_count, index)?,
            visual: Some(entity.material),
        })
        .map_err(|error| format!("seed field entity {index}: {error:?}"))?;
    }
    sim.seed_weather(clouds)
        .map_err(|e| format!("weather seed: {e:?}"))?;
    register_peers(&mut sim, entity_count)?;
    Ok(sim)
}

/// Build a parameterized V1 workload for the game-tick benchmark.
///
/// # Errors
///
/// Returns fixture setup or seeding failure.
pub fn simulation_with_count(entity_count: usize) -> Result<Simulation, String> {
    grid_simulation(entity_count, RouteOverlay::Off, None)
}

fn grid_simulation(
    entity_count: usize,
    route_overlay: RouteOverlay,
    clouds: Option<crate::simulation::Weather>,
) -> Result<Simulation, String> {
    if entity_count < PEER_COUNT || entity_count > u32::MAX as usize {
        return Err("fixture entity count is outside the physical slot range".into());
    }
    #[cfg(not(feature = "proving"))]
    let _ = route_overlay;
    let mut sim = new_simulation(entity_count, clouds.is_some())?;
    let moving_count = entity_count / ENTITY_COUNT * MOVING_COUNT
        + entity_count % ENTITY_COUNT * MOVING_COUNT / ENTITY_COUNT;
    for index in 0..entity_count {
        let x = -0.9 + (index % 100) as f64 * 0.018 + 0.009;
        let y = -0.9 + (index / 100) as f64 * 0.018 + 0.009;
        let reflection_subject = entity_count == ENTITY_COUNT && index == REFLECTION_SUBJECT_SLOT;
        let ownership = peer_ownership(entity_count, index)?;
        let position = if reflection_subject {
            REFLECTION_SUBJECT_POSITION.map(f64::from)
        } else {
            [x, y, 0.5]
        };
        let speed = if index < moving_count { 0.05 } else { 0.0 };
        let visual = if reflection_subject {
            REFLECTION_SUBJECT_MATERIAL
        } else {
            (index % 2) as u64
        };
        #[cfg(feature = "proving")]
        let (position, speed, visual) =
            seed_route_overlay(route_overlay, index, entity_count, position, speed, visual);
        sim.seed(ComponentEntity {
            id: StableId(index as u128),
            position: Position(position),
            velocity: Velocity([speed, 0.0, 0.0]),
            health: 100,
            ownership,
            visual: Some(visual),
        })
        .map_err(|error| format!("seed entity {index}: {error:?}"))?;
    }
    sim.seed_weather(clouds)
        .map_err(|e| format!("weather seed: {e:?}"))?;
    register_peers(&mut sim, entity_count)?;
    Ok(sim)
}

#[cfg(feature = "proving")]
fn seed_route_overlay(
    overlay: RouteOverlay,
    index: usize,
    entity_count: usize,
    position: [f64; 3],
    speed: f64,
    visual: u64,
) -> ([f64; 3], f64, u64) {
    if matches!(overlay, RouteOverlay::Motion | RouteOverlay::Reconstruction)
        && index == MOTION_SUBJECT_SLOT
    {
        return (MOTION_SUBJECT_POSITION.map(f64::from), 3.0, visual);
    }
    if overlay == RouteOverlay::Off || entity_count != ENTITY_COUNT {
        return (position, speed, visual);
    }
    if overlay == RouteOverlay::NightLights
        && let Some(lamp) = index.checked_sub(NIGHT_LAMP_FIRST_SLOT)
        && let Some((position, _)) = NIGHT_LAMPS.get(lamp)
    {
        return (
            position.map(f64::from),
            speed,
            FIRST_LAMP_MATERIAL + lamp as u64,
        );
    }
    let position = route_overlay_position(index).map_or(position, |point| point.map(f64::from));
    (position, speed, visual)
}

#[cfg(feature = "proving")]
pub(crate) fn reconstruction_spawn(
    sim: &Simulation,
) -> Result<Vec<crate::simulation::Command>, String> {
    let old = sim
        .handle(StableId(MOTION_SUBJECT_SLOT as u128))
        .ok_or("M3 moving prop missing")?;
    Ok(vec![
        crate::simulation::Command::Despawn(old),
        crate::simulation::Command::Spawn(ComponentEntity {
            id: StableId(20_000),
            position: Position([-0.5, 240.6, -5.0]),
            velocity: Velocity([3.0, 0.0, 0.0]),
            health: 100,
            ownership: None,
            visual: Some(1),
        }),
    ])
}

pub(crate) fn extract(extractor: &mut RenderExtractor, snapshot: &PublishedPage) -> ExtractReport {
    extract_rows::<false>(extractor, snapshot)
}

#[cfg(feature = "draw-probe")]
pub(crate) fn extract_without_mirror(
    extractor: &mut RenderExtractor,
    snapshot: &PublishedPage,
) -> ExtractReport {
    extract_rows::<true>(extractor, snapshot)
}

fn extract_rows<const OMIT_MIRROR: bool>(
    extractor: &mut RenderExtractor,
    snapshot: &PublishedPage,
) -> ExtractReport {
    let source = SourceTick {
        epoch: snapshot.id().epoch.0,
        tick: snapshot.id().tick,
        timeline: snapshot.timeline(),
    };
    let source_endpoint = snapshot.source_endpoint().map(|(id, timeline)| SourceTick {
        epoch: id.epoch.0,
        tick: id.tick,
        timeline,
    });
    extractor.extract_adaptive(
        source,
        source_endpoint,
        [0.0; 3],
        |sink| {
            snapshot.visit(|handle, id, position, visual| {
                #[cfg(feature = "draw-probe")]
                if OMIT_MIRROR && handle.slot as usize == ROUTE_OVERLAY_MIRRORED_SLOT {
                    return;
                }
                if let Some(visual) = visual {
                    sink.push(handle.slot, handle.generation, id.0, position.0, visual);
                }
            });
        },
        |sink| {
            let dirty = snapshot.dirty();
            let lists = [dirty.position(), dirty.visual(), dirty.structural()];
            let mut next_index = [0; 3];
            while let Some(slot) = (0..lists.len())
                .filter_map(|index| lists[index].get(next_index[index]).copied())
                .min()
            {
                for (index, list) in lists.iter().enumerate() {
                    while list.get(next_index[index]) == Some(&slot) {
                        next_index[index] += 1;
                    }
                }
                #[cfg(feature = "draw-probe")]
                if OMIT_MIRROR && slot as usize == ROUTE_OVERLAY_MIRRORED_SLOT {
                    sink.remove(slot);
                    continue;
                }
                if let Some(handle) = snapshot.handle(slot)
                    && let (Some(id), Some(position), Some(visual)) = (
                        snapshot.stable_id(slot),
                        snapshot.position(handle),
                        snapshot.visual(handle),
                    )
                {
                    sink.set(slot, handle.generation, id.0, position.0, visual);
                } else {
                    sink.remove(slot);
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use thrum_core::{PeerId, StableId, sim::InputFrameError};
    use thrum_render::{
        extract::{RenderExtractor, SourceTick},
        synthetic::SyntheticScene,
    };

    use super::{
        ENTITY_COUNT, PEER_COUNT, control_frame, extract, simulation, simulation_with_count,
    };
    use crate::simulation::{Command, ComponentEntity, Position, Velocity};

    #[test]
    fn published_deltas_match_full_visual_extraction_through_churn_and_skips() {
        let mut sim = simulation_with_count(100).expect("small visual game");
        let mut sparse = RenderExtractor::new(100, 100);
        let mut full = RenderExtractor::new(100, 100);
        let mut churn_id = StableId(1);
        for step in 0..20 {
            let commands = if step % 4 == 3 {
                let old = sim.handle(churn_id).expect("churn target");
                churn_id = StableId(100 + step);
                vec![
                    Command::Despawn(old),
                    Command::Spawn(ComponentEntity {
                        id: churn_id,
                        position: Position([0.25, 0.0, 0.5]),
                        velocity: Velocity::default(),
                        health: 100,
                        ownership: None,
                        visual: Some(1),
                    }),
                ]
            } else if step == 5 {
                vec![Command::SetVelocity(
                    sim.handle(StableId(0)).expect("mover"),
                    Velocity::default(),
                )]
            } else if step == 12 {
                vec![Command::SetPosition(
                    sim.handle(StableId(2)).expect("static"),
                    Position([0.6, 0.1, 0.5]),
                )]
            } else {
                Vec::new()
            };
            sim.step(&commands).expect("committed tick");
            if step == 10 {
                continue;
            }
            let page = sim.published_page().expect("published endpoint");
            let sparse_report = extract(&mut sparse, &page);
            let source = SourceTick {
                epoch: page.id().epoch.0,
                tick: page.id().tick,
                timeline: page.timeline(),
            };
            let full_report = full.extract(source, [0.0; 3], |sink| {
                page.visit(|handle, id, position, visual| {
                    if let Some(visual) = visual {
                        sink.push(handle.slot, handle.generation, id.0, position.0, visual);
                    }
                });
            });
            assert_eq!(sparse_report, full_report, "tick {}", page.id().tick);
            let actual = sparse.frame();
            let expected = full.frame();
            assert_eq!(actual.len(), expected.len());
            for slot in 0..100_u32 {
                let actual_row = actual.slots().iter().position(|value| *value == slot);
                let expected_row = expected.slots().iter().position(|value| *value == slot);
                assert_eq!(actual_row.is_some(), expected_row.is_some(), "slot {slot}");
                if let (Some(actual_row), Some(expected_row)) = (actual_row, expected_row) {
                    assert_eq!(actual.ids()[actual_row], expected.ids()[expected_row]);
                    assert_eq!(
                        actual.current()[actual_row],
                        expected.current()[expected_row]
                    );
                    assert_eq!(
                        actual.previous()[actual_row],
                        expected.previous()[expected_row]
                    );
                    assert_eq!(
                        actual.history_valid()[actual_row],
                        expected.history_valid()[expected_row]
                    );
                    assert_eq!(
                        actual.visuals()[actual_row],
                        expected.visuals()[expected_row]
                    );
                    assert_eq!(
                        actual.generation_at_slot(slot as usize),
                        expected.generation_at_slot(slot as usize)
                    );
                }
            }
        }
    }

    #[test]
    fn skipped_replay_baseline_invalidates_render_pose_history() {
        let mut sim = simulation_with_count(4).expect("small game");
        let mut extractor = RenderExtractor::new(4, 4);
        sim.step(&[]).expect("tick one");
        let saved = sim.capture();
        sim.step(&[]).expect("old tick two");
        extract(&mut extractor, &sim.published_page().expect("old page"));
        sim.restore(&saved).expect("restore tick one");
        let moved = sim.handle(StableId(0)).expect("entity");
        sim.step(&[Command::SetPosition(moved, Position([1.0, 0.0, 0.5]))])
            .expect("alternate tick two");
        sim.step(&[]).expect("alternate tick three");
        let report = extract(
            &mut extractor,
            &sim.published_page().expect("replayed page"),
        );
        assert_eq!(report.history_reused, 0);
        assert!(!extractor.frame().history_valid().iter().any(|valid| *valid));
    }

    #[test]
    fn physical_slot_is_used_instead_of_stable_identity_as_gpu_slot() {
        let ids = [StableId(u128::from(u32::MAX) + 8), StableId(7)];
        let mut scene = SyntheticScene::grid(2).expect("two synthetic instances");
        let mut extractor = RenderExtractor::new(2, 2);
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 1,
                timeline: 0,
            },
            [0.0; 3],
            |sink| {
                assert!(sink.push(1, 1, 7, [0.25, 0.0, 0.0], 0));
                assert!(sink.push(0, 1, ids[0].0, [0.75, 0.0, 0.0], 1));
            },
        );
        let mut changed = Vec::new();
        let report = scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(report.dropped_invalid, 0);
        assert_eq!(changed, [0, 1]);
        assert_eq!(scene.instances[0].current[3][0], 0.75);
        assert_eq!(scene.instances[1].current[3][0], 0.25);
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 2,
                timeline: 0,
            },
            [0.0; 3],
            |sink| {
                assert!(sink.push(0, 1, ids[0].0, [0.8, 0.0, 0.0], 1));
            },
        );
        // Worker result for tick two is discarded before reaching the scene.
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 3,
                timeline: 0,
            },
            [0.0; 3],
            |sink| {
                assert!(sink.push(0, 1, ids[0].0, [0.9, 0.0, 0.0], 1));
            },
        );
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(scene.instances[1].generation(), 0, "retired slot is hidden");
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 4,
                timeline: 0,
            },
            [0.0; 3],
            |sink| {
                assert!(sink.push(1, 2, 11, [0.3, 0.0, 0.0], 0));
            },
        );
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(
            scene.instances[1].generation(),
            2,
            "reused slot has a new GPU history token"
        );
    }

    #[test]
    fn reused_slot_retags_gpu_history_even_when_pose_is_unchanged() {
        let mut scene = SyntheticScene::grid(1).expect("one GPU slot");
        let mut extractor = RenderExtractor::new(1, 1);
        let mut changed = Vec::new();
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 1,
                timeline: 0,
            },
            [0.0; 3],
            |sink| assert!(sink.push(0, u64::from(u32::MAX), 7, [0.0; 3], 0)),
        );
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(scene.instances[0].generation(), u32::MAX);
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 2,
                timeline: 0,
            },
            [0.0; 3],
            |sink| assert!(sink.push(0, u64::from(u32::MAX) + 1, 8, [0.0; 3], 0)),
        );
        assert!(!extractor.frame().history_valid()[0]);
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(changed, [0]);
        assert_eq!(scene.instances[0].generation(), 1);
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 3,
                timeline: 0,
            },
            [0.0; 3],
            |sink| assert!(sink.push(0, u64::from(u32::MAX) + 2, 9, [0.0; 3], 0)),
        );
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(changed, [0], "next wrapped generation must retag the slot");
        assert_eq!(scene.instances[0].generation(), 2);
    }

    #[test]
    fn repeated_display_samples_keep_simulation_endpoints_without_extra_upload() {
        let mut scene = SyntheticScene::grid(2).expect("scene");
        let mut extractor = RenderExtractor::new(2, 2);
        let mut changed = Vec::new();
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 4,
                timeline: 0,
            },
            [0.0; 3],
            |sink| assert!(sink.push(0, 1, 1, [0.0, 0.0, 0.0], 0)),
        );
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 5,
                timeline: 0,
            },
            [0.0; 3],
            |sink| assert!(sink.push(0, 1, 1, [1.0, 0.0, 0.0], 0)),
        );
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(scene.instances[0].current[3][0], 1.0);
        assert_eq!(scene.instances[0].previous[3][0], 0.0);
        assert_eq!(changed, [0, 1]);
        extractor.extract(
            SourceTick {
                epoch: 1,
                tick: 5,
                timeline: 0,
            },
            [0.0; 3],
            |sink| assert!(sink.push(0, 1, 1, [1.0, 0.0, 0.0], 0)),
        );
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(scene.instances[0].current[3][0], 1.0);
        assert_eq!(changed, [0_u32; 0]);
    }

    #[test]
    fn four_peers_share_one_tick_authority_and_keep_independent_held_controls() {
        let mut sim =
            simulation(super::GameContent::Grid, super::RouteOverlay::Off).expect("10k fixture");
        let axes = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
        ];
        let initial = std::array::from_fn::<_, PEER_COUNT, _>(|index| {
            let number = index + 1;
            let id = StableId(u128::try_from(ENTITY_COUNT - number).expect("fixture ID"));
            let handle = sim.handle(id).expect("registered actor");
            sim.get(handle).expect("owned entity").position.0
        });
        assert_eq!(
            sim.admit_frame(control_frame(PeerId(4), [2.0, 0.0, 0.0], 1, 1)),
            Err(InputFrameError::InvalidAxis)
        );
        for (index, axis) in axes.into_iter().enumerate() {
            sim.admit_frame(control_frame(
                PeerId(u64::try_from(index + 1).expect("four peers")),
                axis,
                1,
                1,
            ))
            .expect("independent accepted frame");
        }
        assert_eq!(
            sim.admit_frame(control_frame(PeerId(1), [0.0; 3], 1, 2)),
            Err(InputFrameError::PendingFrame)
        );
        assert_eq!(sim.step(&[]).expect("one committed tick").tick, 1);
        for (index, axis) in axes.into_iter().enumerate() {
            let id = StableId(u128::try_from(ENTITY_COUNT - index - 1).expect("fixture ID"));
            let handle = sim.handle(id).expect("same actor");
            let current = sim.get(handle).expect("committed entity").position.0;
            for dimension in 0..3 {
                assert!(
                    (current[dimension]
                        - initial[index][dimension]
                        - f64::from(axis[dimension]) * 0.1)
                        .abs()
                        < 1e-9
                );
            }
        }
        assert_eq!(
            sim.admit_frame(control_frame(PeerId(1), [0.0; 3], 2, 1)),
            Err(InputFrameError::StaleSequence)
        );
        sim.admit_frame(control_frame(PeerId(1), [0.0; 3], 2, 2))
            .expect("release first actor");
        sim.step(&[]).expect("held second tick");
        let first = sim
            .get(
                sim.handle(StableId((ENTITY_COUNT - 1) as u128))
                    .expect("first actor"),
            )
            .expect("first state")
            .position
            .0;
        assert!((first[0] - initial[0][0] - 0.1).abs() < 1e-9);
        let second = sim
            .get(
                sim.handle(StableId((ENTITY_COUNT - 2) as u128))
                    .expect("second actor"),
            )
            .expect("second state")
            .position
            .0;
        assert!((second[1] - initial[1][1] - 0.2).abs() < 1e-9);
    }

    #[test]
    #[cfg(feature = "proving")]
    fn motion_witness_moves_in_the_real_world_and_leaves_the_old_proof_alone() {
        let proof = simulation(super::GameContent::Grid, super::RouteOverlay::Proof)
            .expect("existing proof");
        let mut motion =
            simulation(super::GameContent::Grid, super::RouteOverlay::Motion).expect("M1 proof");
        for index in 0..ENTITY_COUNT {
            let id = StableId(index as u128);
            let before = proof
                .get(proof.handle(id).expect("proof entity"))
                .expect("proof state");
            let after = motion
                .get(motion.handle(id).expect("motion entity"))
                .expect("motion state");
            if index == super::MOTION_SUBJECT_SLOT {
                assert_eq!(
                    after.position.0,
                    super::MOTION_SUBJECT_POSITION.map(f64::from)
                );
                assert_eq!(after.velocity.0, [3.0, 0.0, 0.0]);
            } else {
                assert_eq!(
                    format!("{before:?}"),
                    format!("{after:?}"),
                    "unrelated slot {index}"
                );
            }
        }
        for _ in 0..180 {
            motion.step(&[]).expect("ordinary fixed world tick");
        }
        let id = StableId(super::MOTION_SUBJECT_SLOT as u128);
        let subject = motion
            .get(motion.handle(id).expect("moving subject"))
            .expect("state");
        assert!(
            (subject.position.0[0] - 3.0).abs() < 1e-9,
            "subject reaches the visible valley at route origin"
        );
        assert_eq!(
            &subject.position.0[1..],
            &super::MOTION_SUBJECT_POSITION[1..]
                .iter()
                .map(|v| f64::from(*v))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    #[cfg(feature = "proving")]
    fn route_overlay_reseeds_only_its_slots_and_off_matches_the_fixture() {
        let fixture = simulation_with_count(ENTITY_COUNT).expect("fixture");
        let off =
            simulation(super::GameContent::Grid, super::RouteOverlay::Off).expect("overlay off");
        let on =
            simulation(super::GameContent::Grid, super::RouteOverlay::Proof).expect("overlay on");
        for index in 0..ENTITY_COUNT {
            let id = StableId(index as u128);
            let view = |sim: &crate::simulation::Simulation| {
                format!(
                    "{:?}",
                    sim.get(sim.handle(id).expect("seeded")).expect("view")
                )
            };
            assert_eq!(
                view(&fixture),
                view(&off),
                "slot {index} with the overlay off"
            );
            match super::route_overlay_position(index) {
                None => assert_eq!(view(&off), view(&on), "slot {index} outside the overlay"),
                Some(position) => {
                    let seeded = on.get(on.handle(id).expect("seeded")).expect("view");
                    assert_eq!(seeded.position.0, position.map(f64::from));
                    assert!((super::MOVING_COUNT..ENTITY_COUNT - PEER_COUNT).contains(&index));
                    assert!(
                        ![super::NEUTRAL_SUBJECT_SLOT, super::REFLECTION_SUBJECT_SLOT]
                            .contains(&index)
                    );
                }
            }
        }
        #[cfg(feature = "proving")]
        assert!(simulation(super::GameContent::Field, super::RouteOverlay::Proof).is_err());
    }
}

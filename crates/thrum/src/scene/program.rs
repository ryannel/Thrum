use std::{
    any::TypeId,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex},
};

use thrum_core::sim::{
    Access, AccessKey, AccessMode, ComponentKey, ComponentRegistry, EditWriter, Executor,
    GameRuntime, RegisteredSystem, Stage, StructuralPermit, SystemId, SystemSpec, WorldRead,
    WorldTxn,
};

use crate::{
    Error, Result, Tick, TickNumber, Transform2d, Transform3d,
    entity::{Changes, contains_entities},
    prefab::{Catalog, Origin},
    rule::{
        Invocation, ReadContextParts, Rule, RuleNames, RuleOrigin,
        access::{Bindings, Column, Signature},
        params::Context,
    },
    runtime::{Authority, Candidate, Operation, SceneValue, State, Transition, despawn_all},
    time::PhaseTicks,
};

use super::{Definition, Duration, Expiry, Landing, Names, SpawnCallback};

#[cfg(feature = "multiplayer")]
mod prediction;
#[cfg(feature = "dev")]
pub(crate) mod trace;
#[cfg(feature = "multiplayer")]
pub(crate) use prediction::ControllerRules;

const STRUCTURE: u64 = 1;

pub(crate) struct Program {
    names: Arc<Names>,
    slots: Vec<Slot>,
    scenes: Vec<ScenePlan>,
    pub(crate) columns: Vec<Column>,
    pub(crate) rule_names: RuleNames,
    rate: u32,
    pub(crate) prefabs: Arc<Catalog>,
    pub(crate) content: Arc<crate::content::Catalog>,
    pub(crate) staging: Arc<Mutex<crate::prefab::staging::Staging>>,
    pub(crate) save_decoders: Vec<crate::game::save::Decoder>,
    #[cfg(feature = "multiplayer")]
    pub(crate) continue_scene: Option<crate::game::multiplayer::lobby::Selector>,
    #[cfg(feature = "multiplayer")]
    pub(crate) lobby_setup: Option<crate::game::multiplayer::lobby::SetupWire>,
    #[cfg(feature = "multiplayer")]
    pub(crate) profiles: Vec<crate::game::save::profile::Spec>,
    pub(crate) image_readers: crate::runtime::image::ValueReaders,
    pub(crate) command_readers: Vec<crate::input::command::CommandReader>,
    pub(crate) input: crate::input::frame::Maps,
    pub(crate) library_set: usize,
}

struct ScenePlan {
    space_cell: Option<crate::CellSize>,
    /// A rule reads colliders in space or edits a 3D level.
    space3d: bool,
    floor: crate::level3d::Floor,
    tiles: Arc<crate::Tileset>,
    level_limit: usize,
    label: &'static str,
    resources: Vec<crate::runtime::ValueRef>,
    first_phase: Option<usize>,
    signatures: Vec<(&'static str, Signature)>,
    controls: Vec<(Option<usize>, &'static str, Signature)>,
    away: crate::Away,
    accepts: Vec<TypeId>,
    deals: Arc<[(&'static str, TypeId)]>,
    paused_command_readers: Vec<(Option<usize>, TypeId)>,
    /// Every kind of command that some rule of the scene reads.
    commands: Vec<TypeId>,
    /// Whether the scene names the 2D step and the 3D one.
    steps: [bool; 2],
}

struct Slot {
    step: Arc<Mutex<Step>>,
    columns: Vec<(Column, AccessMode)>,
    bindings: Bindings,
    permit: Option<StructuralPermit>,
    scratch: Mutex<Changes>,
}

#[derive(Clone, Copy)]
enum SpawnAt {
    AfterAdmission,
    Tick,
    Expiry(usize),
    Exit(Option<usize>),
    SceneEntry,
    PhaseEntry(usize),
}

enum Step {
    Manual,
    Main(usize, Option<usize>, Rule),
    Spawn(usize, usize, SpawnAt, Arc<SpawnCallback>),
    Expire(usize, usize, Option<usize>),
    ExpiryRule(usize, usize, Rule),
    Choose,
    Exit(usize, Option<usize>, Rule),
    Install,
    EnterScene(usize, Rule),
    SelectPhase,
    EnterPhase(usize, usize, Rule),
    Length(usize, usize, Duration),
    Deal(usize, crate::__derive::Deal),
    FinishRules,
}

impl Step {
    #[cfg(feature = "dev")]
    fn profile_rule(&self) -> Option<(usize, Option<usize>, &Rule)> {
        let (scene, phase, rule) = match self {
            Self::Main(scene, phase, rule) | Self::Exit(scene, phase, rule) => {
                (*scene, *phase, rule)
            }
            Self::EnterScene(scene, rule) => (*scene, None, rule),
            Self::EnterPhase(scene, phase, rule) | Self::ExpiryRule(scene, phase, rule) => {
                (*scene, Some(*phase), rule)
            }
            _ => return None,
        };
        Some((scene, phase, rule))
    }

    fn signatures(&self) -> impl Iterator<Item = (&'static str, &Signature)> {
        let (rule, duration) = match self {
            Self::Main(_, _, rule)
            | Self::ExpiryRule(_, _, rule)
            | Self::Exit(_, _, rule)
            | Self::EnterScene(_, rule)
            | Self::EnterPhase(_, _, rule) => (Some(rule), None),
            Self::Length(_, _, Duration::Read(read)) => (None, Some((read.name, &read.signature))),
            Self::Deal(_, deal) => (None, Some((deal.0.name, &deal.0.signature))),
            Self::Spawn(_, _, _, spawn) => (None, Some((spawn.name, &spawn.signature))),
            _ => (None, None),
        };
        let base = rule.map(|rule| (rule.invoke.name, &rule.invoke.signature));
        let conditions = rule.into_iter().flat_map(|rule| {
            rule.conditions
                .iter()
                .map(|condition| (condition.name, &condition.signature))
        });
        base.into_iter().chain(conditions).chain(duration)
    }

    fn register_names(
        &self,
        names: &mut RuleNames,
        origin: RuleOrigin,
        module: Option<crate::RulesModule>,
    ) -> Result {
        let (route, rule) = match self {
            Self::Main(_, _, rule) if rule.control => ("control", rule),
            Self::Main(_, _, rule) => ("rule", rule),
            Self::ExpiryRule(_, _, rule) => ("then_run", rule),
            Self::Exit(_, _, rule) => ("on_exit", rule),
            Self::EnterScene(_, rule) | Self::EnterPhase(_, _, rule) => ("on_enter", rule),
            Self::Length(_, _, Duration::Read(read)) => {
                read.signature.validate_route(read.name, "lasts")?;
                if let Some(module) = module {
                    read.check_module(module, "lasts")?;
                }
                return names.register(read, origin);
            }
            Self::Deal(_, deal) => {
                let read = &deal.0;
                read.signature.validate_route(read.name, "deals")?;
                if let Some(module) = module {
                    read.check_module(module, "scene.deals")?;
                }
                return names.register(read, origin);
            }
            Self::Spawn(_, _, _, spawn) => return spawn.register(names, origin, module),
            _ => return Ok(()),
        };
        rule.invoke
            .signature
            .validate_route(rule.invoke.name, route)?;
        if let Some(module) = module {
            rule.invoke.check_module(module, route)?;
        }
        names.register(&rule.invoke, origin)?;
        for condition in &rule.conditions {
            condition.register(names, origin, module)?;
        }
        Ok(())
    }

    fn scene(&self) -> Option<usize> {
        match self {
            Self::Main(scene, ..)
            | Self::Spawn(scene, ..)
            | Self::Expire(scene, ..)
            | Self::ExpiryRule(scene, ..)
            | Self::Exit(scene, ..)
            | Self::EnterScene(scene, ..)
            | Self::EnterPhase(scene, ..)
            | Self::Length(scene, ..)
            | Self::Deal(scene, ..) => Some(*scene),
            _ => None,
        }
    }
}

impl Rule {
    fn active(&self, names: &Names, state: &State, elapsed: u64, rate: u32) -> bool {
        (self.phases.is_empty()
            || self.allows_phase(
                state
                    .phase
                    .map(|index| names.0[state.scene].phase_values[index].any()),
            ))
            && self.cadence.is_none_or(|interval| {
                elapsed != 0 && elapsed.is_multiple_of(interval.ticks(rate).max(1))
            })
    }
}

impl Program {
    fn register_scene_columns(
        names: &Names,
        scenes: &mut [ScenePlan],
        main: &[Step],
        columns: &mut Vec<Column>,
        global: &[TypeId],
    ) -> Result {
        for step in main {
            if let Some(scene) = step.scene() {
                let mut providers = global.to_vec();
                providers.extend(scenes[scene].resources.iter().map(|value| value.id()));
                for (name, signature) in step.signatures() {
                    signature.validate(name, &providers, Some(&names.0[scene]))?;
                    let readers = signature.1.iter().map(|reader| reader.kind);
                    scenes[scene].commands.extend(readers);
                    let steps = &mut scenes[scene].steps;
                    steps[0] |= name == crate::physics::STEP_NAME;
                    steps[1] |= name == crate::physics::STEP3D_NAME;
                    if signature.reads_space() {
                        scenes[scene].space_cell.get_or_insert_default();
                    }
                    scenes[scene].space3d |= signature.uses_space3d();
                    for (column, _) in signature.columns() {
                        if !columns.iter().any(|known| known.key == column.key) {
                            columns.push(column);
                        }
                    }
                    if signature.checks_entity_overlap() {
                        scenes[scene].signatures.push((name, signature.clone()));
                    }
                }
            }
        }
        Ok(())
    }

    fn schedule_players(
        scene: usize,
        label: &str,
        spawn: Option<&Arc<SpawnCallback>>,
        rules: Vec<(Option<usize>, Rule)>,
        main: &mut Vec<Step>,
    ) -> Result<Vec<(Option<usize>, &'static str, Signature)>> {
        main.extend(Self::spawn_steps(scene, spawn, SpawnAt::AfterAdmission));
        let mut controls: Vec<(Option<usize>, &'static str, Signature)> = Vec::new();
        for (phase, rule) in rules {
            if rule.control {
                if let Some((_, earlier, _)) = controls
                    .iter()
                    .find(|(other, _, _)| other.is_none() || phase.is_none() || *other == phase)
                {
                    return Err(Error::refused(
                        "T0239",
                        label,
                        format!(
                            "control lines {earlier} and {} can run in the same phase",
                            rule.invoke.name
                        ),
                        "Make one function of them, or move one to scene.rules and read its Inputs there. Control lines for different phases take during(..).",
                    ));
                }
                controls.push((phase, rule.invoke.name, rule.invoke.signature.clone()));
            }
            let changes_players = crate::player::mutates_roster(&rule.invoke.signature);
            main.push(Step::Main(scene, phase, rule));
            if changes_players {
                main.extend(Self::spawn_steps(scene, spawn, SpawnAt::Tick));
            }
        }
        Ok(controls)
    }

    fn spawn_steps(
        scene: usize,
        spawn: Option<&Arc<SpawnCallback>>,
        at: SpawnAt,
    ) -> impl Iterator<Item = Step> + '_ {
        spawn.into_iter().flat_map(move |spawn| {
            (0..crate::player::SEAT_COUNT)
                .map(move |seat| Step::Spawn(scene, seat, at, Arc::clone(spawn)))
        })
    }

    fn schedule_landing_rules(
        steps: &mut Vec<Step>,
        rules: impl IntoIterator<Item = Rule>,
        step: impl Fn(Rule) -> Step,
        scene: usize,
        spawn: Option<&Arc<SpawnCallback>>,
        at: SpawnAt,
    ) {
        for rule in rules {
            let changes_players = crate::player::mutates_roster(&rule.invoke.signature);
            steps.push(step(rule));
            if changes_players {
                steps.extend(Self::spawn_steps(scene, spawn, at));
            }
        }
    }

    fn register_deals(
        scene: usize,
        label: &'static str,
        declared: Vec<crate::__derive::Deal>,
        deal_identities: &mut std::collections::HashMap<&'static str, (TypeId, &'static str)>,
        deals: &mut Vec<Step>,
    ) -> Result<Arc<[(&'static str, TypeId)]>> {
        let mut deal_names = Vec::new();
        for deal in declared {
            let name = deal.0.name;
            let identity = deal.0.identity.id().ok_or_else(|| {
                Error::refused(
                    "T0207",
                    name,
                    "scene.deals cannot name a closure or function pointer",
                    "Write a named function and pass the name directly to scene.deals.",
                )
            })?;
            if let Some(&(first, scene_name)) = deal_identities.get(name)
                && first != identity
            {
                return Err(Error::refused(
                    "T0206",
                    name,
                    format!(
                        "two different functions have this full path in scene.deals: {scene_name} and {label}"
                    ),
                    "Give one of the functions another name.",
                ));
            }
            deal_identities.insert(name, (identity, label));
            if !deal_names.contains(&(name, identity)) {
                deal_names.push((name, identity));
                deals.push(Step::Deal(scene, deal));
            }
        }
        Ok(deal_names.into())
    }

    fn validate_command_budgets(main: &[Step]) -> Result {
        for (rule, signature) in main.iter().flat_map(Step::signatures) {
            for &crate::input::command::CommandReader {
                name,
                max_bytes: size,
                ..
            } in &signature.1
            {
                let limit = crate::input::frame::ACTION_BYTES;
                if size > limit {
                    return Err(Error::refused(
                        "T0231",
                        rule,
                        format!(
                            "command {name} has encoded size {size} bytes, above the {limit}-byte limit"
                        ),
                        "Use smaller or more tightly bounded fields in the command.",
                    ));
                }
            }
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "assemble the scene, phase, admission and landing steps in schedule order"
    )]
    pub(crate) fn compile(
        names: Names,
        definitions: Vec<Definition>,
        mut columns: Vec<Column>,
        global: &[TypeId],
        rate: u32,
        prefabs: Catalog,
        content: Arc<crate::content::Catalog>,
        capacity: usize,
        rules_module: Option<crate::RulesModule>,
        library_set: usize,
    ) -> Result<(Self, ComponentRegistry, Vec<RegisteredSystem<Authority>>)> {
        let mut scenes = Vec::new();
        let mut main = vec![Step::Manual];
        let mut expiries = Vec::new();
        let mut exits = Vec::new();
        let mut enters = Vec::new();
        let mut phases = Vec::new();
        let mut deals = Vec::new();
        let mut deal_identities = std::collections::HashMap::new();
        for (scene, definition) in definitions.into_iter().enumerate() {
            let level_limit = definition.level_limit();
            for value in definition
                .resources
                .iter()
                .chain(&names.0[scene].phase_values)
            {
                crate::runtime::check_value(value.as_ref())?;
            }
            let mut phase_exits = Vec::new();
            let (spawn_after_enter, player_spawn) = definition
                .player_spawn
                .as_ref()
                .map_or((0, None), |(position, spawn)| (*position, Some(spawn)));
            let mut entry = definition.enter.into_iter();
            enters.extend(
                entry
                    .by_ref()
                    .take(spawn_after_enter)
                    .map(|rule| Step::EnterScene(scene, rule)),
            );
            enters.extend(Self::spawn_steps(scene, player_spawn, SpawnAt::SceneEntry));
            Self::schedule_landing_rules(
                &mut enters,
                entry,
                |rule| Step::EnterScene(scene, rule),
                scene,
                player_spawn,
                SpawnAt::SceneEntry,
            );
            let paused_command_readers = definition
                .main
                .iter()
                .filter(|(_, rule)| rule.even_when_paused)
                .flat_map(|(phase, rule)| {
                    rule.invoke
                        .signature
                        .1
                        .iter()
                        .map(|reader| (*phase, reader.kind))
                })
                .collect();
            let controls = Self::schedule_players(
                scene,
                definition.label,
                player_spawn,
                definition.main,
                &mut main,
            )?;
            for (phase, definition) in definition.phases.into_iter().enumerate() {
                let next = match &definition.expiry {
                    Some(Expiry::Phase(next)) => Some(*next),
                    _ => None,
                };
                if definition.duration.is_some() {
                    expiries.push(Step::Expire(scene, phase, next));
                }
                if let Some(Expiry::Run(rules)) = definition.expiry {
                    Self::schedule_landing_rules(
                        &mut expiries,
                        rules,
                        |rule| Step::ExpiryRule(scene, phase, rule),
                        scene,
                        player_spawn,
                        SpawnAt::Expiry(phase),
                    );
                }
                Self::schedule_landing_rules(
                    &mut phase_exits,
                    definition.exit,
                    |rule| Step::Exit(scene, Some(phase), rule),
                    scene,
                    player_spawn,
                    SpawnAt::Exit(Some(phase)),
                );
                if let Some(length) = definition.duration {
                    phases.push(Step::Length(scene, phase, length));
                }
                Self::schedule_landing_rules(
                    &mut phases,
                    definition.enter,
                    |rule| Step::EnterPhase(scene, phase, rule),
                    scene,
                    player_spawn,
                    SpawnAt::PhaseEntry(phase),
                );
            }
            exits.extend(phase_exits);
            Self::schedule_landing_rules(
                &mut exits,
                definition.exit,
                |rule| Step::Exit(scene, None, rule),
                scene,
                player_spawn,
                SpawnAt::Exit(None),
            );
            let space_cell = definition.space_cell;
            if let Some(cell) = space_cell {
                thrum_sim2d::CircleIndex::new(cell.0.0)
                    .map_err(|error| Error::invalid("Space2d cell size", error.to_string()))?;
            }
            let deal_names = Self::register_deals(
                scene,
                definition.label,
                definition.deals,
                &mut deal_identities,
                &mut deals,
            )?;
            scenes.push(ScenePlan {
                space_cell,
                space3d: false,
                floor: crate::level3d::Floor::of(definition.ground.as_ref())?,
                tiles: definition.tiles,
                level_limit,
                label: definition.label,
                resources: definition.resources,
                first_phase: definition.first_phase,
                signatures: Vec::new(),
                commands: Vec::new(),
                steps: [false; 2],
                controls,
                away: definition.away,
                accepts: definition.accepts.into_keys().collect(),
                deals: deal_names,
                paused_command_readers,
            });
        }
        main.extend(expiries);
        main.push(Step::Choose);
        main.extend(exits);
        main.push(Step::Install);
        main.extend(enters);
        main.push(Step::SelectPhase);
        main.extend(phases);
        // Release unread holds after the last reader, before the next
        // visible hand is dealt from the resulting front of each queue.
        main.push(Step::FinishRules);
        main.extend(deals);

        Self::register_scene_columns(&names, &mut scenes, &main, &mut columns, global)?;
        let mut glyph_maps = Vec::new();
        for (index, scene) in scenes.iter_mut().enumerate() {
            let mut providers = global.to_vec();
            providers.extend(scene.resources.iter().map(|value| value.id()));
            for callback in scene.tiles.callbacks() {
                let callback = callback.invoke.lock().expect("glyph callback");
                let signature = &callback.signature;
                signature.validate(callback.name, &providers, Some(&names.0[index]))?;
                glyph_maps.extend(signature.action_maps());
                if signature.reads_space() {
                    scene.space_cell.get_or_insert_default();
                }
                scene.space3d |= signature.uses_space3d();
                for (column, _) in signature.columns() {
                    if !columns.iter().any(|known| known.key == column.key) {
                        columns.push(column);
                    }
                }
                if signature.checks_entity_overlap() {
                    scene.signatures.push((callback.name, signature.clone()));
                }
            }
        }
        let input = crate::input::frame::Maps::layout(
            main.iter()
                .flat_map(Step::signatures)
                .flat_map(|(_, signature)| signature.action_maps())
                .chain(glyph_maps),
        )?;
        let mut add = |column: Column| {
            if !columns.iter().any(|known| known.key == column.key) {
                columns.push(column);
            }
        };
        // The SDK's own structural columns are available to manual rules.
        add(Column::of::<Transform2d>());
        add(Column::of::<Transform3d>());
        if main.iter().any(|step| {
            matches!(step, Step::Spawn(..))
                || step
                    .signatures()
                    .any(|(_, signature)| crate::player::mutates_roster(signature))
        }) {
            add(Column::of::<crate::Player>());
        }
        if scenes.iter().any(|scene| scene.space_cell.is_some()) {
            add(Column::of::<crate::Collider2d>());
        }
        if scenes.iter().any(|scene| scene.space3d) {
            add(Column::of::<crate::Collider3d>());
        }
        if !prefabs.is_empty() {
            add(Column::of::<Origin>());
        }
        for prefab in prefabs.entries() {
            prefab.columns(&mut add);
            for scene in &scenes {
                for &(name, ref signature) in &scene.signatures {
                    prefab.check_access(name, signature)?;
                }
            }
        }
        let staging = if prefabs.is_empty() {
            crate::prefab::staging::Staging::unused(&columns)
        } else {
            crate::prefab::staging::Staging::new(&columns, capacity)
        };
        let registry = Self::registry_for(&columns, &scenes)?;

        Self::validate_command_budgets(&main)?;
        let mut command_readers = Vec::<crate::input::command::CommandReader>::new();
        for reader in main
            .iter()
            .flat_map(Step::signatures)
            .flat_map(|(_, signature)| &signature.1)
        {
            if !command_readers
                .iter()
                .any(|known| known.name == reader.name)
            {
                command_readers.push(*reader);
            }
        }
        let image_readers = main
            .iter()
            .flat_map(Step::signatures)
            .flat_map(|(_, signature)| &signature.2)
            .map(|&(kind, schema, id, name, decode)| ((kind, schema), (id, name, decode)))
            .collect();
        let (slots, systems, rule_names) =
            Self::bind_schedule(main, &columns, &scenes, rules_module)?;
        Ok((
            Self {
                names: Arc::new(names),
                command_readers,
                image_readers,
                save_decoders: Vec::new(),
                #[cfg(feature = "multiplayer")]
                continue_scene: None,
                #[cfg(feature = "multiplayer")]
                lobby_setup: None,
                #[cfg(feature = "multiplayer")]
                profiles: Vec::new(),
                slots,
                scenes,
                columns,
                rule_names,
                rate,
                prefabs: Arc::new(prefabs),
                content,
                staging: Arc::new(Mutex::new(staging)),
                input,
                library_set,
            },
            registry,
            systems,
        ))
    }

    fn bind_schedule(
        main: Vec<Step>,
        columns: &[Column],
        scenes: &[ScenePlan],
        rules_module: Option<crate::RulesModule>,
    ) -> Result<(Vec<Slot>, Vec<RegisteredSystem<Authority>>, RuleNames)> {
        let mut slots = Vec::new();
        let mut systems = Vec::new();
        let mut rule_names = RuleNames::default();
        for scene in scenes {
            for (index, callback) in scene.tiles.callbacks().enumerate() {
                callback.register(
                    &mut rule_names,
                    RuleOrigin::Scene(
                        scene.label,
                        u32::try_from(index).expect("one glyph per character"),
                    ),
                    rules_module,
                )?;
            }
        }
        for (index, step) in main.into_iter().enumerate() {
            let id = u32::try_from(index).map_err(|_| Error::invalid("scene", "too many rules"))?;
            if let Some(scene) = step.scene() {
                step.register_names(
                    &mut rule_names,
                    RuleOrigin::Scene(scenes[scene].label, id),
                    rules_module,
                )?;
            }
            let writes_structure = matches!(step, Step::Manual | Step::Install)
                || step.signatures().any(|(_, signature)| {
                    contains_entities(signature)
                        || crate::level::edits(signature)
                        || crate::player::mutates_roster(signature)
                });
            let mut accesses = Vec::new();
            if writes_structure {
                accesses.extend(
                    columns
                        .iter()
                        .copied()
                        .map(|column| (column, AccessMode::Write)),
                );
            } else {
                let add_access =
                    |accesses: &mut Vec<(Column, AccessMode)>, column: Column, mode: AccessMode| {
                        if let Some((_, current)) = accesses
                            .iter_mut()
                            .find(|(known, _)| known.key == column.key)
                        {
                            if mode == AccessMode::Write {
                                *current = mode;
                            }
                        } else {
                            accesses.push((column, mode));
                        }
                    };
                for (_, signature) in step.signatures() {
                    for (column, mode) in signature.columns() {
                        add_access(&mut accesses, column, mode);
                    }
                }
                for hooks in crate::physics::bodies(columns) {
                    let [body, collider, at] =
                        [hooks.body, hooks.collider, hooks.transform].map(|column| column());
                    let writes = [body, collider].map(|column| {
                        accesses
                            .iter()
                            .any(|&(c, m)| c.key == column.key && m == AccessMode::Write)
                    });
                    let mut reach = |column: Column, mode| {
                        if columns.iter().any(|known| known.key == column.key) {
                            add_access(&mut accesses, column, mode);
                        }
                    };
                    if writes[0] {
                        reach(collider, AccessMode::Read);
                    }
                    if writes[1] {
                        reach(body, AccessMode::Write);
                    }
                    if writes[0] || writes[1] {
                        reach(at, AccessMode::Read);
                    }
                }
            }
            systems.push(Self::registered_system(id, &accesses, writes_structure));
            slots.push(Slot {
                step: Arc::new(Mutex::new(step)),
                columns: accesses,
                bindings: Bindings::default(),
                permit: None,
                scratch: Mutex::new(Changes::default()),
            });
        }
        Ok((slots, systems, rule_names))
    }

    fn registry_for(columns: &[Column], scenes: &[ScenePlan]) -> Result<ComponentRegistry> {
        let mut registry = ComponentRegistry::default();
        for &column in columns {
            column.register(&mut registry)?;
        }
        if scenes.iter().any(|scene| scene.space_cell.is_some()) {
            // The grid of each layer is corrected by what a tick writes.
            for column in [
                Column::of::<crate::Collider2d>(),
                Column::of::<Transform2d>(),
                Column::of::<Transform3d>(),
            ] {
                registry.follow(column.key);
            }
        }
        Ok(registry)
    }

    fn registered_system(
        id: u32,
        columns: &[(Column, AccessMode)],
        writes_structure: bool,
    ) -> RegisteredSystem<Authority> {
        let mut accesses = Signature::accesses(columns);
        if writes_structure {
            accesses.push(Access {
                key: AccessKey::External(STRUCTURE),
                mode: AccessMode::Write,
            });
        }
        RegisteredSystem::direct(
            SystemSpec {
                id: SystemId(id),
                stage: Stage::Simulate,
                accesses,
                after: id.checked_sub(1).map(SystemId).into_iter().collect(),
            },
            dispatch,
        )
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn match_runtime_parts(
        &self,
    ) -> Result<(ComponentRegistry, Vec<RegisteredSystem<Authority>>)> {
        let registry = Self::registry_for(&self.columns, &self.scenes)?;
        let systems = (0_u32..)
            .zip(&self.slots)
            .map(|(id, slot)| Self::registered_system(id, &slot.columns, slot.permit.is_some()))
            .collect();
        Ok((registry, systems))
    }

    pub(crate) fn bind(&mut self, runtime: &GameRuntime<Authority>) {
        for (index, slot) in (0_u32..).zip(&mut self.slots) {
            let id = SystemId(index);
            slot.bindings = Bindings::new(runtime, id, &slot.columns);
            slot.permit = runtime.structural_permit(id, STRUCTURE).ok();
        }
    }

    pub(crate) fn prepare_manual<O>(&self, invocation: &Invocation<O>, state: &State) -> Result {
        let signature = &invocation.signature;
        let rule = invocation.name;
        signature.validate_route(rule, "game.run")?;
        signature.validate(
            rule,
            &state.resources.types(),
            self.names.0.get(state.scene),
        )?;
        for (column, _) in signature.columns() {
            if !self.columns.iter().any(|known| known.key == column.key) {
                return Err(crate::rule::access::unregistered(rule, column.name));
            }
        }
        Ok(())
    }

    pub(crate) fn image_scene_layout(
        &self,
        scene: usize,
        globals: &crate::runtime::Resources,
    ) -> Option<(
        crate::runtime::Resources,
        Option<crate::CellSize>,
        crate::Away,
    )> {
        let plan = self.scenes.get(scene)?;
        let mut layout = globals.clone();
        layout.remove_scene();
        for resource in &plan.resources {
            layout.install(resource.as_ref(), true);
        }
        Some((layout, plan.space_cell, plan.away))
    }

    /// Whether a scene's rules use 3D space, and its own ground.
    pub(crate) fn space3d(&self, scene: usize) -> (bool, crate::level3d::Floor) {
        (self.scenes[scene].space3d, self.scenes[scene].floor.clone())
    }

    pub(crate) fn level(&self, scene: usize) -> (&Arc<crate::Tileset>, usize) {
        (&self.scenes[scene].tiles, self.scenes[scene].level_limit)
    }

    pub(crate) fn paused_command_reader(
        &self,
        scene: usize,
        phase: Option<usize>,
        kind: TypeId,
    ) -> bool {
        self.scenes[scene]
            .paused_command_readers
            .iter()
            .any(|&(reader_phase, reader_kind)| {
                reader_kind == kind && (reader_phase.is_none() || reader_phase == phase)
            })
    }

    /// Whether a rule of the scene reads commands of this kind, in whatever phase.
    pub(crate) fn reads_command(&self, scene: usize, kind: TypeId) -> bool {
        self.scenes[scene].commands.contains(&kind)
    }

    /// Whether the scene moves its 2D bodies, and its 3D ones.
    pub(crate) fn steps(&self, scene: usize) -> [bool; 2] {
        self.scenes[scene].steps
    }

    pub(crate) fn scene_label(&self, scene: usize) -> &'static str {
        self.scenes.get(scene).map_or("unknown", |plan| plan.label)
    }

    pub(crate) fn scene_plans_count(&self) -> usize {
        self.scenes.len()
    }

    pub(crate) fn scene_resources(&self, scene: usize) -> &[crate::runtime::ValueRef] {
        self.scenes
            .get(scene)
            .map_or(&[], |plan| plan.resources.as_slice())
    }

    pub(crate) fn deals(&self, scene: usize) -> &Arc<[(&'static str, TypeId)]> {
        &self.scenes[scene].deals
    }

    pub(crate) fn names(&self) -> &Names {
        &self.names
    }

    pub(crate) fn bindings(&self) -> &Bindings {
        &self.slots[0].bindings
    }

    /// Whether any scene brings a resource of this type.
    pub(crate) fn scenes_bring(&self, kind: TypeId) -> bool {
        self.scenes
            .iter()
            .flat_map(|scene| &scene.resources)
            .any(|resource| resource.id() == kind)
    }

    pub(crate) fn rate(&self) -> u32 {
        self.rate
    }

    fn invoke<O>(
        &self,
        invocation: &mut Invocation<O>,
        stage: Landing,
        call: &mut Call<'_, '_, '_>,
    ) -> Result<O> {
        let world = call.world.read();
        if invocation.signature.needs_entities() {
            call.candidate.list_entities(&world);
            call.candidate
                .hierarchy_rows
                .prepare(&call.candidate.entities, &call.candidate.state.tree);
        }
        // Entities changed since the last check meet this call's queries as the
        // world and family tree stand now, which is what the call is lent. The
        // end of a call leaves them to the runtime's barrier when it staged a
        // world edit, and a step can call more rules before that barrier (a
        // control rule once per player, a deal once per asked player), so each
        // call checks its own queries over them first.
        if !call.candidate.changed_entities.is_empty()
            && invocation.signature.checks_entity_overlap()
        {
            let tree = &call.candidate.state.tree;
            for &entity in &call.candidate.changed_entities {
                if let Some(handle) = world.handle(entity.stable()) {
                    invocation
                        .signature
                        .validate_entity(invocation.name, entity, tree.is_disabled(entity), |key| {
                            world.has_component(handle, key)
                        })
                        .map_err(|error| rule_failure(invocation.name, call.tick, &error))?;
                }
            }
        }
        if call.world.system_id().0 == 0 && invocation.signature.checks_entity_overlap() {
            let mut validation = Ok(());
            call.candidate
                .hierarchy_rows
                .visit(&call.candidate.entities, 3, |range, _, hidden| {
                    for &(entity, handle) in range {
                        if validation.is_err() {
                            break;
                        }
                        validation = invocation.signature.validate_entity(
                            invocation.name,
                            entity,
                            hidden,
                            |key| world.has_component(handle, key),
                        );
                    }
                });
            validation.map_err(|error| rule_failure(invocation.name, call.tick, &error))?;
        }
        let tick = Tick {
            number: TickNumber(call.candidate.state.tick_number(call.tick)),
            rate: self.rate,
            scene_entered: TickNumber(call.candidate.state.scene_entered),
            phase_time: call.candidate.state.phase_clock.time(self.rate),
        };
        let entities = Arc::clone(&call.candidate.entities);
        let mut scratch = call.slot.scratch.lock().expect("rule scratch");
        scratch.reset();
        let run = if invocation.signature.random_parameter().is_none() {
            0
        } else if call.controlling {
            call.player.expect("control player").0.control_stream()
        } else if call.world.system_id().0 != 0 {
            call.candidate.state.count_random_run(invocation.name)
        } else {
            0
        };
        let parts = ReadContextParts {
            entities: &entities,
            executor: call.executor,
            tick,
            seed: call.candidate.state.seed,
            stream: invocation.stream,
            run,
            stage,
            names: &self.names,
            player: call.player,
            read_answers: call.read_answers(),
        };
        let mut context = Context {
            world: Some(call.world),
            #[cfg(feature = "multiplayer")]
            controller: None,
            #[cfg(feature = "multiplayer")]
            controller_resources: None,
            bindings: &call.slot.bindings,
            candidate: call.candidate,
            columns: &self.columns,
            changes: &mut scratch,
            name: invocation.name,
        };
        let result = catch_unwind(AssertUnwindSafe(|| invocation.call(&mut context, &parts)));
        scratch.release_directory();
        let result = (|| match result {
            Ok(Ok(output)) => {
                if !call.candidate.player_edits.is_empty() {
                    let edited =
                        self.apply_player_edits(call, &entities, &mut scratch, invocation.name);
                    scratch.release_directory();
                    edited?;
                }
                if call
                    .candidate
                    .requests
                    .lock()
                    .expect("requests")
                    .error
                    .is_none()
                    && !call.candidate.glyphs.is_empty()
                {
                    // A refused or panicking callback must still return the
                    // directory, or the next tick cannot take it back.
                    let placed = self.place_glyphs(call, &entities, &mut scratch, &parts);
                    scratch.release_directory();
                    placed.map_err(|error| rule_failure(invocation.name, call.tick, &error))?;
                }
                if let Some(error) = call
                    .candidate
                    .requests
                    .lock()
                    .expect("requests")
                    .error
                    .take()
                {
                    return Err(rule_failure(invocation.name, call.tick, &error));
                }
                if let Some(permit) = &call.slot.permit {
                    scratch.submit(
                        &call.world.read(),
                        &call.slot.bindings,
                        permit,
                        call.candidate,
                        call.edits,
                    );
                }
                self.check_family_changes(call)?;
                Ok(output)
            }
            Ok(Err(error)) => Err(rule_failure(invocation.name, call.tick, &error)),
            Err(payload) => {
                let message = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("non-text panic");
                Err(Error::refused(
                    "T0307",
                    format!("rule {} at tick {}", invocation.name, call.tick),
                    format!("panicked: {message}"),
                    "Correct the rule and retry the tick.",
                ))
            }
        })();
        scratch.return_prefab_buffers();
        result
    }

    fn place_glyphs(
        &self,
        call: &mut Call<'_, '_, '_>,
        entities: &crate::runtime::LiveDirectory,
        changes: &mut Changes,
        parts: &ReadContextParts<'_>,
    ) -> Result {
        let candidate = &mut *call.candidate;
        let glyphs = std::mem::take(&mut candidate.glyphs);
        let tiles = Arc::clone(&candidate.tiles);
        candidate
            .hierarchy_rows
            .prepare(entities, &candidate.state.tree);
        changes.prepare_player_edits(candidate, entities, call.world.read().capacity());
        let mut context = Context {
            world: Some(call.world),
            #[cfg(feature = "multiplayer")]
            controller: None,
            #[cfg(feature = "multiplayer")]
            controller_resources: None,
            bindings: &call.slot.bindings,
            candidate,
            columns: &self.columns,
            changes,
            name: "tile glyph spawn",
        };
        let replaced = std::mem::take(&mut context.candidate.replaced_glyphs);
        for (placed, order) in glyphs {
            context.changes.skip_glyphs.clear();
            for (_, names) in replaced.iter().filter(|(at, _)| order < *at) {
                context.changes.skip_glyphs.extend(names);
            }
            let callback = tiles.callback(placed.glyph);
            #[cfg(feature = "dev")]
            {
                context.changes.glyph = callback.made;
            }
            let mut function = callback.invoke.lock().expect("glyph callback");
            context.candidate.placed = Some(placed);
            let run = if function.signature.random_parameter().is_some() {
                context.candidate.state.count_random_run(function.name)
            } else {
                0
            };
            let parts = ReadContextParts {
                stream: function.stream,
                run,
                player: None,
                read_answers: match parts.read_answers {
                    crate::input::offer::ReadAnswers::All => crate::input::offer::ReadAnswers::All,
                    _ => crate::input::offer::ReadAnswers::None,
                },
                ..*parts
            };
            let result = catch_unwind(AssertUnwindSafe(|| function.call(&mut context, &parts)));
            context.candidate.placed = None;
            match result {
                Ok(result) => result?,
                Err(payload) => {
                    let message = payload
                        .downcast_ref::<&str>()
                        .copied()
                        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                        .unwrap_or("non-text panic");
                    return Err(Error::invalid(
                        function.name,
                        format!(
                            "glyph {:?} at {:?} panicked: {message}",
                            placed.glyph, placed.cell
                        ),
                    ));
                }
            }
        }
        context.changes.skip_glyphs.clear();
        context.changes.release_directory();
        Changes::finish_player_edits(&mut context)
    }

    fn apply_player_edits(
        &self,
        call: &mut Call<'_, '_, '_>,
        entities: &crate::runtime::LiveDirectory,
        changes: &mut Changes,
        name: &str,
    ) -> Result {
        use crate::player::PlayerEdit;

        let world = call.world.read();
        changes.prepare_player_edits(call.candidate, entities, world.capacity());
        let candidate = &mut *call.candidate;
        let state = &mut candidate.state;
        for edit in candidate.player_edits.drain(..) {
            match edit {
                PlayerEdit::Roster(command) => {
                    use crate::player::RosterChange;
                    let departing = match command {
                        RosterChange::Join { seat, .. } => {
                            state.roster.occupant(seat).map(|entry| entry.player)
                        }
                        RosterChange::Leave(player) => Some(player),
                        RosterChange::Away(_) | RosterChange::Back(_) => None,
                    };
                    if let Some(player) = departing {
                        state.offers.player_left(player);
                    }
                    // A hold ends without its screen when its player leaves, is
                    // away or is replaced by a bot.
                    if let (Some(player), Some(pause)) = (
                        departing.or(match command {
                            RosterChange::Away(player) => Some(player),
                            _ => None,
                        }),
                        state.pause.as_mut(),
                    ) {
                        pause.release(player);
                    }
                    let tick_number = state.tick_number(call.tick);
                    let waiting_joins = state
                        .pause
                        .as_mut()
                        .filter(|pause| pause.waits())
                        .map(|pause| &mut pause.waiting_joins);
                    if let Some(entity) = command.apply(
                        &mut state.roster,
                        &mut candidate.events,
                        TickNumber(tick_number),
                        state.away,
                        waiting_joins,
                    ) {
                        changes.retire(entity);
                    }
                    state.resources.update_players(&state.roster, false);
                    state.input.synchronize(&state.roster);
                }
                PlayerEdit::Respawn(player) => {
                    if let Some(occupant) = state.roster.get_mut(player) {
                        occupant.spawn_pending = true;
                    }
                }
                PlayerEdit::Possess(player, entity) => {
                    let Some(handle) = world.handle(entity.stable()) else {
                        continue;
                    };
                    let Some(occupant) = state.roster.get_mut(player) else {
                        continue;
                    };
                    for (phase, function, signature) in &self.scenes[state.scene].controls {
                        if phase.is_none() || *phase == state.phase {
                            signature
                                .validate_character(
                                    function,
                                    player,
                                    entity,
                                    state.tree.is_disabled(entity),
                                    |key| world.has_component(handle, key),
                                )
                                .map_err(|error| rule_failure(function, call.tick, &error))?;
                        }
                    }
                    if let Some(old) = occupant.character.replace(entity) {
                        changes.set_player(old, None);
                    }
                    occupant.spawn_pending = false;
                    changes.set_player(entity, Some(player));
                }
            }
        }
        let mut context = Context {
            world: Some(call.world),
            #[cfg(feature = "multiplayer")]
            controller: None,
            #[cfg(feature = "multiplayer")]
            controller_resources: None,
            bindings: &call.slot.bindings,
            candidate: call.candidate,
            columns: &self.columns,
            changes,
            name,
        };
        Changes::finish_player_edits(&mut context)
    }

    fn rule(
        &self,
        rule: &mut Rule,
        stage: Landing,
        elapsed: u64,
        call: &mut Call<'_, '_, '_>,
    ) -> Result {
        if !rule.active(&self.names, &call.candidate.state, elapsed, self.rate) {
            #[cfg(feature = "dev")]
            if let Some(trace) = &mut call.candidate.trace {
                trace.skip(
                    if !rule.phases.is_empty()
                        && !rule.allows_phase(call.candidate.state.phase.map(|index| {
                            self.names.0[call.candidate.state.scene].phase_values[index].any()
                        }))
                    {
                        "inactive_phase"
                    } else {
                        "cadence"
                    },
                );
            }
            return Ok(());
        }
        call.candidate.heard_a_hand();
        let mut answers = false;
        for condition in &rule.conditions {
            let (holds, heard) = condition.evaluate(call.candidate.attempt, |invocation| {
                let holds = self.invoke(invocation, stage, call)?;
                Ok((holds, call.candidate.heard_a_hand()))
            })?;
            answers |= heard;
            if !holds {
                #[cfg(feature = "dev")]
                if let Some(trace) = &mut call.candidate.trace {
                    trace.skip("condition_false");
                }
                return Ok(());
            }
        }
        #[cfg(feature = "dev")]
        if let Some(trace) = &mut call.candidate.trace {
            trace.ran(call.player.map(|(p, _)| p.seat()));
        }
        if answers {
            call.candidate.hear_a_hand();
        }
        call.marked_reader = rule.even_when_paused;
        #[cfg(feature = "dev")]
        let start = call.profile.map(crate::dev::Profile::clock);
        let result = self.invoke(&mut rule.invoke, stage, call);
        call.candidate.heard_a_hand();
        #[cfg(feature = "dev")]
        if let (Some(profile), Some(start)) = (call.profile, start) {
            profile.record(call.world.system_id().0 as usize, start);
        }
        result
    }

    fn install(&self, authority: &Authority, call: &mut Call<'_, '_, '_>) -> Result {
        let candidate = &mut *call.candidate;
        match candidate.transition.as_ref() {
            Some(Transition::Scene(index, value)) => {
                crate::runtime::check_value(value.as_ref())?;
                candidate.outgoing_events.extend(candidate.events.lengths());
                if matches!(candidate.state.held, Some(Transition::Phase(_))) {
                    candidate.state.held = None;
                }
                if !matches!(
                    *authority.operation.lock().expect("operation"),
                    Operation::Start(..)
                ) {
                    despawn_all(
                        call.slot
                            .permit
                            .as_ref()
                            .expect("scene can retire entities"),
                        call.edits,
                        &call.world.read(),
                        &mut candidate.staged_world_edits,
                    );
                }
                candidate.state.tree = Arc::default();
                Arc::get_mut(&mut candidate.entities)
                    .expect("directory loans ended")
                    .clear();
                candidate.entities_valid = true;
                candidate.entities_at = None;
                candidate.hierarchy_rows.invalidate();
                candidate.state.scene = *index;
                candidate.state.offers.leave();
                candidate.deal_names.clone_from(self.deals(*index));
                candidate.state.space_cell = self.scenes[*index].space_cell;
                if candidate.state.level.used() {
                    candidate
                        .level_cache
                        .retain_tick(call.tick, &candidate.state.level_built.0);
                    Arc::make_mut(&mut candidate.state.level).leave();
                    candidate.state.level_built = crate::level::Derived::default();
                }
                candidate.level3d_cache.enter(
                    call.tick,
                    &mut candidate.state,
                    self.space3d(*index),
                )?;
                let (tiles, limit) = self.level(*index);
                candidate.tiles.clone_from(tiles);
                candidate.level_limit = limit;
                candidate.state.away = self.scenes[*index].away;
                candidate.state.entry_characters.clear();
                candidate.state.scene_value = Some(SceneValue(Arc::clone(value)));
                candidate.state.scene_entry = candidate
                    .state
                    .scene_entry
                    .checked_add(1)
                    .expect("scene identity exhausted");
                if candidate.state.entry_counts.is_some() {
                    candidate.state.entry_counts = Some(
                        crate::game::restart::EntryCounts::at_entry(&candidate.state),
                    );
                }
                candidate.state.scene_entered = candidate.state.tick_number(call.tick);
                if let Some(pause) = &mut candidate.state.pause {
                    pause.by = None;
                    pause.holds.clear();
                    pause.still = 0;
                    pause.stood = false;
                }
                // A blow in the scene that is left does not hold this one.
                candidate.requests.lock().expect("requests").still = 0;
                candidate.state.resources.remove_scene();
                for resource in &self.scenes[*index].resources {
                    candidate.state.resources.install(resource.as_ref(), true);
                }
                let state = &mut candidate.state;
                crate::weather::enter(state, self.rate, candidate.restored.is_some());
                for player in crate::Players(&state.roster).iter() {
                    let entry = state.roster.get_mut(player).expect("current player");
                    entry.character = None;
                    entry.spawn_pending = true;
                }
                state.resources.update_players(&state.roster, false);
                set_phase(candidate, None);
            }
            Some(Transition::Phase(phase)) => {
                candidate
                    .state
                    .offers
                    .end_phase(&mut candidate.offer_notices);
                set_phase(candidate, Some(*phase));
            }
            None => {}
        }
        Ok(())
    }

    pub(crate) fn spatial_bindings(&self) -> &Bindings {
        &self.slots[0].bindings
    }

    #[cfg(feature = "dev")]
    fn admit_dev_edit(&self, call: &mut Call<'_, '_, '_>, edit: &crate::dev::WorldEdit) -> Result {
        use crate::dev::WorldEdit;

        if let WorldEdit::Resource(value) = edit {
            let state = &mut call.candidate.state;
            state.resources.admit_setting(value.as_ref())?;
            crate::weather::enter(state, self.rate, false);
            return Ok(());
        }
        let world = call.world.read();
        call.candidate.list_entities(&world);
        let entities = Arc::clone(&call.candidate.entities);
        let mut changes = call.slot.scratch.lock().expect("dev edit scratch");
        changes.reset();
        changes.prepare_player_edits(call.candidate, &entities, world.capacity());
        let result = (|| {
            match edit {
                WorldEdit::Component(entity, value) => value.apply(*entity, &mut changes),
                WorldEdit::Spawn(prefab) => changes.dev_spawn(prefab)?,
                WorldEdit::Despawn(entity) => {
                    if !changes.retire(*entity) {
                        return Err(Error::invalid("dev edit", "entity is no longer alive"));
                    }
                }
                WorldEdit::Resource(_) => unreachable!("resource edits are not structural"),
            }
            changes.finish_dev(call.candidate, &world, &call.slot.bindings, &self.columns)
        })();
        changes.release_directory();
        if result.is_ok() {
            changes.submit(
                &world,
                &call.slot.bindings,
                call.slot.permit.as_ref().expect("admission structure"),
                call.candidate,
                call.edits,
            );
        }
        changes.return_prefab_buffers();
        result
    }

    #[cfg(feature = "dev")]
    pub(crate) fn profile_rows(
        &self,
        scene: usize,
        profile: &crate::dev::Profile,
    ) -> Vec<crate::dev::RuleTime> {
        let starting_scene = profile.starting_scene();
        let mut rows: Vec<_> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                let step = slot.step.lock().expect("rule slot");
                let (at, phase, rule) = step.profile_rule()?;
                (starting_scene == at || scene == at).then(|| {
                    (
                        (at != starting_scene, rule.written_order),
                        crate::dev::RuleTime {
                            scene: self.scenes[at].label,
                            phase: self.profile_phase(at, phase, rule),
                            rule: rule.invoke.name,
                            nanos: profile.nanos(index),
                        },
                    )
                })
            })
            .collect();
        rows.sort_unstable_by_key(|row| row.0);
        rows.into_iter().map(|(_, row)| row).collect()
    }

    /// The rules timed since the host last took them, in the order the scenes write them.
    #[cfg(feature = "dev")]
    pub(crate) fn call_costs(&self, profile: &crate::dev::Profile) -> crate::dev::costs::Call {
        let (ticks, timed) = profile.take_call();
        let mut rows: Vec<_> = timed
            .into_iter()
            .filter_map(|(index, nanos, runs)| {
                let step = self.slots[index].step.lock().expect("rule slot");
                let (at, phase, rule) = step.profile_rule()?;
                Some((
                    (at, rule.written_order),
                    crate::dev::costs::RuleCost {
                        scene: self.scenes[at].label.to_owned(),
                        phase: self.profile_phase(at, phase, rule),
                        rule: rule.invoke.name.to_owned(),
                        nanos,
                        runs,
                    },
                ))
            })
            .collect();
        rows.sort_unstable_by_key(|row| row.0);
        crate::dev::costs::Call {
            ticks,
            rules: rows.into_iter().map(|(_, row)| row).collect(),
        }
    }

    #[cfg(feature = "dev")]
    fn profile_phase(
        &self,
        scene: usize,
        phase: Option<usize>,
        rule: &Rule,
    ) -> Option<crate::dev::FieldValue> {
        let phases = &self.names.0[scene].phase_values;
        if let Some(index) = phase {
            return Some(phases[index].read_fields());
        }
        if rule.phases.is_empty() {
            return None;
        }
        let mut selected = phases
            .iter()
            .filter(|phase| {
                rule.phases
                    .iter()
                    .all(|selection| selection.has(phase.any()))
            })
            .map(|phase| phase.read_fields());
        let first = selected.next()?;
        if let Some(second) = selected.next() {
            Some(serde_json::Value::Array(
                [first, second].into_iter().chain(selected).collect(),
            ))
        } else {
            Some(first)
        }
    }

    #[cfg(feature = "dev")]
    pub(crate) fn profile_slots(&self) -> usize {
        self.slots.len()
    }

    /// Each scene's label, phases and entry fields, for the catalogue of a running game.
    #[cfg(feature = "dev")]
    pub(crate) fn dev_scenes(&self) -> serde_json::Value {
        self.scenes
            .iter()
            .zip(&self.names.0)
            .map(|(scene, names)| {
                let phases: Vec<_> = names.phase_values.iter().map(|p| p.read_fields()).collect();
                serde_json::json!({"name": scene.label, "phases": phases, "fields": (names.shape)()})
            })
            .collect()
    }

    /// The running scene's label and phase.
    #[cfg(feature = "dev")]
    pub(crate) fn dev_place(&self, scene: usize, phase: Option<usize>) -> serde_json::Value {
        let phase = phase.map(|phase| self.names.0[scene].phase_values[phase].read_fields());
        serde_json::json!({"name": self.scenes[scene].label, "phase": phase})
    }

    pub(crate) fn read_scene(&self, name: &str, bytes: &[u8]) -> Result<crate::runtime::ValueRef> {
        let scene = self
            .scenes
            .iter()
            .position(|scene| scene.label == name)
            .ok_or_else(|| Error::invalid(name, "recorded scene is not registered"))?;
        (self.names.0[scene].portable)(bytes, &self.content)
            .map_err(|why| Error::invalid(name, why))
    }

    fn admit_restore(&self, authority: &Authority, call: &mut Call<'_, '_, '_>) -> Result {
        if authority.inputs.cancel_restore {
            call.candidate.state.restoring = None;
        }
        if let Some(piece) = &authority.inputs.restore {
            let decoder = self
                .save_decoders
                .iter()
                .find(|decoder| decoder.name == piece.name)
                .ok_or_else(|| {
                    Error::invalid(&piece.name, "save type has no registered capture")
                })?;
            let payload = crate::game::save::Assembly::admit(
                &mut call.candidate.state.restoring,
                piece,
                *decoder,
            )?;
            if let Some(payload) = payload {
                if authority.inputs.scene.is_none() {
                    return Err(Error::invalid(
                        &piece.slot,
                        "restore has no destination scene",
                    ));
                }
                let state = &call.candidate.state;
                let number = if state.rules_wait_next() {
                    state.tick_number(call.tick)
                } else if let Some(pause) = &state.pause {
                    pause.game_tick.saturating_add(1)
                } else {
                    call.tick
                };
                let tick = Tick {
                    number: TickNumber(number),
                    rate: self.rate,
                    scene_entered: TickNumber(number),
                    phase_time: crate::Seconds::ZERO,
                };
                call.candidate.restored = Some((decoder.read)(
                    &payload,
                    &self.content,
                    &self.prefabs,
                    tick,
                )?);
            } else if authority.inputs.scene.is_some() {
                return Err(Error::invalid(
                    &piece.slot,
                    "scene requested before the complete save",
                ));
            }
        }
        Ok(())
    }

    fn admit_tick_roster(
        &self,
        authority: &Authority,
        call: &mut Call<'_, '_, '_>,
        paused: bool,
        landed: &[(usize, Vec<u8>)],
    ) -> Result {
        let state = &mut call.candidate.state;
        state.resources.update_players(&state.roster, true);
        if !paused {
            call.candidate.carried_arrivals = state.entry_characters.len();
            call.candidate
                .events
                .extend(state.entry_characters.drain(..));
            if std::mem::take(&mut state.roster.announce_first) {
                call.candidate
                    .events
                    .extend(std::iter::once(crate::PlayerJoined {
                        player: crate::Player::FIRST,
                    }));
            }
        }
        if !authority.inputs.roster.is_empty() || !landed.is_empty() {
            call.candidate.player_edits.extend(
                authority
                    .inputs
                    .roster
                    .iter()
                    .copied()
                    .map(crate::player::PlayerEdit::Roster),
            );
            call.candidate
                .player_edits
                .extend(landed.iter().map(|(seat, _)| {
                    crate::player::PlayerEdit::Roster(crate::player::RosterChange::Join {
                        seat: *seat,
                        bot: false,
                    })
                }));
            let entities = Arc::clone(&call.candidate.entities);
            let mut scratch = call.slot.scratch.lock().expect("roster scratch");
            scratch.reset();
            let result = self.apply_player_edits(call, &entities, &mut scratch, "admit the roster");
            scratch.release_directory();
            if result.is_ok() {
                scratch.submit(
                    &call.world.read(),
                    &call.slot.bindings,
                    call.slot.permit.as_ref().expect("roster structure"),
                    call.candidate,
                    call.edits,
                );
            }
            scratch.return_prefab_buffers();
            result?;
        }
        #[cfg(feature = "multiplayer")]
        for (seat, bytes) in landed {
            let state = &mut call.candidate.state;
            if let Some(player) = state.roster.occupant(*seat).map(|entry| entry.player) {
                crate::game::save::profile::apply(
                    &self.profiles,
                    state,
                    player,
                    bytes,
                    &self.content,
                );
            }
        }
        Ok(())
    }

    fn start_tick(&self, authority: &Authority, call: &mut Call<'_, '_, '_>) -> Result {
        self.admit_restore(authority, call)?;
        #[cfg(feature = "multiplayer")]
        let landed = call
            .candidate
            .state
            .resources
            .get_mut::<crate::game::save::profile::Intake>()
            .filter(|_| !authority.inputs.profile.is_empty())
            .map_or_else(Vec::new, |intake| {
                intake.complete(&authority.inputs.profile, &self.profiles)
            });
        #[cfg(not(feature = "multiplayer"))]
        let landed = [];
        let has_roster_edits = !authority.inputs.roster.is_empty() || !landed.is_empty();
        #[cfg(feature = "multiplayer")]
        let continued = if authority.inputs.lobby_continue {
            let restored = crate::game::multiplayer::lobby::read_checkpoint(
                authority,
                call.candidate,
                call.tick,
            )?;
            let scene = self
                .continue_scene
                .as_ref()
                .map(|selector| selector.pick(&restored))
                .transpose()?;
            call.candidate.restored = Some(restored);
            scene
        } else {
            None
        };
        #[cfg(not(feature = "multiplayer"))]
        let continued: Option<crate::runtime::ValueRef> = None;
        if let Some(request) = continued.as_ref().or(authority.inputs.scene.as_ref()) {
            let from = &self.scenes[call.candidate.state.scene];
            if !from.accepts.contains(&request.id()) {
                return Err(Error::refused(
                    "T0305",
                    from.label,
                    format!(
                        "the screen requested {}, which this scene does not accept",
                        request.name()
                    ),
                    "Add scene.accepts::<Target>() to this scene's description, using the requested type.",
                ));
            }
            let target = self
                .names
                .0
                .iter()
                .position(|known| known.id == request.id())
                .ok_or_else(|| {
                    Error::refused(
                        "T0305",
                        request.name(),
                        "the requested scene was never registered",
                        "Add its description with Game::scene(..).",
                    )
                })?;
            let mut requests = call.candidate.requests.lock().expect("requests");
            if requests.next.is_none() || call.candidate.restored.is_some() {
                requests.next = Some(Transition::Scene(target, Arc::clone(request)));
            }
        }
        #[cfg(feature = "dev")]
        if let Some(edit) = &authority.inputs.edit {
            self.admit_dev_edit(call, edit)?;
        }
        let state = &mut call.candidate.state;
        if !authority.inputs.pause.is_empty() {
            let pause = state
                .pause
                .get_or_insert_with(|| crate::runtime::PauseState {
                    game_tick: call.tick.saturating_sub(1),
                    ..crate::runtime::PauseState::default()
                });
            for request in &authority.inputs.pause {
                pause.apply(*request);
            }
        }
        for setting in &authority.inputs.settings {
            state.resources.admit_setting(setting.as_ref())?;
        }
        #[cfg(feature = "dev")]
        if authority.inputs.time_step
            && let Some(pause) = &mut state.pause
        {
            call.candidate.stepped_pause =
                Some((pause.by.take(), std::mem::take(&mut pause.holds)));
        }
        if !state.paused()
            && let Some(pause) = &mut state.pause
        {
            pause.begin_tick();
        }
        // A tick that stands still for a blow admits what a paused one does.
        let paused = state.rules_wait();
        call.candidate.admission_paused = Some(paused);
        state.commands.extend(
            authority
                .inputs
                .commands
                .iter()
                .filter(|message| state.roster.get(message.player).is_some())
                .cloned(),
        );
        if paused
            && !has_roster_edits
            && authority.inputs.pause.is_empty()
            && authority.inputs.commands.is_empty()
            && authority.inputs.scene.is_none()
            && authority.inputs.replies.is_empty()
            && !authority.inputs.admits_settings_or_edit()
        {
            return Ok(());
        }
        if !paused && let Some(pause) = &mut state.pause {
            pause.game_tick = pause.game_tick.saturating_add(1);
            call.candidate.events.extend(
                pause
                    .waiting_joins
                    .drain(..)
                    .map(|player| crate::PlayerJoined { player }),
            );
        }
        let space3d = call.candidate.state.space3d;
        if has_roster_edits || space3d || call.candidate.state.space_cell.is_some() {
            let world = call.world.read();
            call.candidate.list_entities(&world);
            if call.candidate.state.space_cell.is_some() {
                call.candidate
                    .space
                    .get_mut()
                    .expect("tick start space")
                    .begin(
                        &world,
                        &call.slot.bindings,
                        &call.candidate.state.tree,
                        call.candidate.state.space_cell.unwrap_or_default(),
                        &call.candidate.state.level_built.0,
                    );
            }
            if space3d {
                let candidate = &mut *call.candidate;
                candidate
                    .space3d
                    .get_mut()
                    .expect("tick start space")
                    .begin(
                        &world,
                        &call.slot.bindings,
                        &candidate.entities,
                        &candidate.state.tree,
                        candidate.state.level3d.clone(),
                    );
            }
        }
        self.admit_tick_roster(authority, call, paused, &landed)?;
        let state = &mut call.candidate.state;
        let number = TickNumber(state.tick_number(call.tick));
        state.offers.synchronize(
            crate::Players(&state.roster),
            number,
            &mut call.candidate.offer_notices,
        );
        state.offers.admit(&authority.inputs.replies);
        if paused {
            return Ok(());
        }
        let state = &mut call.candidate.state;
        state.input.synchronize(&state.roster);
        for player in crate::Players(&state.roster).iter() {
            let status = crate::Players(&state.roster).status(player);
            let is_bot = state.away.is_bot(status);
            let frame = if status == crate::PlayerStatus::Here {
                &authority.inputs.frames[player.seat()]
            } else {
                &crate::input::frame::OfferedFrame::Neutral
            };
            state.input.admit(player, frame, is_bot);
        }
        for (_, count) in &mut state.random_runs {
            *count = 0;
        }
        if state.phase.is_some() {
            state.phase_clock.advance();
        }
        if let Some(air) = crate::weather::step(&mut state.resources) {
            state.air = Some(air);
        }
        Ok(())
    }

    fn deal(
        &self,
        invocation: &mut Invocation<Vec<crate::runtime::ValueRef>>,
        call: &mut Call<'_, '_, '_>,
    ) -> Result {
        for asked in call.candidate.state.offers.missing(invocation.name) {
            call.candidate.asked = Some(asked);
            let cards = self.invoke(invocation, Landing::Rules, call)?;
            call.candidate.asked = None;
            call.candidate.state.offers.put_hand(asked, cards)?;
        }
        Ok(())
    }

    fn finish_rules(&self, call: &mut Call<'_, '_, '_>) -> Result {
        let candidate = &mut *call.candidate;
        if candidate.admission_paused == Some(false) {
            candidate.state.commands.clear();
        }
        candidate
            .state
            .offers
            .finish_rules(candidate.admission_paused, &mut candidate.offer_notices);
        if !candidate.state.paused() {
            // An answer that waits a moment for a blow needs no word to the maker.
            candidate
                .offer_notices
                .retain(|notice| !matches!(notice, crate::input::offer::OfferNotice::Waiting(_)));
        }
        if call.candidate.transition.is_some() {
            self.validate_roster_controls(call)?;
        }
        let (held, still) = {
            let mut requests = call.candidate.requests.lock().expect("requests");
            (requests.next.take(), std::mem::take(&mut requests.still))
        };
        call.candidate.state.stand_still(still, call.tick);
        if call.candidate.state.held.is_none() {
            call.candidate.state.held = held;
        }
        Ok(())
    }

    fn run_step(
        &self,
        authority: &Authority,
        step: &mut Step,
        call: &mut Call<'_, '_, '_>,
    ) -> Result {
        #[cfg(feature = "dev")]
        {
            let level = match &*authority.operation.lock().expect("operation") {
                Operation::Level(built) => Some(Arc::clone(built)),
                _ => None,
            };
            if let Some(built) = level {
                return self.build_level(&built, step, call);
            }
        }
        self.execute(authority, step, call)
    }

    /// Build the scene's level alone, as entering the scene in the world that stands would, and
    /// then end the operation so that nothing is kept.
    #[cfg(feature = "dev")]
    fn build_level(
        &self,
        built: &Mutex<Option<crate::level3d::Recipe>>,
        step: &mut Step,
        call: &mut Call<'_, '_, '_>,
    ) -> Result {
        match step {
            Step::Manual => call.candidate.state.level3d.clear(),
            Step::EnterScene(when, rule) if *when == call.candidate.state.scene => {
                self.rule(rule, Landing::EnteringScene, 0, call)
            }
            Step::SelectPhase => {
                let level = (*call.candidate.state.level3d.recipe).clone();
                *built.lock().expect("built level") = Some(level);
                Err(Error::invalid("level", "it was built to be compared"))
            }
            _ => Ok(()),
        }
    }

    fn execute(
        &self,
        authority: &Authority,
        step: &mut Step,
        call: &mut Call<'_, '_, '_>,
    ) -> Result {
        let scene = call.candidate.state.scene;
        let phase = call.candidate.state.phase;
        let paused = call.candidate.state.rules_wait();
        // A rule for a pause does not run while the world stands still for a blow.
        let paused_rules = call.candidate.state.paused();
        let paused_admits = authority.inputs.admits_in_a_pause();
        match step {
            Step::Manual => {
                let mut operation = authority.operation.lock().expect("operation");
                match &mut *operation {
                    Operation::Tick => {
                        self.start_tick(authority, call)?;
                    }
                    Operation::Manual(invocation) => {
                        self.invoke(invocation, Landing::Rules, call)?;
                    }
                    _ => {}
                }
            }
            Step::Main(when_scene, when_phase, rule)
                if *when_scene == scene && (when_phase.is_none() || *when_phase == phase) =>
            {
                if matches!(
                    *authority.operation.lock().expect("operation"),
                    Operation::Tick
                ) && (!paused
                    || (!rule.control && rule.even_when_paused && paused_rules && paused_admits))
                {
                    let elapsed = if rule.cadence.is_none() {
                        0
                    } else if when_phase.is_some() {
                        call.candidate.state.phase_clock.elapsed
                    } else {
                        call.candidate
                            .state
                            .tick_number(call.tick)
                            .saturating_sub(call.candidate.state.scene_entered)
                    };
                    if rule.control {
                        call.controlling = true;
                        for player in crate::Players(&call.candidate.state.roster).iter() {
                            if let Some(character) =
                                crate::Players(&call.candidate.state.roster).character(player)
                            {
                                call.player = Some((player, Some(character)));
                                let system = call.world.system_id().0 as usize;
                                call.candidate.made_by(system, Some(player));
                                #[cfg(feature = "multiplayer")]
                                let before =
                                    call.candidate.control_emissions.as_ref().map(|_| {
                                        call.candidate.events.lengths().collect::<Vec<_>>()
                                    });
                                self.rule(rule, Landing::Rules, elapsed, call)?;
                                #[cfg(feature = "multiplayer")]
                                if let Some((before, ranges)) = before
                                    .as_ref()
                                    .zip(call.candidate.control_emissions.as_mut())
                                {
                                    crate::game::multiplayer::prediction::EmissionRange::record(
                                        ranges,
                                        player,
                                        call.world.system_id().0 as usize,
                                        before,
                                        &call.candidate.events,
                                    );
                                }
                            }
                        }
                        call.player = None;
                        call.controlling = false;
                    } else {
                        self.rule(rule, Landing::Rules, elapsed, call)?;
                    }
                }
            }
            Step::Spawn(when_scene, seat, at, spawn) if *when_scene == scene => {
                if let Some(stage) = Self::spawn_stage(authority, call.candidate, *at)
                    && let Some(occupant) = call.candidate.state.roster.occupant(*seat)
                    && occupant.spawn_pending
                    && !(call.candidate.state.away == crate::Away::Remove
                        && matches!(occupant.status, crate::PlayerStatus::Away { .. }))
                {
                    call.player = Some((occupant.player, occupant.character));
                    self.invoke(
                        &mut spawn.invoke.lock().expect("character spawn"),
                        stage,
                        call,
                    )?;
                    call.player = None;
                }
            }
            Step::Expire(when_scene, when_phase, next)
                if *when_scene == scene && Some(*when_phase) == phase =>
            {
                if matches!(
                    *authority.operation.lock().expect("operation"),
                    Operation::Tick
                ) && !paused
                    && call.candidate.state.phase_clock.remaining == Some(0)
                {
                    let mut requests = call.candidate.requests.lock().expect("requests");
                    if requests.next.is_none()
                        && let Some(next) = next
                    {
                        requests.next = Some(Transition::Phase(*next));
                    }
                }
            }
            Step::ExpiryRule(when_scene, when_phase, rule)
                if *when_scene == scene && Some(*when_phase) == phase =>
            {
                if matches!(
                    *authority.operation.lock().expect("operation"),
                    Operation::Tick
                ) && !paused
                    && call.candidate.state.phase_clock.remaining == Some(0)
                {
                    self.rule(
                        rule,
                        Landing::Rules,
                        call.candidate.state.phase_clock.elapsed,
                        call,
                    )?;
                }
            }
            Step::Choose => {
                let mut requests = call.candidate.requests.lock().expect("requests");
                let operation = authority.operation.lock().expect("operation");
                call.candidate.transition = match &*operation {
                    Operation::Start(index, value) => {
                        Some(Transition::Scene(*index, Arc::clone(value)))
                    }
                    Operation::Transition(transition) => Some(transition.clone()),
                    Operation::Tick if paused && !paused_admits => None,
                    Operation::Tick | Operation::Manual(_) => requests.next.take(),
                    #[cfg(feature = "dev")]
                    Operation::Level(_) => None,
                };
                if matches!(*operation, Operation::Tick)
                    && !paused
                    && call.candidate.state.phase_clock.remaining == Some(0)
                {
                    call.candidate.state.phase_clock.remaining = None;
                }
            }
            Step::Exit(when_scene, when_phase, rule) if *when_scene == scene => {
                if let Some(stage) = Self::exit_stage(authority, call.candidate, *when_phase) {
                    self.rule(rule, stage, 0, call)?;
                }
            }
            Step::Install => self.install(authority, call)?,
            Step::EnterScene(when, rule)
                if *when == scene
                    && matches!(call.candidate.transition, Some(Transition::Scene(..))) =>
            {
                self.rule(rule, Landing::EnteringScene, 0, call)?;
            }
            Step::SelectPhase
                if matches!(call.candidate.transition, Some(Transition::Scene(..))) =>
            {
                let resume = call
                    .candidate
                    .requests
                    .lock()
                    .expect("requests")
                    .resume
                    .take();
                if let Some((phase, clock)) = resume {
                    set_phase(call.candidate, Some(phase));
                    call.candidate.resumed = true;
                    call.candidate.state.phase_clock = clock.ticks(self.rate);
                } else {
                    set_phase(call.candidate, self.scenes[scene].first_phase);
                }
            }
            Step::EnterPhase(when_scene, when_phase, rule)
                if Self::entering(call.candidate, *when_scene, *when_phase) =>
            {
                self.rule(rule, Landing::EnteringPhase, 0, call)?;
            }
            Step::Length(when_scene, when_phase, length)
                if Self::entering(call.candidate, *when_scene, *when_phase) =>
            {
                let time = match length {
                    Duration::Fixed(seconds) => *seconds,
                    Duration::Read(read) => self.invoke(read, Landing::EnteringPhase, call)?,
                };
                call.candidate.state.phase_clock.remaining = Some(time.ticks(self.rate).max(1));
            }
            Step::Deal(when_scene, deal) if *when_scene == scene => self.deal(&mut deal.0, call)?,
            Step::FinishRules => {
                self.finish_rules(call)?;
                #[cfg(feature = "dev")]
                if authority.inputs.time_step {
                    call.candidate.restore_stepped_pause();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn spawn_stage(authority: &Authority, candidate: &Candidate, at: SpawnAt) -> Option<Landing> {
        match at {
            SpawnAt::AfterAdmission => {
                let operation = authority.operation.lock().expect("operation");
                let active = match &*operation {
                    Operation::Tick => !candidate.state.rules_wait(),
                    Operation::Manual(rule) => crate::player::mutates_roster(&rule.signature),
                    _ => false,
                };
                active.then_some(Landing::Rules)
            }
            SpawnAt::Tick | SpawnAt::Expiry(_) => {
                let active = match at {
                    SpawnAt::Expiry(phase) => {
                        candidate.state.phase == Some(phase)
                            && candidate.state.phase_clock.remaining == Some(0)
                    }
                    _ => true,
                };
                (active
                    && !candidate.state.rules_wait()
                    && matches!(
                        *authority.operation.lock().expect("operation"),
                        Operation::Tick
                    ))
                .then_some(Landing::Rules)
            }
            SpawnAt::Exit(phase) => Self::exit_stage(authority, candidate, phase),
            SpawnAt::SceneEntry => matches!(candidate.transition, Some(Transition::Scene(..)))
                .then_some(Landing::EnteringScene),
            SpawnAt::PhaseEntry(phase) => Self::entering(candidate, candidate.state.scene, phase)
                .then_some(Landing::EnteringPhase),
        }
    }

    fn exit_stage(
        authority: &Authority,
        candidate: &Candidate,
        phase: Option<usize>,
    ) -> Option<Landing> {
        if matches!(
            *authority.operation.lock().expect("operation"),
            Operation::Start(..)
        ) {
            return None;
        }
        match &candidate.transition {
            Some(Transition::Scene(..)) if phase.is_none() || phase == candidate.state.phase => {
                Some(Landing::LeavingScene)
            }
            Some(Transition::Phase(_)) if phase.is_some() && phase == candidate.state.phase => {
                Some(Landing::LeavingPhase)
            }
            _ => None,
        }
    }

    fn entering(candidate: &Candidate, scene: usize, phase: usize) -> bool {
        !candidate.resumed
            && candidate.transition.is_some()
            && candidate.state.scene == scene
            && candidate.state.phase == Some(phase)
    }

    /// Checks query overlap after a rule that changed only the family tree.
    ///
    /// Enabling, disabling or moving an entity changes which queries match it
    /// without staging a world edit, so the runtime's barrier, which checks
    /// `changed_entities` only after world edits, would not run before the
    /// next rule. When a world edit is staged the barrier follows and checks
    /// the same entities against the edited world, so this leaves them to it.
    fn check_family_changes(&self, call: &mut Call<'_, '_, '_>) -> Result {
        let candidate = &mut *call.candidate;
        if candidate.staged_world_edits || candidate.changed_entities.is_empty() {
            return Ok(());
        }
        let result = self.validate_queries(
            &call.world.read(),
            &candidate.state,
            &candidate.changed_entities,
            &candidate.state.tree,
            call.tick,
        );
        candidate.changed_entities.clear();
        result
    }

    pub(crate) fn validate_queries(
        &self,
        world: &WorldRead<'_>,
        state: &State,
        changed: &[crate::Entity],
        tree: &crate::entity::family::Tree,
        tick: u64,
    ) -> Result {
        let scene = &self.scenes[state.scene];
        let signatures = &scene.signatures;
        for &entity in changed {
            if let Some(handle) = world.handle(entity.stable()) {
                for &(name, ref signature) in signatures {
                    signature
                        .validate_entity(name, entity, tree.is_disabled(entity), |key| {
                            world.has_component(handle, key)
                        })
                        .map_err(|error| rule_failure(name, tick, &error))?;
                }
                if let Some(occupant) = state
                    .roster
                    .iter()
                    .find(|seat| seat.character == Some(entity))
                {
                    self.validate_controls(
                        state,
                        occupant.player,
                        entity,
                        tree.is_disabled(entity),
                        |key| world.has_component(handle, key),
                        tick,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn validate_roster_controls(&self, call: &Call<'_, '_, '_>) -> Result {
        let state = &call.candidate.state;
        let world = call.world.read();
        for occupant in state.roster.iter() {
            if let Some(entity) = occupant.character
                && let Some(handle) = world.handle(entity.stable())
            {
                self.validate_controls(
                    state,
                    occupant.player,
                    entity,
                    state.tree.is_disabled(entity),
                    |key| world.has_component(handle, key),
                    call.tick,
                )?;
            }
        }
        Ok(())
    }

    fn validate_controls(
        &self,
        state: &State,
        player: crate::Player,
        entity: crate::Entity,
        disabled: bool,
        present: impl Fn(ComponentKey) -> bool,
        tick: u64,
    ) -> Result {
        let scene = &self.scenes[state.scene];
        for (phase, name, signature) in &scene.controls {
            if phase.is_none() || *phase == state.phase.or(scene.first_phase) {
                signature
                    .validate_character(name, player, entity, disabled, &present)
                    .map_err(|error| rule_failure(name, tick, &error))?;
            }
        }
        Ok(())
    }
}

struct Call<'a, 'w, 'e> {
    slot: &'a Slot,
    world: &'a mut WorldTxn<'w>,
    executor: Executor,
    tick: u64,
    candidate: &'a mut Candidate,
    edits: &'a mut EditWriter<'e, Candidate>,
    marked_reader: bool,
    controlling: bool,
    #[cfg(feature = "dev")]
    profile: Option<&'a crate::dev::Profile>,
    player: Option<(crate::Player, Option<crate::Entity>)>,
}

impl Call<'_, '_, '_> {
    fn read_answers(&self) -> crate::input::offer::ReadAnswers {
        use crate::input::offer::ReadAnswers;
        match self.candidate.admission_paused {
            Some(true) if self.marked_reader => ReadAnswers::AdmittedNow,
            Some(true) => ReadAnswers::None,
            None if self.candidate.state.rules_wait() => ReadAnswers::None,
            Some(false) | None => ReadAnswers::All,
        }
    }
}

fn dispatch(
    authority: &Authority,
    world: &mut WorldTxn<'_>,
    executor: Executor,
    tick: u64,
    candidate: &mut Candidate,
    edits: &mut EditWriter<'_, Candidate>,
) -> Result {
    let slot = &authority.program.slots[world.system_id().0 as usize];
    let mut step = slot.step.lock().expect("rule slot");
    candidate.made_by(world.system_id().0 as usize, None);
    #[cfg(feature = "dev")]
    if world.system_id().0 == 0
        && let Some(profile) = authority.profile.as_ref().filter(|profile| profile.active)
    {
        profile.begin_tick(candidate.state.scene);
    }
    #[cfg(feature = "dev")]
    if let Some(mut trace) = candidate.trace.take() {
        trace.start(&step, slot, &world.read(), candidate);
        candidate.trace = Some(trace);
    }
    let mut call = Call {
        slot,
        world,
        executor,
        tick,
        candidate,
        edits,
        marked_reader: false,
        controlling: false,
        player: None,
        #[cfg(feature = "dev")]
        profile: authority.profile.as_ref().filter(|profile| profile.active),
    };
    // A step's admissions can change the family outside a rule's call, so the
    // step ends with the same check before the next rule can run.
    let outcome = authority
        .program
        .run_step(authority, &mut step, &mut call)
        .and_then(|()| authority.program.check_family_changes(&mut call));
    #[cfg(feature = "dev")]
    if let Some(mut trace) = candidate.trace.take() {
        if matches!(*step, Step::Manual) {
            trace.actions = candidate.state.input.trace_fields();
        }
        trace.after(&world.read(), candidate, &slot.bindings);
        candidate.trace = Some(trace);
    }
    outcome
}

fn set_phase(candidate: &mut Candidate, phase: Option<usize>) {
    candidate.state.phase = phase;
    candidate.state.phase_clock = PhaseTicks::default();
}

fn rule_failure(name: &str, tick: u64, error: &Error) -> Error {
    Error::refused(
        error.code(),
        format!("rule {name} at tick {tick}"),
        error.to_string(),
        "Correct the rule or its inputs, then retry.",
    )
}

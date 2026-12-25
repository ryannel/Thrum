use std::{
    any::{Any, TypeId},
    collections::HashMap,
};

use thrum_core::sim::{
    Access, AccessKey, AccessMode, ComponentKey, ComponentRegistry, ComponentSchemaId, GameRuntime,
    ReadPermit, RuleColumn, RuleRows, RuleStorage, SystemId, TickGame, WorldTxn, WritePermit,
};

use crate::{
    Component, Data, Error, Result, Transform2d, Transform3d, data::Stored, names::type_name,
};

type ErasedPermit = Box<dyn Any + Send + Sync>;

#[cfg(feature = "dev")]
type InspectColumn = fn(
    &Bindings,
    &thrum_core::sim::WorldRead<'_>,
    thrum_core::Handle,
    &[String],
) -> Option<Result<crate::dev::FieldValue>>;
#[cfg(feature = "dev")]
type PrepareComponentEdit = fn(
    &crate::content::Catalog,
    &Bindings,
    &thrum_core::sim::WorldRead<'_>,
    thrum_core::Handle,
    &[String],
    &crate::dev::FieldValue,
) -> Result<std::sync::Arc<dyn crate::dev::ComponentEdit>>;

#[derive(Clone, Copy)]
#[doc(hidden)]
/// A registered component storage column.
///
/// ```
/// let _column: Option<thrum::__derive::Column> = None;
/// ```
pub struct Column {
    pub(crate) key: ComponentKey,
    pub(crate) type_id: TypeId,
    pub(crate) name: &'static str,
    pub(crate) keep: fn(
        &Bindings,
        &thrum_core::sim::WorldRead<'_>,
        thrum_core::Handle,
    ) -> Option<crate::runtime::ValueRef>,
    /// How this component's bodies are shaped, when it is a rigid body.
    pub(crate) rigid: Option<&'static crate::physics::Hooks>,
    pub(crate) stage: fn(usize) -> Box<dyn crate::prefab::staging::StagedColumn>,
    schema: fn() -> ComponentSchemaId,
    #[cfg(feature = "dev")]
    pub(crate) inspect: InspectColumn,
    #[cfg(feature = "dev")]
    pub(crate) shape: fn() -> crate::dev::FieldValue,
    #[cfg(feature = "dev")]
    pub(crate) edit: PrepareComponentEdit,
    register: fn(&mut ComponentRegistry, ComponentSchemaId) -> Result,
    pub(crate) publish: fn(&mut ComponentRegistry, bool) -> Result,
    bind: fn(&GameRuntime<crate::runtime::Authority>, SystemId, AccessMode) -> Binding,
}

impl Column {
    pub(crate) fn schema_id(self) -> u128 {
        (self.schema)().0
    }

    pub(crate) fn of<T: Data>() -> Self {
        Self {
            key: ComponentKey::of::<Stored<T>>(),
            type_id: TypeId::of::<T>(),
            name: type_name::<T>(),
            keep: |bindings, world, handle| {
                world
                    .with(bindings.read::<T>(), handle, |stored| {
                        let result: crate::runtime::ValueRef =
                            std::sync::Arc::new(stored.0.clone());
                        result
                    })
                    .ok()
            },
            rigid: T::rigid(),
            stage: crate::prefab::staging::Values::<T>::allocate,
            #[cfg(feature = "dev")]
            inspect: |bindings, world, handle, field| {
                world
                    .with(bindings.read::<T>(), handle, |stored| {
                        if field.is_empty() {
                            Ok(stored.0.dev_read())
                        } else {
                            stored.0.dev_field(field)
                        }
                    })
                    .ok()
            },
            #[cfg(feature = "dev")]
            shape: T::dev_shape,
            #[cfg(feature = "dev")]
            edit: |content, bindings, world, handle, field, value| {
                if TypeId::of::<T>() == TypeId::of::<crate::Player>()
                    || TypeId::of::<T>() == TypeId::of::<crate::prefab::Origin>()
                {
                    return Err(Error::invalid(
                        type_name::<T>(),
                        "the engine owns that component",
                    ));
                }
                let mut next = world
                    .with(bindings.read::<T>(), handle, |stored| stored.0.clone())
                    .map_err(|error| Error::invalid(type_name::<T>(), error.to_string()))?;
                next.dev_edit(field, value)?;
                crate::runtime::check_value(&next)?;
                content.check_value(&next, || type_name::<T>().to_owned())?;
                Ok(std::sync::Arc::new(crate::dev::SetComponent(next)))
            },
            schema: || {
                ComponentSchemaId(crate::data::schema_hash(
                    T::SCHEMA_ID,
                    type_name::<T>().as_bytes(),
                ))
            },
            register: |registry, schema| {
                registry
                    .register_cloned_profile::<Stored<T>>(schema, |_| 0)
                    .map(|key| {
                        // A world that holds none of an engine component keeps its digest
                        // when the engine gains that component or changes it.
                        if type_name::<T>().starts_with("thrum::") {
                            registry.leave_out_while_unused(key);
                        }
                    })
                    .map_err(|error| {
                        Error::refused(
                            "T0200",
                            type_name::<T>(),
                            error.to_string(),
                            "Give each world type a distinct name and schema.",
                        )
                    })
            },
            publish: |registry, temporal| {
                registry
                    .select_publication::<Stored<T>>(temporal)
                    .map_err(|error| Error::invalid(type_name::<T>(), error.to_string()))
            },
            bind: bind::<T, crate::runtime::Authority>,
        }
    }

    pub(crate) fn register(self, registry: &mut ComponentRegistry) -> Result {
        if registry.schema(self.key).is_none() {
            (self.register)(registry, self.stable_schema())?;
        }
        Ok(())
    }

    pub(crate) fn stable_schema(self) -> ComponentSchemaId {
        (self.schema)()
    }
}

pub(crate) struct Binding {
    read: ErasedPermit,
    write: Option<ErasedPermit>,
    loan: fn(&mut WorldTxn<'_>, &ErasedPermit) -> RuleStorage,
}

fn bind<T: Data, G: TickGame>(runtime: &GameRuntime<G>, id: SystemId, mode: AccessMode) -> Binding {
    Binding {
        loan: |world, permit| {
            world
                .rule_storage(
                    permit
                        .downcast_ref::<ReadPermit<Stored<T>>>()
                        .expect("typed loan binding"),
                )
                .expect("declared component loan")
        },
        read: Box::new(runtime.read_permit::<Stored<T>>(id).expect("declared read")),
        write: (mode == AccessMode::Write).then(|| -> ErasedPermit {
            Box::new(
                runtime
                    .write_permit::<Stored<T>>(id)
                    .expect("declared write"),
            )
        }),
    }
}

#[derive(Default)]
pub(crate) struct Bindings(HashMap<TypeId, Binding>);

impl Bindings {
    pub(crate) fn new(
        runtime: &GameRuntime<crate::runtime::Authority>,
        id: SystemId,
        columns: &[(Column, AccessMode)],
    ) -> Self {
        Self(
            columns
                .iter()
                .map(|&(column, mode)| (column.type_id, (column.bind)(runtime, id, mode)))
                .collect(),
        )
    }

    pub(crate) fn prepare_loans(
        &self,
        world: &mut WorldTxn<'_>,
        columns: &[TypeId],
        loans: &mut Loans,
    ) {
        loans.columns.extend(columns.iter().map(|id| {
            let binding = &self.0[id];
            (*id, (binding.loan)(world, &binding.read))
        }));
        loans.rows = loans.family.then(|| world.rule_rows());
    }

    pub(crate) fn try_read<T: Data>(&self) -> Option<&ReadPermit<Stored<T>>> {
        self.0
            .get(&TypeId::of::<T>())
            .and_then(|binding| binding.read.downcast_ref())
    }

    pub(crate) fn read<T: Data>(&self) -> &ReadPermit<Stored<T>> {
        self.try_read::<T>().expect("typed read binding")
    }

    pub(crate) fn write<T: Data>(&self) -> &WritePermit<Stored<T>> {
        self.0[&TypeId::of::<T>()]
            .write
            .as_ref()
            .expect("declared mutable binding")
            .downcast_ref()
            .expect("typed write binding")
    }
}

#[derive(Default)]
pub(crate) struct Loans {
    columns: HashMap<TypeId, RuleStorage>,
    family: bool,
    pub(crate) rows: Option<RuleRows>,
}

impl Loans {
    pub(crate) fn new(signature: &Signature) -> Self {
        Self {
            family: signature.reads_family(),
            ..Self::default()
        }
    }

    pub(crate) fn clear(&mut self) {
        self.columns.clear();
        self.rows = None;
    }

    pub(crate) fn column<T: Component>(&self) -> RuleColumn<Stored<T>> {
        self.columns[&TypeId::of::<T>()].typed()
    }
}

/// Leave out the components that a rule gives something and nothing in the game reads, and tell the
/// maker once of each. In the middle of making a game a thing is often on its bearer before the rule
/// that asks for it is written. One of the SDK's own is refused, because a camera or a step is missing.
pub(crate) fn leave_out(rule: &str, mut names: Vec<&'static str>) -> Result {
    use std::{
        collections::BTreeSet,
        sync::{Mutex, PoisonError},
    };
    static TOLD: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());

    if let Some(own) = names.iter().find(|name| name.starts_with("thrum::")) {
        return Err(unregistered(rule, own));
    }
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    names.retain(|name| told.insert(name));
    drop(told);
    if !names.is_empty() {
        crate::notice::say(&unread(rule, &names));
    }
    Ok(())
}

fn unread(rule: &str, names: &[&str]) -> String {
    let short: Vec<_> = names
        .iter()
        .map(|name| crate::scene::check::short(name))
        .collect();
    let (all, them) = match short.as_slice() {
        [one] => ((*one).to_owned(), "it"),
        [first @ .., last] => (format!("{} or {last}", first.join(", ")), "them"),
        [] => return String::new(),
    };
    let first = short[0];
    let such = if short.len() > 1 {
        "lines such as "
    } else {
        ""
    };
    format!(
        "note: {rule} gives something {all}, and nothing in the game reads {them} yet, so the world leaves {them} out. Read {them} in a rule or a frame function, or keep {them} with {such}Game::component::<{first}>()."
    )
}

/// Refuse a question of a test about a component that nothing in the game reads.
pub(crate) fn never_kept(code: &'static str, subject: String, component: Column) -> Error {
    let name = crate::scene::check::short(component.name);
    Error::refused(
        code,
        subject,
        format!("nothing in the game reads {name}, so no entity has one"),
        format!(
            "Read it in a rule or a frame function, or keep it with Game::component::<{name}>()."
        ),
    )
}

/// Refuse a component that nothing in the game reads. One of the SDK's own is read by a camera or a
/// step, so registering it would only hide that nothing comes of it.
pub(crate) fn unregistered(rule: &str, component: &'static str) -> Error {
    let short = crate::scene::check::short(component);
    let (problem, remedy) = match component.strip_prefix("thrum::").map(|_| short) {
        Some("Model" | "Light3d") => (
            format!("no scene of the game shows a {short}"),
            "Make the scene 3D with scene.camera(Camera3d::looking_at(..)) or another Camera3d.",
        ),
        Some("Sprite" | "Shape2d" | "Light2d") => (
            format!("no scene of the game shows a {short}"),
            "Give the scene a camera with scene.camera(Camera2d::fit_height(..)).",
        ),
        Some("Body2d") => (
            "no scene of the game moves a Body2d".to_owned(),
            "Add physics::step to scene.rules(..), after the rules that push.",
        ),
        Some("Body3d") => (
            "no scene of the game moves a Body3d".to_owned(),
            "Add physics3d::step to scene.rules(..), after the rules that push.",
        ),
        Some("Walker3d" | "Senses3d") => (
            format!("no scene of the game has the walkers' step, which is what uses a {short}"),
            "Add walkers3d::step to scene.rules(..), after the rules that give orders.",
        ),
        Some("Collider2d") => (
            "no rule of the game reads a Collider2d".to_owned(),
            "Take Space2d in the rule that asks what it touches, or add physics::step to scene.rules(..).",
        ),
        Some("Collider3d") => (
            "no rule of the game reads a Collider3d".to_owned(),
            "Take Space3d in the rule that asks what it touches, or add physics3d::step to scene.rules(..).",
        ),
        _ => (
            format!(
                "component {component} is not registered, as no rule or frame function reads it"
            ),
            "Read it in a rule or a frame function, or register it with Game::component::<T>().",
        ),
    };
    Error::refused("T0301", rule, problem, remedy)
}

#[derive(Clone, Copy)]
pub(crate) struct AccessColumn {
    pub(crate) column: Column,
    pub(crate) write: bool,
    pub(crate) required: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Projection {
    pub(crate) visibility: u8,
    pub(crate) access: Vec<AccessColumn>,
    pub(crate) present: Vec<Column>,
    pub(crate) absent: Vec<Column>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Resource,
    Writer,
    EventWriter,
}

#[derive(Clone, Copy)]
pub(crate) struct Exclusive {
    pub(crate) kind: Kind,
    pub(crate) id: TypeId,
    pub(crate) name: &'static str,
    pub(crate) write: bool,
    /// Whether a scene without it is refused. An optional parameter goes without.
    pub(crate) needed: bool,
    pub(crate) column: Option<Column>,
    /// The value a rule of the SDK's own brings for this resource, if any.
    pub(crate) provided: fn() -> Option<crate::runtime::ValueRef>,
}

#[derive(Clone)]
pub(crate) enum Parameter {
    Query(String, Projection),
    Exclusive(String, Exclusive),
    Random(String),
    /// The type of phase a rule reads, which its scene has to go through.
    Phase(String, TypeId, &'static str),
    Family,
    Keep,
    Space,
    Space3d,
    Input(String, crate::input::frame::Map, bool),
    Character(String, Column, bool),
    CharacterIdentity(String),
    SpawnIdentity(String),
    GlyphIdentity(String),
    #[cfg(feature = "multiplayer")]
    ConfirmedOnly(&'static str),
    /// The records a rule reads.
    Content(TypeId),
    /// The events a rule reads, which a trace counts.
    Events(String, TypeId, &'static str),
}

impl Parameter {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Query(name, _)
            | Self::Exclusive(name, _)
            | Self::Random(name)
            | Self::Phase(name, ..)
            | Self::Input(name, ..)
            | Self::Character(name, ..)
            | Self::CharacterIdentity(name)
            | Self::SpawnIdentity(name)
            | Self::GlyphIdentity(name) => name,
            Self::Family => "Family",
            Self::Keep => "Keep",
            Self::Content(_) => "Content",
            Self::Space => "Space2d",
            Self::Space3d => "Space3d",
            #[cfg(feature = "multiplayer")]
            Self::ConfirmedOnly(name) => name,
            Self::Events(name, ..) => name,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Signature(
    pub(crate) Vec<Parameter>,
    pub(crate) Vec<crate::input::command::CommandReader>,
    pub(crate)  Vec<(
        crate::runtime::image::ValueKind,
        u128,
        TypeId,
        &'static str,
        crate::runtime::image::ReadValue,
    )>,
);

impl Signature {
    pub(crate) fn random_parameter(&self) -> Option<&str> {
        self.0.iter().find_map(|parameter| {
            if let Parameter::Random(name) = parameter {
                Some(name.as_str())
            } else {
                None
            }
        })
    }

    pub(crate) fn loan_types(&self) -> Vec<TypeId> {
        let mut types = Vec::new();
        for parameter in &self.0 {
            if let Parameter::Query(_, projection) = parameter {
                for item in &projection.access {
                    if !types.contains(&item.column.type_id) {
                        types.push(item.column.type_id);
                    }
                }
            }
        }
        if self.reads_family() {
            for id in [TypeId::of::<Transform2d>(), TypeId::of::<Transform3d>()] {
                if !types.contains(&id) {
                    types.push(id);
                }
            }
        }
        types
    }

    fn reads_family(&self) -> bool {
        self.0
            .iter()
            .any(|parameter| matches!(parameter, Parameter::Family))
            || crate::entity::contains_entities(self)
    }

    /// Whether a rule moves things, so that the paths it gives them are kept.
    pub(crate) fn writes_transforms(&self) -> bool {
        let keys = [
            Column::of::<Transform2d>().key,
            Column::of::<Transform3d>().key,
        ];
        self.0.iter().any(|parameter| match parameter {
            Parameter::Query(_, projection) => projection
                .access
                .iter()
                .any(|access| access.write && keys.contains(&access.column.key)),
            Parameter::Character(_, column, write) => *write && keys.contains(&column.key),
            _ => false,
        })
    }

    pub(crate) fn reads_space(&self) -> bool {
        self.0
            .iter()
            .any(|parameter| matches!(parameter, Parameter::Space))
    }

    pub(crate) fn uses_space3d(&self) -> bool {
        self.0
            .iter()
            .any(|parameter| matches!(parameter, Parameter::Space3d))
            || crate::level3d::edits(self)
    }

    pub(crate) fn needs_entities(&self) -> bool {
        self.0.iter().any(|parameter| {
            matches!(
                parameter,
                Parameter::Query(..) | Parameter::Family | Parameter::Space | Parameter::Space3d
            )
        }) || crate::level::edits(self)
            || crate::entity::contains_entities(self)
            || crate::player::mutates_roster(self)
    }

    pub(crate) fn checks_entity_overlap(&self) -> bool {
        let mut queries = self.0.iter().filter_map(|parameter| {
            if let Parameter::Query(_, projection) = parameter {
                Some(projection)
            } else {
                None
            }
        });
        while let Some(left) = queries.next() {
            if queries
                .clone()
                .any(|right| overlapping(&left.access, &right.access, false, |_| true).is_some())
            {
                return true;
            }
        }
        false
    }

    pub(crate) fn validate(
        &self,
        rule: &str,
        resources: &[TypeId],
        scene: Option<&crate::scene::SceneNames>,
    ) -> Result {
        let scene_value = scene.map(|scene| scene.id);
        for (index, param) in self.0.iter().enumerate() {
            match param {
                Parameter::Query(name, projection) => {
                    if let Some(column) =
                        overlapping(&projection.access, &projection.access, true, |_| true)
                    {
                        return Err(Error::refused(
                            "T0202",
                            format!("{rule}, {name}"),
                            format!("{} is accessed twice and one access writes", column.name),
                            "Drop the duplicate component access.",
                        ));
                    }
                }
                Parameter::Exclusive(name, access) => {
                    if access.kind == Kind::Resource
                        && access.needed
                        && !(resources.contains(&access.id)
                            || !access.write && scene_value == Some(access.id))
                    {
                        return Err(Error::refused(
                            "T0201",
                            format!("{rule}, {name}"),
                            format!("resource {} has no provider", access.name),
                            super::params::provide_hint(access.id),
                        ));
                    }
                    for other in &self.0[..index] {
                        if let Parameter::Exclusive(_, earlier) = other
                            && earlier.kind == access.kind
                            && earlier.id == access.id
                            && (earlier.write || access.write)
                        {
                            return Err(Error::refused(
                                "T0203",
                                format!("{rule}, {} and {name}", other.name()),
                                format!("both parameters reach {} and one writes", access.name),
                                "Drop one access or use one parameter for both operations.",
                            ));
                        }
                    }
                }
                Parameter::Phase(name, kind, phase) => {
                    let runs = scene.and_then(|scene| scene.phase_values.first());
                    if runs.is_none_or(|first| first.id() != *kind) {
                        return Err(crate::scene::check::no_phase(rule, name, phase));
                    }
                }
                Parameter::Character(name, column, write) => {
                    if let Some(earlier) = self.0[..index].iter().find(|other| {
                        matches!(other,
                        Parameter::Character(_, other, earlier_write)
                        if other.key == column.key && (*write || *earlier_write))
                    }) {
                        return Err(Error::refused(
                            "T0236",
                            format!("{rule}, {} and {name}", earlier.name()),
                            format!(
                                "both parameters reach character component {} and one writes",
                                column.name
                            ),
                            "Drop one access or use one parameter for both operations.",
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn columns(&self) -> Vec<(Column, AccessMode)> {
        let mut columns: Vec<(Column, AccessMode)> = Vec::new();
        let mut insert = |column: Column, write: bool| {
            let mode = if write {
                AccessMode::Write
            } else {
                AccessMode::Read
            };
            if let Some((_, current)) = columns
                .iter_mut()
                .find(|(existing, _)| existing.key == column.key)
            {
                if write {
                    *current = mode;
                }
            } else {
                columns.push((column, mode));
            }
        };
        for parameter in &self.0 {
            match parameter {
                Parameter::Exclusive(_, access) => {
                    if let Some(column) = access.column {
                        insert(column, access.write);
                    }
                }
                Parameter::Query(_, data) => {
                    for item in &data.access {
                        insert(item.column, item.write);
                    }
                    for &column in data.present.iter().chain(&data.absent) {
                        insert(column, false);
                    }
                }
                Parameter::Family => {
                    insert(Column::of::<Transform2d>(), false);
                    insert(Column::of::<Transform3d>(), false);
                }
                Parameter::Space => {
                    insert(Column::of::<crate::Collider2d>(), false);
                    insert(Column::of::<Transform2d>(), false);
                    insert(Column::of::<Transform3d>(), false);
                }
                Parameter::Space3d => {
                    insert(Column::of::<crate::Collider3d>(), false);
                    insert(Column::of::<Transform3d>(), false);
                }
                Parameter::Character(_, column, write) => insert(*column, *write),
                Parameter::Random(_)
                | Parameter::Phase(..)
                | Parameter::Keep
                | Parameter::Input(..)
                | Parameter::CharacterIdentity(_)
                | Parameter::SpawnIdentity(_)
                | Parameter::GlyphIdentity(_) => {}
                #[cfg(feature = "multiplayer")]
                Parameter::ConfirmedOnly(_) => {}
                Parameter::Events(..) | Parameter::Content(_) => {}
            }
        }
        columns
    }

    /// The resources that come with this signature's rule.
    pub(crate) fn provided(&self) -> impl Iterator<Item = crate::runtime::ValueRef> + '_ {
        self.0.iter().filter_map(|parameter| match parameter {
            Parameter::Exclusive(_, access) => (access.provided)(),
            _ => None,
        })
    }

    pub(crate) fn action_maps(&self) -> impl Iterator<Item = crate::input::frame::Map> + '_ {
        self.0.iter().filter_map(|parameter| match parameter {
            Parameter::Input(_, map, _) => Some(*map),
            _ => None,
        })
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn prediction_resources(&self) -> impl Iterator<Item = TypeId> + '_ {
        self.0.iter().filter_map(|parameter| match parameter {
            Parameter::Exclusive(_, access) if access.kind == Kind::Resource => Some(access.id),
            _ => None,
        })
    }

    #[cfg(feature = "multiplayer")]
    /// What in this keeps a control function from being run on a copy of its own character alone, which is all a
    /// guest plays ahead of the host in a world too large to play ahead whole. `None` when nothing does.
    pub(crate) fn needs_the_world(&self) -> Option<&str> {
        self.0.iter().find_map(|parameter| {
            Some(match parameter {
                Parameter::Query(..) => "Query or Single",
                Parameter::Input(_, _, false) => "Inputs",
                Parameter::Exclusive(_, access) => match (access.kind, access.write) {
                    (Kind::Resource, false) | (Kind::EventWriter, _) => return None,
                    (Kind::Resource, true) => "ResMut",
                    (Kind::Writer, _) => access.name,
                },
                Parameter::Family
                | Parameter::Space
                | Parameter::Space3d
                | Parameter::Keep
                | Parameter::ConfirmedOnly(_)
                | Parameter::SpawnIdentity(_)
                | Parameter::GlyphIdentity(_) => parameter.name(),
                // What a body does depends on every other that it touches.
                Parameter::Character(_, column, _) if column.rigid.is_some() => {
                    column.name.rsplit("::").next().unwrap_or_default()
                }
                Parameter::Input(_, _, true)
                | Parameter::Character(..)
                | Parameter::CharacterIdentity(_)
                | Parameter::Phase(..)
                | Parameter::Events(..)
                | Parameter::Content(_)
                | Parameter::Random(_) => return None,
            })
        })
    }

    pub(crate) fn validate_route(&self, rule: &str, route: &str) -> Result {
        for parameter in &self.0 {
            if matches!(parameter, Parameter::Keep) && !matches!(route, "save capture" | "game.run")
            {
                return Err(Error::invalid(
                    rule,
                    "Keep is only available to a save capture",
                ));
            }

            let expected = match parameter {
                Parameter::Character(..)
                | Parameter::CharacterIdentity(_)
                | Parameter::Input(_, _, true) => "control",
                Parameter::SpawnIdentity(_) => "spawn",
                Parameter::GlyphIdentity(_) => "glyph spawn",
                _ => continue,
            };
            if route != expected {
                if expected == "glyph spawn" {
                    return Err(Error::refused(
                        "T0610",
                        rule,
                        "Placed is only available to glyph spawns",
                        "Register this function in Tileset::spawns.",
                    ));
                }
                return Err(super::params::character_only(&format!(
                    "{rule}, {}",
                    parameter.name()
                )));
            }
        }
        Ok(())
    }

    pub(crate) fn validate_character(
        &self,
        rule: &str,
        player: crate::Player,
        entity: crate::Entity,
        disabled: bool,
        present: impl Fn(ComponentKey) -> bool,
    ) -> Result {
        for parameter in &self.0 {
            let Parameter::Character(name, column, write) = parameter else {
                continue;
            };
            if !present(column.key) {
                return Err(Error::refused(
                    "T0234",
                    format!("{rule}, {name}, {player:?}, entity {entity}"),
                    format!("the character lacks {}", column.name),
                    "Spawn or possess a character with the control function's components.",
                ));
            }
            for other in &self.0 {
                let Parameter::Query(query, projection) = other else {
                    continue;
                };
                if projection.matches(disabled, &present)
                    && projection
                        .access
                        .iter()
                        .any(|item| item.column.key == column.key && (*write || item.write))
                {
                    return Err(Error::refused(
                        "T0237",
                        format!("{rule}, {query}, {player:?}, entity {entity}"),
                        format!(
                            "the query reaches its own character's {} and one access writes",
                            column.name
                        ),
                        "Use a filter that excludes this character or drop one access.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn validate_entity(
        &self,
        rule: &str,
        entity: crate::Entity,
        disabled: bool,
        present: impl Fn(ComponentKey) -> bool,
    ) -> Result {
        self.validate_projection(rule, || format!("entity {entity}"), disabled, present)
    }

    pub(crate) fn validate_projection(
        &self,
        rule: &str,
        target: impl Fn() -> String,
        disabled: bool,
        present: impl Fn(ComponentKey) -> bool,
    ) -> Result {
        for (index, left) in self.0.iter().enumerate() {
            let Parameter::Query(left_name, left) = left else {
                continue;
            };
            for right in &self.0[..index] {
                let Parameter::Query(right_name, right) = right else {
                    continue;
                };
                if let Some(column) = overlapping(&left.access, &right.access, false, |column| {
                    present(column.key)
                }) && left.matches(disabled, &present)
                    && right.matches(disabled, &present)
                {
                    return Err(Error::refused(
                        "T0303",
                        format!("{rule}, {right_name} and {left_name}"),
                        format!("both reach {} on {} and one writes", column.name, target()),
                        "Change the query projections or match disjoint sets of entities.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn accesses(columns: &[(Column, AccessMode)]) -> Vec<Access> {
        columns
            .iter()
            .map(|&(column, mode)| Access {
                key: AccessKey::Component(column.key),
                mode,
            })
            .collect()
    }
}

/// One thing a query asks of an entity, and how many live entities fail it.
#[cfg(feature = "dev")]
pub(crate) struct Requirement {
    /// The requirement as the rule writes it, such as `With<Frozen>`.
    pub(crate) text: String,
    /// The requirement as a statement about the entities that fail it.
    pub(crate) failing: String,
    /// Live entities that fail it.
    pub(crate) excluded: usize,
    /// Live entities that fail it and nothing else.
    pub(crate) alone: usize,
}

/// How many live entities a query matched, and what kept the others out.
#[cfg(feature = "dev")]
pub(crate) struct Matches {
    pub(crate) matched: usize,
    pub(crate) entities: usize,
    pub(crate) requirements: Vec<Requirement>,
}

#[cfg(feature = "dev")]
impl Matches {
    /// The requirements that kept entities out, the likeliest cause first.
    pub(crate) fn blame(&self) -> Vec<&Requirement> {
        let mut rows: Vec<_> = self.requirements.iter().collect();
        rows.retain(|row| row.excluded > 0);
        rows.sort_by_key(|row| std::cmp::Reverse((row.alone, row.excluded)));
        rows
    }
}

impl Projection {
    /// Count the live entities this query matches and what each requirement keeps out.
    #[cfg(feature = "dev")]
    pub(crate) fn matches_in(
        &self,
        world: &thrum_core::sim::WorldRead<'_>,
        entities: &[(crate::Entity, thrum_core::Handle)],
        disabled: impl Fn(crate::Entity) -> bool,
    ) -> Matches {
        let required = self.access.iter().filter(|item| item.required);
        let columns: Vec<_> = required
            .map(|item| (if item.write { "&mut " } else { "&" }, item.column, true))
            .chain(self.present.iter().map(|&column| ("With", column, true)))
            .chain(self.absent.iter().map(|&column| ("Without", column, false)))
            .collect();
        let mut requirements: Vec<_> = columns
            .iter()
            .map(|(form, column, wanted)| {
                let name = crate::dev::short_type(column.name);
                let text = if form.starts_with('&') {
                    format!("{form}{name}")
                } else {
                    format!("{form}<{name}>")
                };
                let verb = if *wanted { "without" } else { "with" };
                (text, format!("{verb} {name}"))
            })
            .chain((self.visibility != 3).then(|| {
                if self.visibility & 1 != 0 {
                    ("enabled".to_owned(), "disabled".to_owned())
                } else {
                    ("Disabled".to_owned(), "not disabled".to_owned())
                }
            }))
            .map(|(text, failing)| Requirement {
                text,
                failing,
                excluded: 0,
                alone: 0,
            })
            .collect();
        let mut matched = 0;
        for &(entity, handle) in entities {
            let seen = self.visibility & if disabled(entity) { 2 } else { 1 } != 0;
            let failed: Vec<_> = columns
                .iter()
                .map(|(_, column, wanted)| world.has_component(handle, column.key) != *wanted)
                .chain((self.visibility != 3).then_some(!seen))
                .enumerate()
                .filter_map(|(index, failed)| failed.then_some(index))
                .collect();
            for &index in &failed {
                requirements[index].excluded += 1;
            }
            match failed.as_slice() {
                [] => matched += 1,
                [only] => requirements[*only].alone += 1,
                _ => {}
            }
        }
        Matches {
            matched,
            entities: entities.len(),
            requirements,
        }
    }

    fn matches(&self, disabled: bool, present: &impl Fn(ComponentKey) -> bool) -> bool {
        self.visibility & if disabled { 2 } else { 1 } != 0
            && self
                .access
                .iter()
                .all(|item| !item.required || present(item.column.key))
            && self.present.iter().all(|column| present(column.key))
            && self.absent.iter().all(|column| !present(column.key))
    }
}

fn overlapping(
    left: &[AccessColumn],
    right: &[AccessColumn],
    same: bool,
    matches: impl Fn(Column) -> bool,
) -> Option<Column> {
    for (index, left) in left.iter().enumerate() {
        let right = if same { &right[..index] } else { right };
        for right in right {
            if left.column.key == right.column.key
                && (left.write || right.write)
                && matches(left.column)
            {
                return Some(left.column);
            }
        }
    }
    None
}

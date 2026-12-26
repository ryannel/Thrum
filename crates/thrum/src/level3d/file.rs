//! A level that a modelling program saved, as a scene takes it: which layer its models are solid
//! on, which objects are spawned as prefabs, and which are left out.
//!
//! What stands where is read from the program's table of its files ([`crate::scenery`]), so a save
//! in the modelling program needs no Rust. [`bring`] holds the world to what the file says.

use std::{
    marker::PhantomData,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
};

use thrum_core::profile::Digest;
use thrum_scenery::{Kind, Lamp, Level, LevelModel, Place, Thing, Value, Wish};

use super::{Feel, Solid};
use crate::{
    __derive::{ContentField, ContentInput, WritableComponent},
    Camera3d, Collider3d, Data, Light3d, Mark, Model, ModelAsset, Prefab, Result, SolidLayer,
    Transform3d, Vec3,
    data::{DataWriter, names, schema_id},
    frame::model::Name,
    made::Made,
    prefab::{self, FieldTweak, Prepared},
    scenery,
    transform::Rot3,
};

mod bring;
mod check;
mod held;

use check::PREFAB;
use held::Held;

pub(crate) use bring::{FromFile, Known, Standing, Taken, bring_in, stands};

/// A level of the asset catalog, such as `art::VILLAGE` for `assets/village.level.glb`.
///
/// ```
/// use thrum::prelude::*;
/// const VILLAGE: LevelAsset = LevelAsset::new("village");
/// const WALLS: Layer = Layer::new("walls");
/// fn village(scene: &mut Scene) { scene.level(VILLAGE, WALLS); }
/// ```
#[derive(Data, Copy)]
pub struct LevelAsset {
    pub(crate) name: Name,
}

impl LevelAsset {
    /// Name a level of the asset catalog. The catalog writes this.
    ///
    /// ```
    /// const VILLAGE: thrum::LevelAsset = thrum::LevelAsset::new("village");
    /// ```
    pub const fn new(name: &'static str) -> Self {
        Self {
            name: Name {
                id: schema_id(name, &[]),
                label: Some(name),
            },
        }
    }
}

/// A camera that a level file holds, such as `art::village::OVERVIEW`.
///
/// ```
/// use thrum::prelude::*;
/// const OVERVIEW: LevelCamera = LevelCamera::new("village", "Overview");
/// fn village(scene: &mut Scene) { scene.camera(OVERVIEW); }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct LevelCamera {
    level: &'static str,
    name: &'static str,
}

impl LevelCamera {
    /// Name a camera of a level file. The catalog writes this.
    ///
    /// ```
    /// const OVERVIEW: thrum::LevelCamera = thrum::LevelCamera::new("village", "Overview");
    /// ```
    pub const fn new(level: &'static str, name: &'static str) -> Self {
        Self { level, name }
    }

    /// The camera where the file has it, looking where it looks there.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const OVERVIEW: LevelCamera = LevelCamera::new("village", "Overview");
    /// fn wide(scene: &mut Scene) { scene.camera(OVERVIEW.camera().fov(70.0)); }
    /// ```
    pub fn camera(self) -> Camera3d {
        let level = scenery::level(schema_id(self.level, &[]));
        let found = level.as_ref().and_then(|level| {
            let mut things = level.things.iter();
            things.find_map(|thing| match thing.kind {
                Kind::Camera { tall, near } if plain(&thing.name) == self.name => {
                    Some((thing.place, tall, near))
                }
                _ => None,
            })
        });
        let Some((place, tall, near)) = found else {
            log::warn!(
                "the level {:?} has no camera {:?} now; run thrum check --cook",
                self.level,
                self.name
            );
            return Camera3d::default();
        };
        let pose = posed(place, false);
        let ahead = (pose.position + pose.rotation.forward() * 10).f32();
        Camera3d::looking_at(pose.position.f32(), ahead)
            .fov(tall.to_degrees())
            .near(near.max(0.001))
    }
}

impl From<LevelCamera> for crate::SceneCamera {
    fn from(camera: LevelCamera) -> Self {
        Self::Deep(camera.camera())
    }
}

/// What a scene says of the objects of its level file, each said once for every object whose name
/// fits. `*` stands for any letters, and the number that Blender puts after a copy's name, as in
/// `House.003`, need not be written.
///
/// ```
/// use thrum::prelude::*;
/// const VILLAGE: LevelAsset = LevelAsset::new("village");
/// const WALLS: Layer = Layer::new("walls");
/// const GROUND: Layer = Layer::new("ground");
/// #[derive(Component)] struct Chest { gold: u32 }
/// fn village(scene: &mut Scene, chest: Prefab) {
///     scene
///         .level(VILLAGE, WALLS)
///         .layer("Street*", GROUND)
///         .look_only("Ivy*")
///         .leave_out("Reference*")
///         .spawns("Chest*", chest)
///         .property("gold", |chest: &mut Chest, gold: u32| chest.gold = gold);
/// }
/// ```
pub struct LevelFile<'s> {
    pub(crate) plan: &'static Plan,
    /// The scene is being written while its file is spoken of.
    pub(crate) scene: PhantomData<&'s mut ()>,
}

impl LevelFile<'_> {
    fn says(&self) -> MutexGuard<'_, Says> {
        self.plan.says()
    }

    fn wish(self, names: &str, wish: Wished) -> Self {
        self.says().wishes.push((names.to_owned(), wish));
        self
    }

    /// Put the objects whose names fit, and what hangs under them, on another layer.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const ICE: Layer = Layer::new("ice");
    /// fn pond(file: LevelFile) { file.layer("Pond*", ICE.friction(0.02)); }
    /// ```
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each saying takes effect even when it ends the chain"
    )]
    pub fn layer(self, names: &str, layer: impl Into<SolidLayer>) -> Self {
        self.wish(names, Wished::Layer(layer.into()))
    }

    /// Draw the objects whose names fit, and what hangs under them, and let everything through them.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn overgrown(file: LevelFile) { file.look_only("Ivy*"); }
    /// ```
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each saying takes effect even when it ends the chain"
    )]
    pub fn look_only(self, names: &str) -> Self {
        self.wish(names, Wished::LookOnly)
    }

    /// Leave out the objects whose names fit, and what hangs under them.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn clean(file: LevelFile) { file.leave_out("Reference*"); }
    /// ```
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each saying takes effect even when it ends the chain"
    )]
    pub fn leave_out(self, names: &str) -> Self {
        self.wish(names, Wished::LeaveOut)
    }

    /// Spawn this prefab for each object whose name fits, where the object stands and turned as it
    /// is. An object that is a model becomes the entity's [`Model`], if the prefab has none, and a lamp
    /// its [`Light3d`]. What hangs under the object is spawned with it as parts of the entity, each a
    /// [`Part`](crate::Part) by its name. The entity is as solid as all of them look, if the prefab has no
    /// [`Collider3d`]. With a [`Body3d`](crate::Body3d) in the prefab it falls, rolls and stacks.
    ///
    /// An object with a property `prefab` in Blender is spawned as the prefab of that name.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn guarded(file: LevelFile, guard: Prefab) { file.spawns("Guard*", guard); }
    /// ```
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each saying takes effect even when it ends the chain"
    )]
    pub fn spawns(self, names: &str, prefab: Prefab) -> Self {
        self.says().spawns.push((names.to_owned(), prefab));
        self
    }

    /// Give a property that objects have in Blender to the entities spawned for them. One without the
    /// property keeps what its prefab says.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Guard { courage: Num }
    /// fn brave(file: LevelFile) {
    ///     file.property("courage", |guard: &mut Guard, courage: Num| guard.courage = courage);
    /// }
    /// ```
    #[expect(
        clippy::return_self_not_must_use,
        reason = "each saying takes effect even when it ends the chain"
    )]
    pub fn property<T: WritableComponent, V: ContentField>(
        self,
        name: &str,
        give: impl Fn(&mut T, V) + Send + Sync + 'static,
    ) -> Self {
        let give = Arc::new(give);
        self.says().properties.push(Property {
            name: name.to_owned(),
            component: crate::names::type_name::<T>(),
            check: |value| read::<V>(value).map(|_| ()),
            held: |prefab| prefab.get::<T>().is_some(),
            tweak: Box::new(move |value| {
                let (give, value) = (Arc::clone(&give), value.clone());
                Box::new(prefab::tweak(move |own: &mut T| {
                    if let Ok(value) = read::<V>(&value) {
                        give(own, value);
                    }
                }))
            }),
        });
        self
    }
}

/// Read a property as the type that takes it. Blender writes a tick box as a number in some
/// versions, and the name of a variant as words.
fn read<V: ContentField>(value: &Value) -> Result<V> {
    let mut texts = vec![ron(value)];
    match value {
        Value::Words(words) => texts.push(words.clone()),
        Value::Whole(whole @ 0..=1) => texts.push((*whole == 1).to_string()),
        _ => {}
    }
    let mut read = texts.iter().map(|text| V::decode(ContentInput::new(text)));
    let first = read.next().expect("one text at least");
    first.or_else(|error| read.find_map(Result::ok).ok_or(error))
}

/// A property as a record writes it.
fn ron(value: &Value) -> String {
    let joined = |parts: Vec<String>| parts.join(", ");
    match value {
        Value::Bool(is) => is.to_string(),
        Value::Whole(whole) => whole.to_string(),
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Blender holds a property as an f32 and writes the digits of an f64"
        )]
        Value::Number(number) => format!("{:?}", *number as f32),
        Value::Words(words) => format!("{words:?}"),
        Value::List(list) => format!("[{}]", joined(list.iter().map(ron).collect())),
        Value::Group(group) => {
            let fields = group
                .iter()
                .map(|(name, value)| format!("{name}: {}", ron(value)));
            format!("({})", joined(fields.collect()))
        }
    }
}

#[derive(Clone, Copy)]
enum Wished {
    Layer(SolidLayer),
    LookOnly,
    LeaveOut,
}

type Given = Box<dyn FieldTweak + Send + Sync>;

/// A property that a component takes.
struct Property {
    name: String,
    component: &'static str,
    /// Whether the type that takes it can read a value.
    check: fn(&Value) -> Result,
    /// Whether a prefab has the component.
    held: fn(&Prepared) -> bool,
    tweak: Box<dyn Fn(&Value) -> Given + Send + Sync>,
}

/// What a scene says of its file.
struct Says {
    wishes: Vec<(String, Wished)>,
    spawns: Vec<(String, Prefab)>,
    properties: Vec<Property>,
    /// The file as it was when it was last looked at, and one number for what the scene takes.
    known: Option<(Weak<Level>, u64)>,
}

/// A scene's level file, with what the scene says of it.
pub(crate) struct Plan {
    pub(crate) level: LevelAsset,
    layer: SolidLayer,
    pub(crate) made: Made,
    /// The code that the scene is of, whose prefabs the file names. A program holds two of one game
    /// when it reads its code again.
    library: usize,
    says: Mutex<Says>,
}

/// A model, a lamp or an unseen shape of a file, as the level holds it.
struct Part {
    from: FromFile,
    solid: Solid,
    feel: Feel,
}

/// An object that is spawned.
struct Spawned {
    object: u64,
    name: String,
    /// One number for where it stands, and one for everything else.
    place: u64,
    rest: u64,
    pose: Transform3d,
    model: Option<Model>,
    light: Option<Light3d>,
    /// What hangs under it.
    held: Vec<Held>,
    /// The layer that it is solid on, and by what.
    on: Option<SolidLayer>,
    solids: held::Solids,
    /// How solid it is with what hangs under it, for a prefab that says nothing of it.
    collider: Option<Collider3d>,
    prefab: Prefab,
    values: Vec<(String, Value)>,
}

/// Everything a scene takes from its file.
#[derive(Default)]
pub(crate) struct Objects {
    /// One number for all of it.
    print: u64,
    parts: Vec<Part>,
    spawned: Vec<Spawned>,
    marks: Vec<(Mark, Transform3d)>,
}

impl Plan {
    pub(crate) fn new(level: LevelAsset, layer: SolidLayer, made: Made) -> Self {
        Self {
            level,
            layer,
            made,
            library: crate::library::current(),
            says: Mutex::new(Says {
                wishes: Vec::new(),
                spawns: Vec::new(),
                properties: Vec::new(),
                known: None,
            }),
        }
    }

    fn says(&self) -> MutexGuard<'_, Says> {
        self.says.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the scene takes from the file as it is now.
    fn objects(&self) -> Objects {
        let level = scenery::level(self.level.name.id).unwrap_or_default();
        self.sorted(&self.says(), &level)
    }

    fn sorted(&self, says: &Says, level: &Level) -> Objects {
        crate::library::with_set(self.library, || says.sorted(level, self.layer))
    }

    /// One number for all of that. A tick asks for it.
    fn print(&self) -> u64 {
        let level = scenery::level(self.level.name.id).unwrap_or_default();
        let mut says = self.says();
        if let Some((known, print)) = &says.known
            && known.as_ptr() == Arc::as_ptr(&level)
        {
            return *print;
        }
        let print = self.sorted(&says, &level).print;
        says.known = Some((Arc::downgrade(&level), print));
        print
    }

    /// How many pieces a scene keeps room for: those the file has, and more, so that few saves of it
    /// need a scene made anew.
    pub(crate) fn places(&self) -> usize {
        let level = scenery::level(self.level.name.id).unwrap_or_default();
        let pieces = |thing: &&Thing| !matches!(thing.kind, Kind::Mark | Kind::Camera { .. });
        let count = level.things.iter().filter(pieces).count() + 1;
        (count + count / 4 + 32).next_multiple_of(64)
    }

    /// The models that a picture of the level needs.
    pub(crate) fn models(&self) -> Vec<ModelAsset> {
        let level = scenery::level(self.level.name.id);
        let level = level.iter().flat_map(|level| &level.models);
        level.filter(|model| model.drawn).map(asset).collect()
    }
}

impl Says {
    /// The last wish for an object, or for what it hangs under.
    fn wish(&self, thing: &Thing) -> Option<Wished> {
        let fitting = |(names, _): &&(String, Wished)| {
            let own = std::iter::once(&thing.name).chain(&thing.under);
            own.into_iter().any(|name| fits(names, name))
        };
        let wish = self.wishes.iter().rev().find(fitting);
        wish.map(|&(_, wish)| wish)
    }

    /// What an object is spawned as. Its own property comes before the scene's names.
    fn prefab(&self, thing: &Thing) -> std::result::Result<Option<Prefab>, String> {
        let own = thing.values.iter().find(|(name, _)| name == PREFAB);
        if let Some((_, value)) = own {
            let Value::Words(name) = value else {
                return Err(format!(
                    "its property prefab is {}, and no name",
                    ron(value)
                ));
            };
            return Prefab::<()>::content_name(name).map(Some);
        }
        let mut spawns = self.spawns.iter().rev();
        let found = spawns.find(|(names, _)| fits(names, &thing.name));
        Ok(found.map(|&(_, prefab)| prefab))
    }

    /// Work out what each object of a file is to the scene.
    fn sorted(&self, level: &Level, layer: SolidLayer) -> Objects {
        let mut objects = Objects::default();
        let mut whole = Digest::default();
        let mut names = std::collections::HashMap::<&str, u64>::new();
        let mut families = held::Families::default();
        for thing in &level.things {
            let count = names.entry(&thing.name).or_default();
            let object = print(|digest| {
                digest.bytes(level.name.as_bytes());
                digest.bytes(b"/");
                digest.bytes(thing.name.as_bytes());
                digest.bytes(&count.to_le_bytes());
            });
            *count += 1;
            let wish = self.wish(thing);
            if matches!(wish, Some(Wished::LeaveOut)) {
                continue;
            }
            let on = match wish {
                Some(Wished::Layer(layer)) => Some(layer),
                Some(Wished::LookOnly) => None,
                _ => Some(layer),
            };
            // A property that names no prefab is refused before the scene is entered.
            let with_it = if let Ok(Some(prefab)) = self.prefab(thing) {
                families.is_spawned(thing, objects.spawned.len());
                let own = spawned(thing, level, object, prefab, &self.properties);
                objects.spawned.push(Spawned { on, ..own });
                objects.spawned.last_mut()
            } else if let Some(way) = families.above(thing) {
                // It goes where the object above it goes. A shape that is only solid is that one's.
                let own = &mut objects.spawned[way.root];
                let unseen = matches!(
                    &thing.kind,
                    Kind::Model {
                        solid: Wish::Unseen,
                        ..
                    }
                );
                if !unseen && !matches!(thing.kind, Kind::Camera { .. }) {
                    families.hang(thing, level, way, (own.pose, &mut own.held));
                }
                Some(own)
            } else {
                None
            };
            if let Some(own) = with_it {
                if on.is_some() {
                    own.solids.take(thing, level, own.pose);
                }
                if !matches!(thing.kind, Kind::Mark) {
                    continue;
                }
            }
            let solid = match &thing.kind {
                Kind::Mark => {
                    let mark = plain(&thing.name);
                    names::keep(schema_id(mark, &[]), mark);
                    let pose = posed(thing.place, true);
                    whole.bytes(&print_of(&(Mark::from_name(mark), pose)).to_le_bytes());
                    objects.marks.push((Mark::from_name(mark), pose));
                    continue;
                }
                Kind::Camera { .. } => continue,
                Kind::Lamp(lamp) => Solid::Lamp(light(lamp), posed(thing.place, true)),
                Kind::Model { model, solid } => {
                    let Some(own) = level.models.get(*model as usize) else {
                        continue;
                    };
                    let mut model = stretched(asset(own), thing.place);
                    let mut on = on.map(|on| on.layer);
                    match solid {
                        Wish::AsItLooks => {}
                        Wish::Box => model = model.as_box(),
                        Wish::Nothing => on = None,
                        Wish::Unseen => model.stance.unseen = true,
                    }
                    if on.is_none() && model.stance.unseen {
                        continue;
                    }
                    Solid::Model(model, posed(thing.place, false), on)
                }
            };
            let feel = on.map(|on| on.feel).filter(|_| solid.layer().is_some());
            let feel = feel.unwrap_or_default();
            let print = print(|digest| {
                solid.write(&mut DataWriter::new(digest));
                feel.write(&mut DataWriter::new(digest));
            });
            whole.bytes(&object.to_le_bytes());
            whole.bytes(&print.to_le_bytes());
            objects.parts.push(Part {
                from: FromFile { object, print },
                solid,
                feel,
            });
        }
        for own in &mut objects.spawned {
            own.stand();
            for number in [own.object, own.place, own.rest] {
                whole.bytes(&number.to_le_bytes());
            }
        }
        objects.print = whole.finish();
        objects
    }
}

impl Spawned {
    /// Make it as solid as it is with everything under it, on its layer.
    fn stand(&mut self) {
        let collider = self.solids.collider().zip(self.on);
        self.collider = collider.map(|(collider, on)| collider.on(on.layer));
        self.rest ^= held::number(&self.held, self.collider.as_ref()).rotate_left(1);
    }
}

fn spawned(
    thing: &Thing,
    level: &Level,
    object: u64,
    prefab: Prefab,
    properties: &[Property],
) -> Spawned {
    let (model, pose) = held::looks(thing, level);
    let light = match &thing.kind {
        Kind::Lamp(lamp) => Some(light(lamp)),
        _ => None,
    };
    let taken = |name: &String| properties.iter().any(|taker| taker.name == *name);
    let values: Vec<_> = thing
        .values
        .iter()
        .filter(|(name, _)| taken(name))
        .cloned()
        .collect();
    let rest = print(|digest| {
        digest.bytes(&prefab.kept_key().to_le_bytes());
        if let Some(model) = &model {
            model.write(&mut DataWriter::new(digest));
        }
        if let Some(light) = &light {
            light.write(&mut DataWriter::new(digest));
        }
        for (name, value) in &values {
            digest.bytes(name.as_bytes());
            digest.bytes(ron(value).as_bytes());
        }
    });
    Spawned {
        object,
        name: thing.name.clone(),
        place: print_of(&pose),
        rest,
        pose,
        model,
        light,
        held: Vec::new(),
        on: None,
        solids: held::Solids::default(),
        collider: None,
        prefab,
        values,
    }
}

fn print(write: impl FnOnce(&mut Digest<'_>)) -> u64 {
    let mut digest = Digest::default();
    write(&mut digest);
    digest.finish()
}

fn print_of(value: &impl Data) -> u64 {
    print(|digest| value.write(&mut DataWriter::new(digest)))
}

/// An object's name without the number that Blender gives a copy.
fn plain(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((own, number))
            if !own.is_empty()
                && number.len() >= 3
                && number.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            own
        }
        _ => name,
    }
}

/// Whether an object's name, or that name without its number, fits a pattern.
fn fits(pattern: &str, name: &str) -> bool {
    fn all(pattern: &[u8], name: &[u8]) -> bool {
        match (pattern.split_first(), name.split_first()) {
            (None, None) => true,
            (Some((b'*', rest)), _) => {
                all(rest, name)
                    || name
                        .split_first()
                        .is_some_and(|(_, name)| all(pattern, name))
            }
            (Some((own, pattern)), Some((letter, name))) => own == letter && all(pattern, name),
            _ => false,
        }
    }
    [name, plain(name)]
        .iter()
        .any(|name| all(pattern.as_bytes(), name.as_bytes()))
}

fn alike(place: Place) -> bool {
    let [x, y, z] = place.size;
    (x - y).abs() < 1e-4 && (y - z).abs() < 1e-4
}

/// The place of a copy as its model is stretched for it: one that is larger on every side alike is as
/// large as its model, on an entity that is larger.
fn unstretched(place: Place) -> Place {
    if alike(place) {
        let size = [1.0; 3];
        Place { size, ..place }
    } else {
        place
    }
}

/// Where an object stands, and as large as it is if `scaled` and it is so on every side alike.
fn posed(place: Place, scaled: bool) -> Transform3d {
    let [x, y, z, w] = place.turn;
    let pose = Transform3d::from(scenery::place(place.at)).rotated(Rot3::from_quaternion(
        scenery::place([x, y, z]),
        crate::num(w),
    ));
    if scaled && alike(place) {
        pose.scaled(place.size[0])
    } else {
        pose
    }
}

fn asset(model: &LevelModel) -> ModelAsset {
    let id = schema_id(&model.name, &[]);
    names::keep(id, &model.name);
    ModelAsset {
        name: Name { id, label: None },
        low: scenery::place(model.low),
        high: scenery::place(model.high),
    }
}

/// A model as large as a copy of it is.
fn stretched(asset: ModelAsset, place: Place) -> Model {
    let mut model = Model::new(asset);
    let by = scenery::place(place.size);
    let own = model.size;
    model.size = Vec3 {
        x: own.x * by.x,
        y: own.y * by.y,
        z: own.z * by.z,
    };
    model
}

/// A lamp as strong as its file has it, and lighting as far as it is seen to.
fn light(lamp: &Lamp) -> Light3d {
    /// What a lamp without a range still gives where it ends, in lux. Less is not seen by day or
    /// under another lamp.
    const LEAST: f32 = 0.2;
    let reach = lamp.reach.unwrap_or_else(|| (lamp.candela / LEAST).sqrt());
    Light3d::from_file(
        {
            let [r, g, b] = lamp.color;
            crate::Color::rgb(r, g, b)
        },
        lamp.candela,
        reach.clamp(0.5, 100.0),
        lamp.cone,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layer, library, prefab::Declaration};

    fn mark(name: &str, values: &[(&str, &str)]) -> Thing {
        let values = values.iter();
        let words =
            |(name, value): &(&str, &str)| ((*name).to_owned(), Value::Words((*value).to_owned()));
        Thing {
            name: name.to_owned(),
            under: Vec::new(),
            place: Place::default(),
            kind: Kind::Mark,
            values: values.map(words).collect(),
        }
    }

    /// A game that is read again while it runs is a library of its own, and is started and stepped by
    /// a host that is none.
    #[test]
    fn a_prefab_that_the_file_names_is_the_one_of_the_scene_s_own_code() {
        static OWL: Declaration =
            Declaration::new("owl", module_path!(), "OWL", Prefab::<()>::__requirement());
        let set = library::begin_load();
        OWL.__register();
        library::end_load(set);
        let plan = library::with_set(set, || {
            Plan::new(
                LevelAsset::new("file-tests"),
                Layer::new("walls").into(),
                Made::here(),
            )
        });
        let level = Level {
            name: "file-tests".to_owned(),
            things: vec![mark("Perch", &[("prefab", "owl")])],
            ..Level::default()
        };
        let objects = plan.sorted(&plan.says(), &level);
        assert_eq!(objects.spawned.len(), 1);
        assert_eq!(objects.marks.len(), 1);
    }

    #[test]
    fn a_name_is_said_once_for_every_copy() {
        for (pattern, name) in [
            ("House*", "House.003"),
            ("House", "House.003"),
            ("House.003", "House.003"),
            ("*post", "Lamppost.012"),
            ("L*post", "Lamppost"),
            ("*", "Anything"),
        ] {
            assert!(fits(pattern, name), "{pattern} fits {name}");
        }
        for (pattern, name) in [
            ("House", "Houseboat"),
            ("House.003", "House.004"),
            ("", "House"),
        ] {
            assert!(!fits(pattern, name), "{pattern} fits no {name}");
        }
    }
}

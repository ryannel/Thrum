use std::{
    any::{Any, TypeId},
    collections::BTreeMap,
    marker::PhantomData,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use crate::{
    Data, Error, Result,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    names::type_name,
    rule::params::{Param, ParameterList, ReadContext, ReadOnly},
};

mod fields;
mod input;
pub use fields::{ContentField, FieldCheck, written};
pub use input::{ContentFields, ContentInput, ContentShape};

/// A record read by the rules. Derive this on the type stored in a RON file.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Content)]
/// struct Enemy { speed: Num }
/// ```
pub trait ContentType: ContentField {
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Content)] struct Enemy;
    /// assert_ne!(<Enemy as thrum::ContentType>::SCHEMA, 0);
    /// ```
    const SCHEMA: u128;

    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Content)] struct Enemy;
    /// assert!(thrum::ContentType::validate(&Enemy, &thrum::__derive::ContentCatalog::default()).is_ok());
    /// ```
    fn validate(&self, _: &Catalog) -> Result {
        Ok(())
    }
}

/// The stable name of a record of type `T`.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Content)] struct Enemy { speed: Num }
/// let _id = test_id::<Enemy>("bat");
/// ```
pub struct Id<T> {
    key: u128,
    marker: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    const fn new(name: &str) -> Self {
        Self {
            key: schema_id(name, &[]),
            marker: PhantomData,
        }
    }

    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// use thrum::__derive::IdDeclaration;
    /// #[derive(Content)] struct Enemy;
    /// let declaration = IdDeclaration::new::<Enemy>("bat", module_path!(), "BAT");
    /// assert_eq!(Id::<Enemy>::__declared(&declaration), test_id("bat"));
    /// ```
    pub const fn __declared(declaration: &IdDeclaration) -> Self {
        Self::new(declaration.name)
    }
}

impl<T> Copy for Id<T> {}
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}
impl<T> Eq for Id<T> {}
impl<T> std::fmt::Debug for Id<T> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_tuple("Id").field(&self.key).finish()
    }
}

impl<T: ContentType> Data for Id<T> {
    const SCHEMA: &'static str = "thrum::Id";
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[T::SCHEMA]);
    const MAX_ENCODED_BYTES: usize = 16;

    fn same_encoding(&self, other: &Self) -> bool {
        self == other
    }
    fn write(&self, out: &mut DataWriter<'_, '_>) {
        out.content_id(TypeId::of::<T>(), self.key);
        self.key.write(out);
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        self.key.dev_read()
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> Result<Self> {
        let key = u128::dev_decode(value)?;
        Ok(Self {
            key,
            marker: PhantomData,
        })
    }

    fn read(input: &mut DataReader<'_, '_>) -> std::result::Result<Self, InvalidData> {
        let key = u128::read(input)?;
        input.record(TypeId::of::<T>(), key)?;
        Ok(Self {
            key,
            marker: PhantomData,
        })
    }
}

/// Name a record provided by a windowless test fixture.
/// An ID in starting data must resolve to a fixture or an authored record.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Content)] struct Enemy;
/// assert_eq!(test_id::<Enemy>("bat"), test_id::<Enemy>("bat"));
/// ```
pub fn test_id<T: ContentType>(name: &str) -> Id<T> {
    let id = Id::new(name);
    test_names()
        .entry((TypeId::of::<T>(), id.key))
        .or_insert_with(|| name.to_owned());
    id
}

type TestNames = BTreeMap<(TypeId, u128), String>;
static TEST_NAMES: LazyLock<Mutex<TestNames>> = LazyLock::new(Mutex::default);

fn test_names() -> std::sync::MutexGuard<'static, TestNames> {
    TEST_NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[doc(hidden)]
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Content)] struct Enemy;
/// let _ = thrum::__derive::IdDeclaration::new::<Enemy>("bat", module_path!(), "BAT");
/// ```
pub struct IdDeclaration {
    name: &'static str,
    location: &'static str,
    constant: &'static str,
    kind: fn() -> TypeId,
}

impl IdDeclaration {
    /// The module and the line it stands on.
    pub(crate) const fn place(&self) -> &'static str {
        self.location
    }

    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Content)] struct Enemy;
    /// let _ = thrum::__derive::IdDeclaration::new::<Enemy>("bat", module_path!(), "BAT");
    /// ```
    pub const fn new<T: ContentType>(
        name: &'static str,
        location: &'static str,
        constant: &'static str,
    ) -> Self {
        Self {
            name,
            location,
            constant,
            kind: TypeId::of::<T>,
        }
    }

    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// use thrum::__derive::IdDeclaration;
    /// let _: fn(&'static IdDeclaration) = IdDeclaration::register;
    /// ```
    pub fn register(&'static self) {
        crate::library::register_id(self);
    }
}

/// Run a function before `main` of the program or library that holds this code.
///
/// ```standalone_crate
/// extern "C" fn early() {}
/// thrum::__at_startup!(early);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __at_startup {
    ($register:ident) => {
        // Each section contains C-ABI startup functions with static storage.
        #[used]
        #[cfg_attr(
            target_vendor = "apple",
            unsafe(link_section = "__DATA,__mod_init_func,mod_init_funcs")
        )]
        #[cfg_attr(
            any(target_os = "linux", target_os = "android", target_family = "wasm"),
            unsafe(link_section = ".init_array")
        )]
        #[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
        static REGISTER: extern "C" fn() = $register;
    };
}

/// Run `$link` before `main`, for a catalog that says this and only constants besides. A linker for
/// the web takes no more of a library than something names, so there the function is exported.
///
/// ```standalone_crate
/// thrum::__catalog_links!("nothing", early);
/// fn early() {}
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __catalog_links {
    ($what:literal, $link:path) => {
        const _: () = {
            #[cfg_attr(
                        target_family = "wasm",
                        unsafe(export_name = concat!("thrum links ", $what, " of ", module_path!()))
                    )]
            extern "C" fn register() {
                $link();
            }
            $crate::__at_startup!(register);
        };
    };
}

/// Link the drawing of cooked models. The generated asset catalog says this when it has one, so
/// a game without models carries none of that code.
///
/// ```standalone_crate
/// thrum::__models!();
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __models {
    () => {
        $crate::__catalog_links!("models", $crate::__derive::link_models);
    };
}

/// Link what makes a [`Figure`](crate::Figure) walk. The generated asset catalog says this when it
/// has a model with gaits, so a game without one carries none of that code.
///
/// ```standalone_crate
/// thrum::__figures!();
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __figures {
    () => {
        $crate::__catalog_links!("figures", $crate::__derive::link_figures);
    };
}

/// Link what makes the cloths of a [`Figure`](crate::Figure) swing. The generated asset catalog says
/// this when a model has one, so a game without cloth carries none of that code.
///
/// ```standalone_crate
/// thrum::__cloths!();
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __cloths {
    () => {
        $crate::__catalog_links!("cloths", $crate::__derive::link_cloths);
    };
}

/// Declare typed record names that startup checks even in untaken rule branches.
///
/// ```standalone_crate
/// use thrum::prelude::*;
/// #[derive(Content)] struct Enemy;
/// ids! { const BAT: Id<Enemy> = "bat"; }
/// assert_eq!(BAT, test_id::<Enemy>("bat"));
/// fn later(tick: Tick, enemies: Content<'_, Enemy>) {
///     if tick.seconds() > seconds(100) {
///         let _ = enemies.get(BAT);
///     }
/// }
/// let error = Game::new("Untaken ID")
///     .scene(|scene: &mut Scene| scene.rules(later))
///     .test()
///     .err()
///     .expect("the linked ID must resolve before the first tick");
/// assert_eq!(error.code(), "T0602");
/// assert!(error.to_string().contains("BAT"));
/// ```
#[macro_export]
macro_rules! ids {
    ($( $(#[$attribute:meta])* $visibility:vis const $constant:ident: $ty:ty = $name:literal;)+) => {$(
        $(#[$attribute])*
        $visibility const $constant: $ty = {
            static DECLARATION: $crate::__derive::IdDeclaration = <$ty>::__declare(
                $name, concat!(module_path!(), " at ", file!(), ":", line!()), stringify!($constant),
            );
            extern "C" fn register() { DECLARATION.register(); }

            $crate::__at_startup!(register);
            <$ty>::__declared(&DECLARATION)
        };
    )+};
}

impl<T: ContentType> Id<T> {
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Content)] struct Enemy;
    /// let _ = Id::<Enemy>::__declare("bat", module_path!(), "BAT");
    /// ```
    pub const fn __declare(
        name: &'static str,
        location: &'static str,
        constant: &'static str,
    ) -> IdDeclaration {
        IdDeclaration::new::<T>(name, location, constant)
    }
}

enum RecordData<T> {
    Loaded(T),
    Fixture(Arc<T>),
}

impl<T> RecordData<T> {
    fn get(&self) -> &T {
        match self {
            Self::Loaded(data) => data,
            Self::Fixture(data) => data,
        }
    }
}

struct Record<T> {
    id: Id<T>,
    name: String,
    source: String,
    data: RecordData<T>,
}

struct Records<T> {
    entries: Vec<Record<T>>,
    by_id: BTreeMap<u128, usize>,
}

// Keep index construction shared too. Generating the tree's insertion
// machinery in the game would charge even an unrelated UI edit for it.
fn bind_id(by_id: &mut BTreeMap<u128, usize>, key: u128, index: usize, source: &str) -> Result {
    if by_id.insert(key, index).is_some() {
        return Err(Error::invalid(source, "duplicate content identity"));
    }
    Ok(())
}

impl<T> Default for Records<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            by_id: BTreeMap::new(),
        }
    }
}

trait Table: Any + Send + Sync {
    fn any(&self) -> &dyn Any;
    fn any_mut(&mut self) -> &mut dyn Any;
    fn names(&self) -> Box<dyn Iterator<Item = &str> + '_>;
    fn has_key(&self, key: u128) -> bool;
    fn bind(
        &mut self,
        tiles: &mut BTreeMap<u128, crate::Tilemap>,
        tile_names: &mut BTreeMap<u128, String>,
        glyphs: &dyn Fn(char) -> bool,
    ) -> Result;
    fn validate(&self, catalog: &Catalog) -> Result;
    fn validate_game(&self, catalog: &Catalog) -> Result;
}

impl<T: ContentType> Table for Records<T> {
    fn any(&self) -> &dyn Any {
        self
    }
    fn any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn names(&self) -> Box<dyn Iterator<Item = &str> + '_> {
        Box::new(self.entries.iter().map(|record| record.name.as_str()))
    }
    fn has_key(&self, key: u128) -> bool {
        self.by_id.contains_key(&key)
    }

    fn bind(
        &mut self,
        tiles: &mut BTreeMap<u128, crate::Tilemap>,
        tile_names: &mut BTreeMap<u128, String>,
        glyphs: &dyn Fn(char) -> bool,
    ) -> Result {
        for (index, record) in self.entries.iter_mut().enumerate() {
            bind_id(&mut self.by_id, record.id.key, index, &record.source)?;
            // Shared fixtures have already bound their immutable tile keys.
            if let RecordData::Loaded(data) = &mut record.data {
                let mut check = FieldCheck::bind(
                    &record.source,
                    schema_id(&record.name, &[T::SCHEMA]),
                    tiles,
                    tile_names,
                    Some(glyphs),
                );
                data.check(&mut check)?;
            }
        }
        Ok(())
    }

    fn validate(&self, catalog: &Catalog) -> Result {
        for record in &self.entries {
            let mut check = FieldCheck::validate(&record.source, catalog);
            record.data.get().references(&mut check)?;
        }
        Ok(())
    }

    fn validate_game(&self, catalog: &Catalog) -> Result {
        for record in &self.entries {
            let mut check = FieldCheck::game_validators(&record.source, catalog);
            check.validate_record(record.data.get())?;
            record.data.get().references(&mut check)?;
        }
        Ok(())
    }
}

#[doc(hidden)]
#[derive(Default)]
///
/// ```
/// use thrum::prelude::*;
/// let _ = thrum::__derive::ContentCatalog::default();
/// ```
pub struct Catalog {
    types: Vec<(TypeId, Box<dyn Table>)>,
    pub(crate) tiles: BTreeMap<u128, crate::Tilemap>,
    pub(crate) tile_names: BTreeMap<u128, String>,
    #[cfg(feature = "multiplayer")]
    match_records: BTreeMap<MatchRecord, [u8; 32]>,
}

#[cfg(feature = "multiplayer")]
type MatchRecord = (&'static str, u128, String);

impl Catalog {
    #[cfg(feature = "multiplayer")]
    pub(crate) fn match_records(&self) -> &BTreeMap<MatchRecord, [u8; 32]> {
        &self.match_records
    }

    #[cfg(feature = "play")]
    pub(crate) fn reference_name(&self, kind: TypeId, key: u128) -> Option<&str> {
        self.types
            .iter()
            .find(|(id, _)| *id == kind)?
            .1
            .names()
            .find(|name| schema_id(name, &[]) == key)
    }

    fn table_mut<T: ContentType>(&mut self) -> &mut Records<T> {
        let id = TypeId::of::<T>();
        let index = self
            .types
            .iter()
            .position(|(known, _)| *known == id)
            .unwrap_or_else(|| {
                self.types.push((id, Box::new(Records::<T>::default())));
                self.types.len() - 1
            });
        self.types[index]
            .1
            .any_mut()
            .downcast_mut()
            .expect("known content type")
    }

    fn table<T: ContentType>(&self) -> Option<&Records<T>> {
        self.types
            .iter()
            .find(|(id, _)| *id == TypeId::of::<T>())
            .and_then(|(_, table)| table.any().downcast_ref())
    }

    pub(crate) fn record_names(&self) -> BTreeMap<u128, String> {
        let mut names = BTreeMap::new();
        for (_, table) in &self.types {
            for name in table.names() {
                names.insert(schema_id(name, &[]), name.to_owned());
            }
        }
        names
    }

    pub(crate) fn compile<'a>(
        sources: Vec<Source>,
        fixtures: Vec<Fixture>,
        embedded: Option<&BTreeMap<String, String>>,
        initial_values: impl Iterator<Item = &'a dyn crate::runtime::Value>,
        prefabs: &crate::prefab::Catalog,
        library_set: usize,
        glyphs: impl Fn(char) -> bool,
    ) -> Result<Arc<Self>> {
        crate::library::with_set(library_set, || {
            fields::scope(|| {
                Self::compile_inner(
                    sources,
                    fixtures,
                    embedded,
                    initial_values,
                    prefabs,
                    library_set,
                    glyphs,
                )
            })
        })
    }

    fn compile_inner<'a>(
        sources: Vec<Source>,
        fixtures: Vec<Fixture>,
        embedded: Option<&BTreeMap<String, String>>,
        initial_values: impl Iterator<Item = &'a dyn crate::runtime::Value>,
        prefabs: &crate::prefab::Catalog,
        library_set: usize,
        glyphs: impl Fn(char) -> bool,
    ) -> Result<Arc<Self>> {
        let mut result = Self::default();
        for source in sources {
            #[cfg(all(target_os = "macos", feature = "play", feature = "dev"))]
            let embedded = source.trace_records.as_deref().or(embedded);
            (source.load)(&source.folder, embedded, &mut result)?;
        }
        for fixture in fixtures {
            (fixture.0)(&mut result, &glyphs)?;
        }
        for (_, table) in &mut result.types {
            table.bind(&mut result.tiles, &mut result.tile_names, &glyphs)?;
        }
        for (_, table) in &result.types {
            table.validate(&result)?;
        }
        let mut declarations = crate::library::ids(library_set);
        declarations.sort_by_key(|id| (id.location, id.constant));
        for id in declarations {
            result.check_id(
                (id.kind)(),
                id.name,
                &format!("{} at {}", id.constant, id.location),
            )?;
        }
        for value in initial_values {
            result.check_value(value, || value.name().to_owned())?;
        }
        prefabs.check_content(&result)?;
        for (_, table) in &result.types {
            table.validate_game(&result)?;
        }
        Ok(Arc::new(result))
    }

    fn check_id(&self, kind: TypeId, name: &str, source: &str) -> Result {
        let mut names = self
            .types
            .iter()
            .find(|(id, _)| *id == kind)
            .into_iter()
            .flat_map(|(_, table)| table.names());
        if names.any(|found| found == name) {
            return Ok(());
        }
        let nearest = self
            .types
            .iter()
            .find(|(id, _)| *id == kind)
            .and_then(|(_, table)| nearest(name, table.names()));
        Err(Error::refused(
            "T0602",
            source,
            missing("record", name, nearest),
            "Use the name of an existing RON record or add that record.",
        ))
    }

    pub(crate) fn has_record(&self, kind: TypeId, key: u128) -> bool {
        self.types
            .iter()
            .any(|(id, table)| *id == kind && table.has_key(key))
    }

    fn check_key(&self, kind: TypeId, key: u128, source: impl FnOnce() -> String) -> Result {
        if self.has_record(kind, key) {
            return Ok(());
        }
        let names = test_names();
        if let Some(name) = names.get(&(kind, key)) {
            return self.check_id(kind, name, &source());
        }
        Err(Error::refused(
            "T0602",
            source(),
            format!("record ID {key:032x} does not name an existing record"),
            "Use the name of an existing RON record or add that record.",
        ))
    }

    pub(crate) fn check_value(
        &self,
        value: &dyn crate::runtime::Value,
        source: impl Fn() -> String,
    ) -> Result {
        let mut result = Ok(());
        value.visit_content_ids(&mut |kind, key| {
            if result.is_ok() {
                result = self.check_key(kind, key, &source);
            }
        });
        result
    }

    pub(crate) fn read<T: ContentType>(&self) -> Content<'_, T> {
        Content {
            table: self.table(),
        }
    }
}

pub(crate) fn nearest<'a>(name: &str, choices: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    // A name in the wrong case is the right name all but typed.
    let asked = name.to_lowercase();
    let apart = |choice: &str| crate::error::edit_distance(&asked, &choice.to_lowercase());
    choices.min_by_key(|choice| (apart(choice), *choice))
}

pub(crate) fn missing(kind: &str, name: &str, nearest: Option<&str>) -> String {
    nearest.map_or_else(
        || format!("unknown {kind} {name:?}"),
        |nearest| format!("unknown {kind} {name:?}; nearest name is {nearest:?}"),
    )
}

pub(crate) struct Source {
    folder: PathBuf,
    #[cfg(all(target_os = "macos", feature = "play", feature = "dev"))]
    trace_records: Option<Arc<BTreeMap<String, String>>>,
    load: fn(&Path, Option<&BTreeMap<String, String>>, &mut Catalog) -> Result,
    id: TypeId,
    name: &'static str,
    #[cfg(feature = "multiplayer")]
    schema: u128,
}

impl Source {
    pub(crate) fn of<T: ContentType>(folder: impl AsRef<Path>) -> Self {
        let folder = folder.as_ref();
        let folder = if folder.is_absolute() || folder.starts_with("assets") {
            folder.to_path_buf()
        } else {
            Path::new("assets/content").join(folder)
        };
        Self {
            folder,
            #[cfg(all(target_os = "macos", feature = "play", feature = "dev"))]
            trace_records: None,
            load: load::<T>,
            id: TypeId::of::<T>(),
            name: type_name::<T>(),
            #[cfg(feature = "multiplayer")]
            schema: T::SCHEMA,
        }
    }

    /// Only SDK-managed records are in the live edition. Keep the normal
    /// filesystem lookup for a game that supplies its own directory.
    #[cfg(all(target_os = "macos", feature = "play", feature = "dev"))]
    pub(crate) fn trace_from(&mut self, root: &Path, records: &Arc<BTreeMap<String, String>>) {
        let folder = self.folder.strip_prefix(root).unwrap_or(&self.folder);
        if folder.starts_with("assets/content")
            && !folder
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            // An absolute path into the game and the usual relative path
            // refer to the same entry in the accepted content catalog.
            self.folder = folder.to_owned();
            self.trace_records = Some(Arc::clone(records));
        }
    }

    /// The type of the records, its name and their folder.
    pub(crate) fn records(&self) -> (TypeId, &'static str, PathBuf) {
        (self.id, self.name, self.folder.clone())
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn match_source(&self) -> (&'static str, u128, &Path) {
        (self.name, self.schema, &self.folder)
    }
}

/// The folders under `root` that hold records and that no source reads, with how many each holds.
pub(crate) fn unlisted(root: &Path, sources: &[Source]) -> Vec<(PathBuf, usize)> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut records = 0;
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ext| ext == "ron") {
                records += 1;
            }
        }
        let same = |source: &Source| {
            source.folder == folder
                || matches!((source.folder.canonicalize(), folder.canonicalize()),
                    (Ok(listed), Ok(folder)) if listed == folder)
        };
        if records > 0 && !sources.iter().any(same) {
            found.push((folder, records));
        }
    }
    found.sort();
    found
}

type Insert = dyn Fn(&mut Catalog, &dyn Fn(char) -> bool) -> Result + Send + Sync;

#[derive(Clone)]
pub(crate) struct Fixture(Arc<Insert>);

enum FixtureValue<T> {
    Authored(T),
    Bound(
        Arc<T>,
        BTreeMap<u128, crate::Tilemap>,
        BTreeMap<u128, String>,
    ),
}

impl Fixture {
    pub(crate) fn of<T: ContentType>(name: String, data: T) -> Self {
        let value = Mutex::new(Some(FixtureValue::Authored(data)));
        let source = format!("fixture {name}");
        let id = Id::new(&name);
        Self(Arc::new(move |catalog, glyphs| {
            let mut value = value.lock().expect("content fixture");
            if matches!(*value, Some(FixtureValue::Authored(_))) {
                let Some(FixtureValue::Authored(mut data)) = value.take() else {
                    unreachable!()
                };
                // A fixture need not implement Clone. Bind its stable tile keys
                // once, then share only its immutable record and tile values.
                let mut tiles = BTreeMap::new();
                let mut tile_names = BTreeMap::new();
                let bound = data.check(&mut FieldCheck::bind(
                    &source,
                    schema_id(&name, &[T::SCHEMA]),
                    &mut tiles,
                    &mut tile_names,
                    None,
                ));
                if let Err(error) = bound {
                    *value = Some(FixtureValue::Authored(data));
                    return Err(error);
                }
                *value = Some(FixtureValue::Bound(Arc::new(data), tiles, tile_names));
            }
            let Some(FixtureValue::Bound(data, tiles, tile_names)) = &*value else {
                unreachable!("fixture is bound");
            };
            for (&key, map) in tiles {
                fields::check_glyphs(map, glyphs, || source.clone())?;
                catalog.tiles.insert(key, map.clone());
            }
            for (&key, location) in tile_names {
                catalog.tile_names.insert(key, location.clone());
            }
            insert(
                catalog,
                Record {
                    id,
                    source: source.clone(),
                    name: name.clone(),
                    data: RecordData::Fixture(Arc::clone(data)),
                },
            )
        }))
    }
}

fn load<T: ContentType>(
    folder: &Path,
    embedded: Option<&BTreeMap<String, String>>,
    catalog: &mut Catalog,
) -> Result {
    catalog.table_mut::<T>();
    load_records(folder, embedded, catalog, load_record::<T>)
}

// The choice of decoder is typed. Filesystem traversal, sorting and the
// embedded-file filter are identical for every record type a game declares.
fn load_records(
    folder: &Path,
    embedded: Option<&BTreeMap<String, String>>,
    catalog: &mut Catalog,
    decode: fn(&Path, &str, &mut Catalog) -> Result,
) -> Result {
    if let Some(files) = embedded {
        for (path, text) in files {
            let path = Path::new(path);
            if path.parent() == Some(folder)
                && path.extension().and_then(|ext| ext.to_str()) == Some("ron")
            {
                decode(path, text, catalog)?;
            }
        }
        return Ok(());
    }
    let fs_error = |error: std::io::Error| {
        Error::refused(
            "T0600",
            folder.display().to_string(),
            error.to_string(),
            "Put the content folder under assets/content or correct its path.",
        )
    };
    let mut paths = std::fs::read_dir(folder)
        .map_err(fs_error)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(fs_error)?;
    paths.sort();
    for path in paths {
        if path.extension().and_then(|ext| ext.to_str()) != Some("ron") {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|error| {
            Error::refused(
                "T0600",
                path.display().to_string(),
                error.to_string(),
                "Make the content file readable UTF-8.",
            )
        })?;
        decode(&path, &text, catalog)?;
    }
    Ok(())
}

fn load_record<T: ContentType>(path: &Path, text: &str, catalog: &mut Catalog) -> Result {
    let source = path.display().to_string();
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| {
            Error::refused(
                "T0600",
                &source,
                "record name is not UTF-8",
                "Rename the content file.",
            )
        })?
        .to_owned();
    let data = T::decode(ContentInput::new(text)).map_err(|error| {
        let (code, location, cause) = match error {
            Error::Invalid { object, cause, .. } if !object.is_empty() => {
                ("T0601", format!("{source} field {object}"), cause)
            }
            Error::Invalid { cause, .. } => ("T0601", source.clone(), cause),
            other @ Error::Refused(_) => (other.code(), source.clone(), other.to_string()),
        };
        Error::refused(
            code,
            location,
            cause,
            "Correct the named field in the RON record.",
        )
    })?;
    // Hash the bytes this catalog loaded, not a second read of the source.
    #[cfg(feature = "multiplayer")]
    let record = (type_name::<T>(), T::SCHEMA, name.clone());
    insert(
        catalog,
        Record::<T> {
            id: Id::new(&name),
            name,
            source,
            data: RecordData::Loaded(data),
        },
    )?;
    #[cfg(feature = "multiplayer")]
    {
        use sha2::{Digest, Sha256};
        catalog
            .match_records
            .insert(record, Sha256::digest(text.as_bytes()).into());
    }
    Ok(())
}

fn insert<T: ContentType>(catalog: &mut Catalog, record: Record<T>) -> Result {
    let records = &mut catalog.table_mut::<T>().entries;
    // Files normally arrive in name order. Append those directly. Fixtures,
    // multiple folders and a file stem shorter than its neighbours may
    // interleave. Locate their slot during the duplicate check, avoiding a
    // scan for every record and a separate sort compiled for each game type.
    if records.last().is_none_or(|last| last.name < record.name) {
        records.push(record);
        return Ok(());
    }
    let Err(index) = records.binary_search_by(|known| known.name.cmp(&record.name)) else {
        return Err(Error::refused(
            "T0600",
            &record.source,
            "duplicate record name",
            "Use a unique name for each record of this type.",
        ));
    };
    records.insert(index, record);
    Ok(())
}

/// A read-only view of the game's records of one type.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Content)] struct Enemy;
/// fn enemy_count(enemies: Content<Enemy>) -> usize { enemies.iter().count() }
/// ```
pub struct Content<'t, T> {
    table: Option<&'t Records<T>>,
}

impl<T> Clone for Content<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Content<'_, T> {}

impl<'t, T: ContentType> Content<'t, T> {
    /// Read a record by its checked ID.
    ///
    /// # Panics
    /// The ID was supplied by a test without a matching fixture or file.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # #[derive(Content)] struct Enemy { hp: u32 }
    /// fn hp(enemies: Content<Enemy>, bat: Id<Enemy>) -> u32 { enemies.get(bat).hp }
    /// ```
    pub fn get(self, id: Id<T>) -> &'t T {
        self.by_id(id)
            .unwrap_or_else(|| panic!("missing content ID for {}", type_name::<T>()))
    }

    pub(crate) fn by_id(self, id: Id<T>) -> Option<&'t T> {
        let table = self.table?;
        table
            .by_id
            .get(&id.key)
            .map(|&index| table.entries[index].data.get())
    }

    fn entries(self) -> &'t [Record<T>] {
        self.table.map_or(&[], |table| &table.entries)
    }

    /// Look up a name read at runtime.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # #[derive(Content)] struct Enemy;
    /// fn find_bat(enemies: Content<Enemy>) -> Option<Id<Enemy>> { enemies.find("bat") }
    /// ```
    pub fn find(self, name: &str) -> Option<Id<T>> {
        let entries = self.entries();
        entries
            .binary_search_by(|record| record.name.as_str().cmp(name))
            .ok()
            .map(|index| entries[index].id)
    }

    /// Visit records in name order.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # #[derive(Content)] struct Enemy;
    /// fn count(enemies: Content<Enemy>) -> usize { enemies.iter().len() }
    /// ```
    pub fn iter(self) -> impl ExactSizeIterator<Item = (Id<T>, &'t T)> {
        self.entries()
            .iter()
            .map(|record| (record.id, record.data.get()))
    }
}

// SAFETY: The catalog is immutable throughout the lifetime of a rule.
#[expect(unsafe_code, reason = "trusted SDK content adapter")]
unsafe impl<T: ContentType> Param for Content<'_, T> {
    type State = Arc<Catalog>;
    type Item<'t> = Content<'t, T>;

    fn describe(_: &str, list: &mut ParameterList) {
        list.content::<T>();
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.clone_from(&context.candidate.content);
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        state.read()
    }
    fn journal(state: &mut Self::State, _: &mut crate::__derive::Context<'_, '_>) -> Result {
        state.clone_from(&EMPTY);
        Ok(())
    }
}

static EMPTY: LazyLock<Arc<Catalog>> = LazyLock::new(Arc::default);
impl<T: ContentType> ReadOnly for Content<'_, T> {}

#[doc(hidden)]
///
/// ```
/// use thrum::prelude::*;
/// let _ = thrum::__derive::ValidateContent::validate(|_: &u32| Ok(()), &5, &thrum::__derive::ContentCatalog::default());
/// ```
pub trait ValidateContent<T, M> {
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _ = thrum::__derive::ValidateContent::validate(|_: &u32| Ok(()), &5, &thrum::__derive::ContentCatalog::default());
    /// ```
    fn validate(self, value: &T, catalog: &Catalog) -> Result;
}

macro_rules! validators {
    ($(($($kind:ident),*)),+ $(,)?) => {$(
        impl<F, T, $($kind: ContentType,)*> ValidateContent<T, ($($kind,)*)> for F
        where F: FnOnce(&T, $(Content<'_, $kind>),*) -> Result
        {
            fn validate(self, value: &T, _catalog: &Catalog) -> Result {
                self(value, $(_catalog.read::<$kind>()),*)
            }
        }
    )+};
}

validators!((), (A), (A, B), (A, B, C), (A, B, C, D));

#[cfg(test)]
mod tests {
    use super::{Source, unlisted};

    #[test]
    fn a_folder_of_records_that_the_game_never_loads_is_found() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("thrum-unlisted-{}", std::process::id()));
        for (folder, file) in [
            ("fish", "carp.ron"),
            ("birds", "jay.ron"),
            ("fish/art", "a.png"),
        ] {
            std::fs::create_dir_all(root.join(folder))?;
            std::fs::write(root.join(folder).join(file), "()")?;
        }
        let found = unlisted(&root, &[Source::of::<Bird>(root.join("birds"))]);
        std::fs::remove_dir_all(&root)?;
        assert_eq!(found, [(root.join("fish"), 1)]);
        Ok(())
    }

    #[derive(crate::Content)]
    struct Bird;
}

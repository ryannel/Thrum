use std::fmt::Debug;

use thrum_core::profile::{Digest, StateDecode, StateDecodeError, StateEncode, StateReader};

/// A value with a deterministic world representation.
/// ```
/// use thrum::Data;
/// #[derive(Data)]
/// struct Points(u32);
/// assert_eq!(Points(4), Points(4).clone());
/// ```
#[diagnostic::on_unimplemented(
    message = "T0101: `{Self}` cannot be held in Thrum world data",
    label = "this field has no portable world representation",
    note = "use a fixed-width integer, Num, or a bounded value built from Data fields"
)]
pub trait Data: Clone + Debug + PartialEq + Send + Sync + 'static {
    /// Stable identity of the type and its field declaration.
    /// ```
    /// use thrum::Data;
    /// assert_ne!(u32::SCHEMA, i32::SCHEMA);
    /// ```
    #[doc(hidden)]
    const SCHEMA: &'static str;

    /// Fingerprint of the declaration and the resolved field schemas.
    /// ```
    /// use thrum::Data;
    /// assert_ne!(<[u32; 2]>::SCHEMA_ID, <[u32; 3]>::SCHEMA_ID);
    /// ```
    #[doc(hidden)]
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[]);

    /// Identity of the value in a player's save or a recording: its fields' names and types, whatever else
    /// their declaration says.
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Data)] struct Best { score: u32 }
    /// mod later { use thrum::prelude::*; #[derive(Data)] pub struct Best { /** Points. */ pub score: u32 } }
    /// assert_ne!(Best::SCHEMA_ID, later::Best::SCHEMA_ID);
    /// assert_eq!(Best::SAVED_ID, later::Best::SAVED_ID);
    /// ```
    #[doc(hidden)]
    const SAVED_ID: u128 = Self::SCHEMA_ID;

    /// Whether few games use it, so that a world without one has the digest it would have had
    /// before the engine knew the component.
    /// ```
    /// use thrum::prelude::*;
    /// assert!(Hinge3d::SELDOM && !Body3d::SELDOM);
    /// ```
    #[doc(hidden)]
    const SELDOM: bool = false;

    /// Maximum bytes in the portable representation, if bounded.
    /// ```
    /// use thrum::Data;
    /// assert_eq!(u32::MAX_ENCODED_BYTES, 4);
    /// ```
    #[doc(hidden)]
    const MAX_ENCODED_BYTES: usize = usize::MAX;

    /// Compare the field values as represented in the world encoding.
    /// ```
    /// use thrum::{Data, Num};
    /// assert!(!Num::ZERO.same_encoding(&-Num::ZERO));
    /// ```
    #[doc(hidden)]
    fn same_encoding(&self, other: &Self) -> bool;

    /// Write canonical field values using the SDK's derive machinery.
    /// ```
    /// use thrum::{Data, __derive::DataWriter};
    /// fn write_score(writer: &mut DataWriter<'_, '_>) {
    ///     7_u16.write(writer);
    /// }
    /// ```
    #[doc(hidden)]
    fn write(&self, writer: &mut DataWriter<'_, '_>);

    /// Read canonical field values using the SDK's derive machinery.
    ///
    /// # Errors
    ///
    /// The encoded fields are incomplete or invalid.
    /// ```
    /// use thrum::{Data, __derive::{DataReader, InvalidData}};
    /// fn read_score(reader: &mut DataReader<'_, '_>) -> Result<u16, InvalidData> {
    ///     u16::read(reader)
    /// }
    /// ```
    #[doc(hidden)]
    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData>;

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn dev_read(&self) -> crate::dev::FieldValue {
        serde_json::Value::String(format!("{self:?}"))
    }

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn dev_field(&self, field: &[String]) -> crate::Result<crate::dev::FieldValue> {
        crate::dev::select_field(self.dev_read(), field)
    }

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        if !field.is_empty() {
            return Err(crate::dev::field_missing(field));
        }
        *self = Self::dev_decode(value)?;
        Ok(())
    }

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn dev_decode(_: &crate::dev::FieldValue) -> crate::Result<Self> {
        Err(crate::Error::invalid(
            Self::SCHEMA,
            "cannot construct this field from a dev value",
        ))
    }

    /// The shape of what `dev_read` returns: a type name, or an object of field shapes.
    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn dev_shape() -> crate::dev::FieldValue {
        crate::dev::short_type(crate::names::type_name::<Self>()).into()
    }

    /// Synchronize seat-indexed resource fields with the current roster.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Data, PerPlayer, Players};
    /// fn update(tally: &mut PerPlayer<u32>, players: Players<'_>) { tally.update_players(players, true); }
    /// ```
    fn update_players(&mut self, _players: crate::Players<'_>, _new_tick: bool) {}

    /// The value of a resource that comes with the SDK's rule that takes it.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Data, Num};
    /// assert!(Num::provided().is_none());
    /// ```
    fn provided() -> Option<Self> {
        None
    }

    /// Take in an edit of the 3D level the moment it stands.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Data, Level3d, Num};
    /// fn edited(mut score: Num, before: &Level3d<'_>, after: &Level3d<'_>) { score.level3d_changed(before, after); }
    /// ```
    fn level3d_changed(&mut self, _before: &crate::Level3d<'_>, _after: &crate::Level3d<'_>) {}

    /// What a reload of the code hands over besides the world, so that the new code need not work it out
    /// again.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Data, Level3d, Num};
    /// fn carried(level: &Level3d<'_>) -> bool { !Num::ONE.hand_over(level).is_empty() }
    /// ```
    fn hand_over(&self, _level: &crate::Level3d<'_>) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// How a rigid body meets the collider and transform beside it. None for other values.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Body2d, Data, Num};
    /// assert!(Body2d::rigid().is_some() && Num::rigid().is_none());
    /// ```
    fn rigid() -> Option<&'static crate::physics::Hooks> {
        None
    }

    /// Describe a shared reference in a control function.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Data, Transform2d, __derive::ParameterList};
    /// Transform2d::describe_control("position", &mut ParameterList::default());
    /// ```
    fn describe_control(name: &str, list: &mut crate::__derive::ParameterList) {
        list.character::<Self>(name, false);
    }

    /// Copy a shared control argument into that invocation's scratch.
    ///
    /// # Errors
    /// A component or input map required by the control function is absent.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Data, Result, Transform2d, __derive::ReadContext};
    /// fn position(context: &ReadContext<'_>) -> Result<Transform2d> { Transform2d::read_control(context) }
    /// ```
    fn read_control(context: &crate::__derive::ReadContext<'_>) -> crate::Result<Self> {
        context.character_component::<Self>()
    }
}

const SCHEMA_SEED: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;

/// Compose a portable schema fingerprint from a declaration and its field schemas.
/// ```
/// use thrum::{Data, __derive::schema_id};
/// assert_ne!(schema_id("Score", &[u32::SCHEMA_ID]), schema_id("Score", &[u64::SCHEMA_ID]));
/// ```
pub const fn schema_id(declaration: &str, fields: &[u128]) -> u128 {
    let (engine, declaration) = crate::names::reached(declaration);
    let mut hash = schema_hash(schema_hash(SCHEMA_SEED, engine), declaration);
    let mut index = 0;
    while index < fields.len() {
        hash = schema_hash(hash, &fields[index].to_le_bytes());
        index += 1;
    }
    hash
}

pub(crate) const fn schema_hash(mut hash: u128, bytes: &[u8]) -> u128 {
    let mut index = 0;
    while index < bytes.len() {
        hash =
            (hash ^ bytes[index] as u128).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        index += 1;
    }
    hash
}

macro_rules! marker {
    ($name:ident, $doc:literal, $example:literal) => {
        #[doc = $doc]
        #[doc = $example]
        pub trait $name: Data {}
    };
}

/// Copyable data attached to an entity.
/// ```
/// #[derive(thrum::Component)]
/// struct Health(u32);
/// let health = Health(7);
/// let copy = health;
/// assert_eq!(health, copy);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a component",
    note = "Put `#[derive(Component)]` on a type of the game's own.",
    note = "`Pose2d` and `Pose3d` are what a picture shows, for a query in a frame function. A rule asks for `Transform2d` or `Transform3d`."
)]
pub trait Component: Data + Copy {}

/// A component that a frame query can read directly from the published row.
/// ```
/// #[derive(thrum::Component)] struct Health(u32);
/// fn published<T: thrum::__derive::FrameComponent>() {}
/// published::<Health>();
/// ```
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "T0102: a frame function's query cannot ask for `&{Self}`",
    note = "For a transform, ask for `&Pose2d` or `&Pose3d`, which is where this picture shows the entity. A transform changes only with a tick, so what is drawn from it judders.",
    note = "A type of the game's own needs `#[derive(Component)]`."
)]
pub trait FrameComponent: Component {}

/// An ordinary component a game can write.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "T0232: `{Self}` cannot be written as a game component",
    note = "The SDK assigns Player. To keep a player's identity, store it in a component of the game's own."
)]
///
/// ```
/// use thrum::{Transform2d, __derive::WritableComponent};
/// fn check<T: WritableComponent>() {}
/// check::<Transform2d>();
/// ```
pub trait WritableComponent: Component {}

marker!(
    Resource,
    "Data shared by rules in a game or scene.",
    r"
```
use thrum::Resource;
#[derive(Resource)]
struct Score(u32);
```
"
);
marker!(
    Event,
    "Data passed to later rules of the same tick.",
    r"
```
use thrum::Event;
#[derive(Event)]
struct Scored(u32);
```
"
);
/// The data a scene is entered with.
///
/// ```
/// use thrum::Scene;
/// #[derive(Scene, Default)]
/// struct Play;
/// ```
pub trait SceneType: Data {
    /// Decode an authored scene value.
    ///
    /// ```
    /// use thrum::{Scene, SceneType};
    /// #[derive(Scene, Default)] struct Play;
    /// let _ = Play::__authored("Play").unwrap();
    /// ```
    ///
    /// # Errors
    /// The value has fields that cannot be read or the input is malformed.
    #[doc(hidden)]
    fn __authored(input: &str) -> crate::Result<Self> {
        Err(crate::Error::invalid(
            input,
            "this scene cannot be read from RON",
        ))
    }

    /// The fields an authored value has.
    ///
    /// ```
    /// use thrum::{Scene, SceneType};
    /// #[derive(Scene, Default)] struct Play;
    /// assert!(Play::__fields().is_empty());
    /// ```
    #[doc(hidden)]
    fn __fields() -> Vec<crate::__derive::AuthoredField> {
        Vec::new()
    }
}

/// Canonical writer passed to a game-data derive.
/// ```
/// use thrum::{Data, __derive::DataWriter};
/// fn write_points(points: u32, writer: &mut DataWriter<'_, '_>) {
///     points.write(writer);
/// }
/// ```
pub struct DataWriter<'a, 'storage> {
    pub(crate) digest: &'a mut Digest<'storage>,
    content_ids: Option<&'a mut dyn FnMut(std::any::TypeId, u128)>,
    pub(crate) save_tick: Option<crate::Tick>,
}

impl<'a, 'storage> DataWriter<'a, 'storage> {
    pub(crate) fn new(digest: &'a mut Digest<'storage>) -> Self {
        Self {
            digest,
            content_ids: None,
            save_tick: None,
        }
    }

    pub(crate) fn visiting_content_ids(
        digest: &'a mut Digest<'storage>,
        visit: &'a mut dyn FnMut(std::any::TypeId, u128),
    ) -> Self {
        Self {
            digest,
            content_ids: Some(visit),
            save_tick: None,
        }
    }

    pub(crate) fn content_id(&mut self, kind: std::any::TypeId, key: u128) {
        if let Some(visit) = &mut self.content_ids {
            visit(kind, key);
        }
    }
}

/// Canonical reader passed to a game-data derive.
/// ```
/// use thrum::{Data, __derive::{DataReader, InvalidData}};
/// fn read_points(reader: &mut DataReader<'_, '_>) -> Result<u32, InvalidData> {
///     u32::read(reader)
/// }
/// ```
pub struct DataReader<'a, 'storage>(
    pub(crate) &'a mut StateReader<'storage>,
    Option<FieldTrace<'a>>,
    pub(crate) Option<crate::Tick>,
);

struct FieldTrace<'a> {
    content: &'a crate::content::Catalog,
    library_set: usize,
    owner: Option<String>,
    fields: Vec<&'static str>,
    issue: Option<String>,
}

pub(crate) struct ImageContext {
    pub(crate) content: std::sync::Arc<crate::content::Catalog>,
    pub(crate) library_set: usize,
    pub(crate) record_names: std::collections::BTreeMap<u128, String>,
    pub(crate) map_names: std::collections::BTreeMap<u128, String>,
    pub(crate) offer_types: std::collections::BTreeMap<u128, String>,
    pub(crate) issue: Option<String>,
}

thread_local! {
    static IMAGE_CONTEXT: std::cell::RefCell<Option<ImageContext>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn with_image_context<R>(
    context: ImageContext,
    run: impl FnOnce() -> R,
) -> (R, Option<String>) {
    struct Reset(Option<ImageContext>);
    impl Drop for Reset {
        fn drop(&mut self) {
            IMAGE_CONTEXT.with(|cell| *cell.borrow_mut() = self.0.take());
        }
    }
    let previous = IMAGE_CONTEXT.with(|cell| cell.borrow_mut().replace(context));
    let _reset = Reset(previous);
    let result = run();
    let issue =
        IMAGE_CONTEXT.with(|cell| cell.borrow_mut().as_mut().and_then(|ctx| ctx.issue.take()));
    (result, issue)
}

pub(crate) fn record_image_issue(message: impl Into<String>) {
    let message = message.into();
    IMAGE_CONTEXT.with(|cell| {
        if let Some(context) = cell.borrow_mut().as_mut() {
            context.issue.get_or_insert(message);
        }
    });
}

pub(crate) fn lookup_old_record_name(key: u128) -> Option<String> {
    IMAGE_CONTEXT.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|ctx| ctx.record_names.get(&key).cloned())
    })
}

pub(crate) fn lookup_old_map_name(key: u128) -> Option<String> {
    IMAGE_CONTEXT.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|ctx| ctx.map_names.get(&key).cloned())
    })
}

pub(crate) fn lookup_old_offer_type(schema: u128) -> Option<String> {
    IMAGE_CONTEXT.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|ctx| ctx.offer_types.get(&schema).cloned())
    })
}

impl<'a, 'storage> DataReader<'a, 'storage> {
    pub(crate) fn new(reader: &'a mut StateReader<'storage>) -> Self {
        Self(reader, None, None)
    }

    pub(crate) fn checking(
        reader: &'a mut StateReader<'storage>,
        content: &'a crate::content::Catalog,
    ) -> Self {
        Self::checking_for(reader, content, crate::library::current(), None)
    }

    pub(crate) fn checking_for(
        reader: &'a mut StateReader<'storage>,
        content: &'a crate::content::Catalog,
        library_set: usize,
        owner: Option<String>,
    ) -> Self {
        Self(
            reader,
            Some(FieldTrace {
                content,
                library_set,
                owner,
                fields: Vec::new(),
                issue: None,
            }),
            None,
        )
    }

    pub(crate) fn library_set(&self) -> usize {
        self.1
            .as_ref()
            .map_or_else(crate::library::current, |trace| trace.library_set)
    }

    /// Read a named field and retain its path when resolving a saved scene.
    ///
    /// ```
    /// use thrum::__derive::{DataReader, InvalidData};
    /// fn read_count(reader: &mut DataReader<'_, '_>) -> Result<u32, InvalidData> {
    ///     reader.field("count")
    /// }
    /// ```
    ///
    /// # Errors
    /// The field could not be decoded.
    #[doc(hidden)]
    pub fn field<T: Data>(&mut self, name: &'static str) -> Result<T, InvalidData> {
        if let Some(trace) = &mut self.1 {
            trace.fields.push(name);
            let result = T::read(self);
            self.1
                .as_mut()
                .expect("checking retains trace")
                .fields
                .pop();
            result
        } else {
            T::read(self)
        }
    }

    pub(crate) fn issue(&self) -> Option<&str> {
        self.1.as_ref().and_then(|trace| trace.issue.as_deref())
    }

    fn format_field(trace: &FieldTrace<'_>) -> String {
        if trace.fields.is_empty() {
            "value".to_owned()
        } else {
            trace.fields.join(".")
        }
    }

    pub(crate) fn missing(&mut self, kind: &str) -> InvalidData {
        if let Some(trace) = &mut self.1 {
            let field = Self::format_field(trace);
            let message = if let Some(owner) = &trace.owner {
                format!("a {kind} named by {owner} field {field} is gone")
            } else {
                format!("a {kind} named by field {field} is gone")
            };
            record_image_issue(message.clone());
            trace.issue.get_or_insert(message);
        }
        InvalidData
    }

    pub(crate) fn mismatched_prefab(&mut self, name: &str, now_requires: &str) -> InvalidData {
        if let Some(trace) = &mut self.1 {
            let field = Self::format_field(trace);
            let message = if let Some(owner) = &trace.owner {
                format!(
                    "prefab '{name}' now requires {now_requires}, held by {owner} field {field}"
                )
            } else {
                format!("prefab '{name}' now requires {now_requires}, held by field {field}")
            };
            record_image_issue(message.clone());
            trace.issue.get_or_insert(message);
        }
        InvalidData
    }

    pub(crate) fn record(&mut self, kind: std::any::TypeId, key: u128) -> Result<(), InvalidData> {
        if self
            .1
            .as_ref()
            .is_some_and(|trace| !trace.content.has_record(kind, key))
        {
            if let Some(name) = lookup_old_record_name(key) {
                if let Some(trace) = &mut self.1 {
                    let field = Self::format_field(trace);
                    let message = if let Some(owner) = &trace.owner {
                        format!("content record '{name}' is gone, held by {owner} field {field}")
                    } else {
                        format!("content record '{name}' is gone, held by field {field}")
                    };
                    record_image_issue(message.clone());
                    trace.issue.get_or_insert(message);
                }
                return Err(InvalidData);
            }
            return Err(self.missing("record"));
        }
        Ok(())
    }
}

/// A malformed value encountered by a game-data derive.
/// ```
/// use thrum::__derive::InvalidData;
/// assert_eq!(format!("{InvalidData:?}"), "InvalidData");
/// ```
#[derive(Clone, Copy, Debug)]
pub struct InvalidData;

macro_rules! profile_data {
    ($($ty:ty),+ $(,)?) => {
        $(impl Data for $ty {
            const SCHEMA: &'static str = stringify!($ty);
            const MAX_ENCODED_BYTES: usize = size_of::<Self>();

            fn same_encoding(&self, other: &Self) -> bool {
                self == other
            }

            fn write(&self, writer: &mut DataWriter<'_, '_>) {
                self.encode(writer.digest);
            }

            #[cfg(feature = "dev")]
            fn dev_read(&self) -> crate::dev::FieldValue {
                serde_json::to_value(self).unwrap_or_else(|_| serde_json::Value::String(self.to_string()))
            }

            #[cfg(feature = "dev")]
            fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
                crate::dev::scalar(&[], value).or_else(|error| {
                    value.as_str().and_then(|value| value.parse::<Self>().ok()).ok_or(error)
                })
            }

            fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
                Self::decode(reader.0).map_err(|_| InvalidData)
            }
        })+
    };
}

profile_data!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128, bool);

impl Data for () {
    const SCHEMA: &'static str = "()";
    const MAX_ENCODED_BYTES: usize = 0;
    fn same_encoding(&self, (): &Self) -> bool {
        true
    }
    fn write(&self, _: &mut DataWriter<'_, '_>) {}
    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        if value.is_null() || value.as_str() == Some("()") {
            Ok(())
        } else {
            Err(crate::Error::invalid("dev field", "expected unit"))
        }
    }

    fn read(_: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(())
    }
}

impl SceneType for () {}

impl<T: Data> Data for Option<T> {
    const SCHEMA: &'static str = "Option";
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[T::SCHEMA_ID]);
    const SAVED_ID: u128 = schema_id(Self::SCHEMA, &[T::SAVED_ID]);
    const MAX_ENCODED_BYTES: usize = 1_usize.saturating_add(T::MAX_ENCODED_BYTES);

    fn same_encoding(&self, other: &Self) -> bool {
        match (self, other) {
            (Some(left), Some(right)) => left.same_encoding(right),
            (None, None) => true,
            _ => false,
        }
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.is_some().write(writer);
        if let Some(value) = self {
            value.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        bool::read(reader)?.then(|| T::read(reader)).transpose()
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        self.as_ref()
            .map_or(serde_json::Value::Null, Data::dev_read)
    }

    #[cfg(feature = "dev")]
    fn dev_field(&self, field: &[String]) -> crate::Result<crate::dev::FieldValue> {
        if let Some(value) = self {
            value.dev_field(field)
        } else if field.is_empty() {
            Ok(serde_json::Value::Null)
        } else {
            Err(crate::dev::field_missing(field))
        }
    }

    #[cfg(feature = "dev")]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        if field.is_empty() {
            if value.is_null() {
                *self = None;
                return Ok(());
            }
            if self.is_none() {
                *self = Self::dev_decode(value)?;
                return Ok(());
            }
        }
        self.as_mut()
            .ok_or_else(|| crate::dev::field_missing(field))?
            .dev_edit(field, value)
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        if value.is_null() {
            Ok(None)
        } else {
            T::dev_decode(value).map(Some)
        }
    }

    #[cfg(feature = "dev")]
    fn dev_shape() -> crate::dev::FieldValue {
        match T::dev_shape() {
            serde_json::Value::String(name) => format!("Option<{name}>").into(),
            shape => serde_json::json!({"optional": shape}),
        }
    }

    fn update_players(&mut self, players: crate::Players<'_>, new_tick: bool) {
        if let Some(value) = self {
            value.update_players(players, new_tick);
        }
    }
}

impl<T: Data, const N: usize> Data for [T; N] {
    const SCHEMA: &'static str = "array";
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[N as u128, T::SCHEMA_ID]);
    const SAVED_ID: u128 = schema_id(Self::SCHEMA, &[N as u128, T::SAVED_ID]);
    const MAX_ENCODED_BYTES: usize = N.saturating_mul(T::MAX_ENCODED_BYTES);

    fn same_encoding(&self, other: &Self) -> bool {
        self.iter()
            .zip(other)
            .all(|(left, right)| left.same_encoding(right))
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        for item in self {
            item.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let mut items = [const { None }; N];
        for item in &mut items {
            *item = Some(T::read(reader)?);
        }
        Ok(items.map(|item| item.expect("all array items decoded")))
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        serde_json::Value::Array(self.iter().map(Data::dev_read).collect())
    }

    #[cfg(feature = "dev")]
    fn dev_field(&self, field: &[String]) -> crate::Result<crate::dev::FieldValue> {
        let Some((index, rest)) = field.split_first() else {
            return Ok(self.dev_read());
        };
        index
            .parse::<usize>()
            .ok()
            .and_then(|index| self.get(index))
            .ok_or_else(|| crate::dev::field_missing(field))?
            .dev_field(rest)
    }

    #[cfg(feature = "dev")]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        let Some((index, rest)) = field.split_first() else {
            *self = Self::dev_decode(value)?;
            return Ok(());
        };
        index
            .parse::<usize>()
            .ok()
            .and_then(|index| self.get_mut(index))
            .ok_or_else(|| crate::dev::field_missing(field))?
            .dev_edit(rest, value)
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        let values = crate::dev::array(value, N..=N)?;
        let mut items = [const { None }; N];
        for (item, value) in items.iter_mut().zip(values) {
            *item = Some(T::dev_decode(value)?);
        }
        Ok(items.map(|item| item.expect("one value per array item")))
    }

    #[cfg(feature = "dev")]
    fn dev_shape() -> crate::dev::FieldValue {
        crate::dev::sequence_shape(T::dev_shape(), "length", N)
    }

    fn update_players(&mut self, players: crate::Players<'_>, new_tick: bool) {
        for value in self {
            value.update_players(players, new_tick);
        }
    }
}

macro_rules! tuple_data {
    ($($($ty:ident $index:tt),+);+ $(;)?) => {$(
        impl<$($ty: Data),+> Data for ($($ty,)+) {
            const SCHEMA: &'static str = stringify!(($($ty,)+));
            const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[$($ty::SCHEMA_ID,)+]);
            const SAVED_ID: u128 = schema_id(Self::SCHEMA, &[$($ty::SAVED_ID,)+]);

            fn same_encoding(&self, other: &Self) -> bool {
                true $(&& self.$index.same_encoding(&other.$index))+
            }

            fn write(&self, writer: &mut DataWriter<'_, '_>) {
                $(self.$index.write(writer);)+
            }

            fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
                Ok(($($ty::read(reader)?,)+))
            }

            #[cfg(feature = "dev")]
            fn dev_read(&self) -> crate::dev::FieldValue {
                serde_json::Value::Array(vec![$(self.$index.dev_read()),+])
            }

            #[cfg(feature = "dev")]
            fn dev_field(&self, field: &[String]) -> crate::Result<crate::dev::FieldValue> {
                match field.split_first() {
                    None => Ok(self.dev_read()),
                    $(Some((index, rest)) if index == stringify!($index) => self.$index.dev_field(rest),)+
                    _ => Err(crate::dev::field_missing(field)),
                }
            }

            #[cfg(feature = "dev")]
            fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
                match field.split_first() {
                    None => {
                        *self = Self::dev_decode(value)?;
                        Ok(())
                    }
                    $(Some((index, rest)) if index == stringify!($index) => self.$index.dev_edit(rest, value),)+
                    _ => Err(crate::dev::field_missing(field)),
                }
            }

            #[cfg(feature = "dev")]
            fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
                let count = [$(stringify!($index)),+].len();
                let values = crate::dev::array(value, count..=count)?;
                Ok(($($ty::dev_decode(&values[$index])?,)+))
            }

            #[cfg(feature = "dev")]
            fn dev_shape() -> crate::dev::FieldValue {
                serde_json::Value::Array(vec![$($ty::dev_shape()),+])
            }

            fn update_players(&mut self, players: crate::Players<'_>, new_tick: bool) {
                $(self.$index.update_players(players, new_tick);)+
            }
        }
    )+};
}

tuple_data!(
    A 0;
    A 0, B 1;
    A 0, B 1, C 2;
    A 0, B 1, C 2, D 3;
    A 0, B 1, C 2, D 3, E 4;
    A 0, B 1, C 2, D 3, E 4, F 5;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11;
);

#[derive(Clone, Copy)]
pub(crate) struct Stored<T>(pub(crate) T);

impl<T: Data> PartialEq for Stored<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_encoding(&other.0)
    }
}

impl<T: Data> StateEncode for Stored<T> {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.write(&mut DataWriter::new(digest));
    }
}

impl<T: Data> StateDecode for Stored<T> {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let context = IMAGE_CONTEXT.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|ctx| (std::sync::Arc::clone(&ctx.content), ctx.library_set))
        });
        if let Some((content, library_set)) = context {
            let mut data_reader = DataReader::checking_for(
                reader,
                &content,
                library_set,
                Some(format!("component {}", T::SCHEMA)),
            );
            T::read(&mut data_reader)
                .map(Self)
                .map_err(|_| StateDecodeError::Invalid)
        } else {
            T::read(&mut DataReader::new(reader))
                .map(Self)
                .map_err(|_| StateDecodeError::Invalid)
        }
    }
}

/// Data naming one phase of a scene.
///
/// ```
/// #[derive(thrum::Phase)]
/// enum Stage { Play, Finished }
/// ```
pub trait PhaseType: Data {
    /// Every value that needs no fields, which a scene of this type has from the start.
    ///
    /// ```
    /// use thrum::{Phase, PhaseType};
    /// #[derive(Phase)] enum Stage { Rest, Wave(u32) }
    /// assert_eq!(Stage::__plain(), [Stage::Rest]);
    /// ```
    #[doc(hidden)]
    fn __plain() -> Vec<Self> {
        Vec::new()
    }
}

/// Emit reflection adapter methods only when the game enables the dev link.
///
/// ```
/// thrum::__derive::dev_fields! { const DEV_ONLY: bool = true; }
/// ```
#[doc(hidden)]
#[cfg(all(feature = "dev", not(rust_analyzer)))]
#[macro_export]
macro_rules! __thrum_dev_fields { ($($methods:item)*) => { $($methods)* }; }

/// Omit reflection adapter methods when the game disables the dev link.
///
/// ```
/// thrum::__derive::dev_fields! { const DEV_ONLY: bool = true; }
/// ```
#[doc(hidden)]
#[cfg(any(not(feature = "dev"), rust_analyzer))]
#[macro_export]
macro_rules! __thrum_dev_fields {
    ($($methods:item)*) => {};
}

use std::{
    any::{Any, TypeId, type_name},
    path::PathBuf,
    sync::Arc,
};

use serde_json::{Map, Value as Json};
use thrum_controls::{ControlError, Controls, Value};

use crate::{
    Error, Num, Resource, Result,
    frame::ScreenState,
    runtime::{Resources, ValueRef},
};

/// A shared game resource with authored defaults.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Settings)]
/// struct Feel {
///     #[slider(4.0..=14.0, default = 9.0, label = "Run speed")]
///     speed: Num,
/// }
/// assert_eq!(Feel::default().speed, 9);
/// ```
#[diagnostic::on_unimplemented(
    message = "T0101: `{Self}` cannot be a shared setting",
    note = "Use deterministic world fields such as Num for Game::settings; f32 belongs in Game::local_settings."
)]
pub trait Settings: Resource + SettingFields {
    /// Refuse a value outside its authored slider range.
    ///
    /// # Errors
    /// A slider is outside its authored range.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Settings)] struct Feel { #[slider(4.0..=14.0, default = 9.0)] speed: Num }
    /// assert!(Feel::default().validate().is_ok());
    /// ```
    fn validate(&self) -> Result {
        self.validate_fields()
    }
}

/// Settings derive adapter for screen-local and shared values.
///
/// ```
/// use thrum::{Settings, __derive::SettingFields};
/// #[derive(Settings)] struct Feel { #[toggle] assist: bool }
/// assert!(Feel::default().validate_fields().is_ok());
/// ```
#[doc(hidden)]
pub trait SettingFields: Clone + Default + PartialEq + Send + 'static {
    /// Declare typed controls in their authored order.
    ///
    /// ```
    /// use thrum::{Settings, __derive::{Panel, SettingFields}};
    /// #[derive(Settings)] struct Feel { #[toggle] assist: bool }
    /// assert!(Feel::default().declare("feel", &mut Panel::default()).is_ok());
    /// ```
    ///
    /// # Errors
    /// The controls model refused the declaration.
    fn declare(&self, group: &str, panel: &mut Panel) -> Result;

    /// Change one authored field.
    ///
    /// ```
    /// use thrum::{Settings, __derive::{SettingFields, SettingValue}};
    /// #[derive(Settings)] struct Feel { #[toggle] assist: bool }
    /// let mut feel = Feel::default();
    /// feel.set_field("assist", SettingValue::from(true)).unwrap();
    /// assert!(feel.assist);
    /// ```
    ///
    /// # Errors
    /// The field is missing, read-only or invalid.
    fn set_field(&mut self, field: &str, value: SettingValue) -> Result;

    /// Validate the active values.
    ///
    /// ```
    /// use thrum::{Settings, __derive::SettingFields};
    /// #[derive(Settings)] struct Sun { #[slider(0.0..=90.0, default = 25.0)] angle: f32 }
    /// assert!(Sun { angle: 150.0 }.validate_fields().is_err());
    /// ```
    ///
    /// # Errors
    /// A slider is outside its authored range.
    fn validate_fields(&self) -> Result;

    /// Restore a readout from this screen's machine file, not from a panel edit.
    ///
    /// ```
    /// use thrum::{Settings, __derive::{ReadoutField, SettingFields}};
    /// #[derive(Settings)] struct Hud { #[readout] count: u32 }
    /// let mut hud = Hud::default();
    /// hud.restore_readout("count", &3_u32.stored_value()).unwrap();
    /// assert_eq!(hud.count, 3);
    /// ```
    ///
    /// # Errors
    ///
    /// The readout is missing or the stored value has the wrong type.
    fn restore_readout(&mut self, field: &str, value: &StoredReadout) -> Result;
}

/// An editable value in the settings panel.
///
/// ```
/// use thrum::__derive::SettingValue;
/// assert_eq!(SettingValue::from(true), SettingValue::Toggle(true));
/// ```
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingValue {
    /// A numeric control in engine units.
    ///
    /// ```
    /// use thrum::__derive::SettingValue;
    /// assert_eq!(SettingValue::Number(1.0), SettingValue::from(1.0));
    /// ```
    Number(
        /// The unscaled value.
        /// ```
        /// let _ = thrum::__derive::SettingValue::Number(1.0);
        /// ```
        f32,
    ),
    /// An on/off control.
    ///
    /// ```
    /// use thrum::__derive::SettingValue;
    /// assert_eq!(SettingValue::Toggle(false), SettingValue::from(false));
    /// ```
    Toggle(
        /// Whether the setting is on.
        /// ```
        /// let _ = thrum::__derive::SettingValue::Toggle(false);
        /// ```
        bool,
    ),
}

impl From<f32> for SettingValue {
    fn from(value: f32) -> Self {
        Self::Number(value)
    }
}

impl From<bool> for SettingValue {
    fn from(value: bool) -> Self {
        Self::Toggle(value)
    }
}

impl SettingValue {
    pub(crate) fn json(self) -> Json {
        match self {
            Self::Number(value) => Json::from(value),
            Self::Toggle(value) => Json::from(value),
        }
    }

    fn from_control(value: &Value) -> Option<Self> {
        match value {
            Value::Number(value) => Some(Self::Number(*value)),
            Value::Flag(value) => Some(Self::Toggle(*value)),
            _ => None,
        }
    }
}

/// The screen's typed settings controls.
///
/// ```
/// use thrum::__derive::Panel;
/// assert!(Panel::default().value("sun.angle").is_none());
/// ```
#[doc(hidden)]
#[derive(Default)]
pub struct Panel {
    pub(crate) controls: Controls,
    owners: Vec<Owner>,
    readouts: Map<String, Json>,
    clamps: Option<Vec<crate::game::reload::SettingClamp>>,
    current_shared: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Owner {
    Local(Local),
    Shared(Shared),
}

impl Panel {
    pub(crate) fn collecting_clamps() -> Self {
        Self {
            clamps: Some(Vec::new()),
            ..Self::default()
        }
    }

    pub(crate) fn take_clamps(&mut self) -> Vec<crate::game::reload::SettingClamp> {
        self.clamps.take().unwrap_or_default()
    }

    pub(crate) fn register(
        &mut self,
        owner: Owner,
        declare: impl FnOnce(&mut Self) -> Result,
    ) -> Result {
        self.current_shared = matches!(owner, Owner::Shared(_));
        declare(self)?;
        self.owners.resize(self.controls.specs().len(), owner);
        Ok(())
    }

    pub(crate) fn owner(&self, key: &str) -> Option<Owner> {
        self.controls
            .find(key)
            .and_then(|id| self.owners.get(id.index()).copied())
    }

    /// Declare a readout and retain its exact value for the machine file.
    ///
    /// ```
    /// use thrum::__derive::{Panel, SettingValue};
    /// let mut panel = Panel::default();
    /// panel.stored_readout("hud.count", "Count", &3_u32).unwrap();
    /// assert_eq!(panel.value("hud.count"), Some(SettingValue::Number(3.0)));
    /// ```
    ///
    /// # Errors
    ///
    /// The controls model refused the key or label.
    #[doc(hidden)]
    pub fn stored_readout(&mut self, key: &str, label: &str, value: &impl ReadoutField) -> Result {
        self.readout(key, label, value.display_value())?;
        self.readouts.insert(key.to_owned(), value.stored_value().0);
        Ok(())
    }

    /// The canonical number or toggle associated with a control key.
    ///
    /// ```
    /// use thrum::__derive::Panel;
    /// assert!(Panel::default().value("missing").is_none());
    /// ```
    pub fn value(&self, key: &str) -> Option<SettingValue> {
        self.controls
            .find(key)
            .and_then(|id| SettingValue::from_control(self.controls.value(id)))
    }

    /// Whether a control belongs to this screen alone, as the tools page shows it.
    ///
    /// ```
    /// use thrum::__derive::Panel;
    /// assert!(Panel::default().__local("missing").is_none());
    /// ```
    #[doc(hidden)]
    pub fn __local(&self, key: &str) -> Option<bool> {
        self.owner(key)
            .map(|owner| matches!(owner, Owner::Local(_)))
    }

    /// The caption of a declared control.
    ///
    /// ```
    /// use thrum::__derive::Panel;
    /// assert!(Panel::default().label("missing").is_none());
    /// ```
    pub fn label(&self, key: &str) -> Option<&str> {
        self.controls
            .find(key)
            .map(|id| self.controls.specs()[id.index()].label())
    }

    /// Declare a slider in the shared typed controls model.
    ///
    /// ```
    /// use thrum::__derive::Panel;
    /// let mut panel = Panel::default();
    /// panel.slider("sun.angle", "Angle", 0.0..=90.0, 25.0, 0.5, "°").unwrap();
    /// ```
    ///
    /// # Errors
    /// The key, range or starting value is invalid.
    pub fn slider(
        &mut self,
        key: &str,
        label: &str,
        range: std::ops::RangeInclusive<f32>,
        value: f32,
        step: f32,
        unit: &'static str,
    ) -> Result {
        let min = *range.start();
        let max = *range.end();
        let mut start_value = value;
        if min.is_finite()
            && max.is_finite()
            && min < max
            && value.is_finite()
            && (value < min || value > max)
        {
            let clamped = value.clamp(min, max);
            if let Some(clamps) = &mut self.clamps {
                clamps.push(crate::game::reload::SettingClamp {
                    key: key.to_owned(),
                    old_value: value,
                    new_value: clamped,
                    shared: self.current_shared,
                });
            }
            start_value = clamped;
        }
        self.controls
            .slider(key, label, range)
            .default(start_value)
            .step(step)
            .display(thrum_controls::Display::plain(2, unit))
            .add()
            .map(drop)
            .map_err(|error| control_error(&error))
    }

    /// Declare a toggle in the shared typed controls model.
    ///
    /// ```
    /// use thrum::__derive::Panel;
    /// let mut panel = Panel::default();
    /// panel.toggle("feel.assist", "Assist", true).unwrap();
    /// ```
    ///
    /// # Errors
    /// The key or label is invalid.
    pub fn toggle(&mut self, key: &str, label: &str, value: bool) -> Result {
        self.controls
            .toggle(key, label, value)
            .map(drop)
            .map_err(|error| control_error(&error))
    }

    /// Declare a numeric readout in the shared typed controls model.
    ///
    /// ```
    /// use thrum::__derive::Panel;
    /// let mut panel = Panel::default();
    /// panel.readout("feel.score", "Score", 10.0).unwrap();
    /// ```
    ///
    /// # Errors
    /// The key or label is invalid.
    pub fn readout(&mut self, key: &str, label: &str, value: f32) -> Result {
        let handle = self
            .controls
            .readout(key, label, thrum_controls::Display::plain(2, ""))
            .map_err(|error| control_error(&error))?;
        self.controls.show(handle, value);
        Ok(())
    }
}

/// Numeric field supported by the settings derive.
///
/// ```
/// use thrum::__derive::SliderField;
/// assert_eq!(f32::from_float(2.0), 2.0);
/// ```
#[doc(hidden)]
pub trait SliderField {
    /// Convert from engine units.
    ///
    /// ```
    /// use thrum::__derive::SliderField;
    /// assert_eq!(f32::from_float(2.0), 2.0);
    /// ```
    fn from_float(value: f32) -> Self;
    /// Convert to engine units.
    ///
    /// ```
    /// use thrum::__derive::SliderField;
    /// assert_eq!(2.0_f32.to_float(), 2.0);
    /// ```
    fn to_float(self) -> f32;
}

impl SliderField for f32 {
    fn from_float(value: f32) -> Self {
        value
    }
    fn to_float(self) -> f32 {
        self
    }
}

impl SliderField for Num {
    fn from_float(value: f32) -> Self {
        Self::from(value)
    }
    fn to_float(self) -> f32 {
        self.float()
    }
}

/// A stored readout passed between the settings owner and its derive.
///
/// ```
/// use thrum::__derive::{ReadoutField, StoredReadout};
/// let stored: StoredReadout = 3_u32.stored_value();
/// assert_eq!(u32::from_stored(&stored).unwrap(), 3);
/// ```
#[doc(hidden)]
pub struct StoredReadout(Json);

/// Numeric settings readouts use the panel's display precision and their own storage precision.
///
/// ```
/// use thrum::__derive::ReadoutField;
/// let count = (1_u64 << 40) + 1;
/// assert_eq!(u64::from_stored(&count.stored_value()).unwrap(), count);
/// ```
#[doc(hidden)]
pub trait ReadoutField: Sized {
    /// Numeric value shown by the typed controls model.
    ///
    /// ```
    /// use thrum::__derive::ReadoutField;
    /// assert_eq!(3_u32.display_value(), 3.0);
    /// ```
    fn display_value(&self) -> f32;
    /// Exact value to write to the machine file.
    ///
    /// ```
    /// use thrum::__derive::ReadoutField;
    /// let count = (1_u64 << 40) + 1;
    /// assert_eq!(u64::from_stored(&count.stored_value()).unwrap(), count);
    /// ```
    fn stored_value(&self) -> StoredReadout;
    /// Decode the stored value without treating it as a user edit.
    ///
    /// ```
    /// use thrum::__derive::ReadoutField;
    /// assert!(bool::from_stored(&true.stored_value()).unwrap());
    /// assert!(u32::from_stored(&true.stored_value()).is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// The stored value does not represent this field type.
    fn from_stored(value: &StoredReadout) -> Result<Self>;
}

macro_rules! readout_field {
    ($($ty:ty => $display:expr),+ $(,)?) => {$(
        impl ReadoutField for $ty {
            fn display_value(&self) -> f32 { $display(*self) }

            fn stored_value(&self) -> StoredReadout {
                StoredReadout(serde_json::to_value(self).unwrap_or_else(|_| Json::String(self.to_string())))
            }

            fn from_stored(value: &StoredReadout) -> Result<Self> {
                if let Some(text) = value.0.as_str() {
                    return text.parse().map_err(|error: <$ty as std::str::FromStr>::Err|
                        Error::invalid("readout", error.to_string()));
                }
                serde_json::from_value(value.0.clone())
                    .map_err(|error| Error::invalid("readout", error.to_string()))
            }
        }
    )+};
}

readout_field!(
    f32 => std::convert::identity,
    bool => |value| f32::from(u8::from(value)),
    u8 => f32::from, u16 => f32::from, i8 => f32::from, i16 => f32::from,
    u32 => |value| value as f32, u64 => |value| value as f32, u128 => |value| value as f32,
    i32 => |value| value as f32, i64 => |value| value as f32, i128 => |value| value as f32,
);

impl ReadoutField for Num {
    fn display_value(&self) -> f32 {
        self.float()
    }

    fn stored_value(&self) -> StoredReadout {
        self.float().stored_value()
    }

    fn from_stored(value: &StoredReadout) -> Result<Self> {
        Ok(f32::from_stored(value)?.into())
    }
}

fn control_error(error: &ControlError) -> Error {
    Error::invalid("settings panel", error.to_string())
}

#[derive(Clone, Copy)]
pub(crate) struct Local {
    pub(crate) kind: TypeId,
    group: fn() -> String,
    initialize: fn(&mut ScreenState),
    snapshot: fn(&dyn Any) -> Box<dyn Any + Send>,
    unchanged: fn(&dyn Any, &dyn Any) -> bool,
    declare: fn(&dyn Any, &str, &mut Panel) -> Result,
    edit: fn(&mut dyn Any, &str, SettingValue) -> Result,
    restore_readout: fn(&mut dyn Any, &str, &StoredReadout) -> Result,
}

#[derive(Clone, Copy)]
pub(crate) struct Shared {
    pub(crate) name: &'static str,
    pub(crate) decode: crate::runtime::DecodeValue,
    #[cfg(feature = "dev")]
    pub(crate) kind: TypeId,
    group: fn() -> String,
    declare: fn(&Resources, &str, &mut Panel) -> Result,
    pub(crate) edit: fn(&Resources, &[ValueRef], &str, SettingValue) -> Result<ValueRef>,
}

fn group<T>() -> String {
    let name = type_name::<T>();
    name.split('<')
        .next()
        .unwrap_or(name)
        .rsplit("::")
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase()
}

impl Local {
    pub(crate) fn of<T: SettingFields>() -> Self {
        Self {
            kind: TypeId::of::<T>(),
            group: group::<T>,
            initialize: |screen| screen.set_value(T::default()),
            snapshot: |value| Box::new(value.downcast_ref::<T>().expect("local setting").clone()),
            unchanged: |value, snapshot| value.downcast_ref::<T>() == snapshot.downcast_ref::<T>(),
            declare: |value, group, panel| {
                value
                    .downcast_ref::<T>()
                    .expect("local setting")
                    .declare(group, panel)
            },
            restore_readout: |value, field, stored| {
                value
                    .downcast_mut::<T>()
                    .expect("local setting")
                    .restore_readout(field, stored)
            },
            edit: |value, field, edit| {
                let current = value.downcast_mut::<T>().expect("local setting");
                // Try the proposed edit on a separate value before replacing the
                // owner. Different fields of this setting retain their values.
                let mut next = current.clone();
                next.set_field(field, edit)?;
                *current = next;
                Ok(())
            },
        }
    }

    pub(crate) fn restore(
        self,
        screen: &mut ScreenState,
        field: &str,
        panel: &Panel,
        key: &str,
        value: Json,
    ) -> Result {
        if panel.readouts.contains_key(key) {
            (self.restore_readout)(screen.setting_mut(self.kind), field, &StoredReadout(value))
        } else {
            let value = match value {
                Json::Number(_) => SettingValue::Number(
                    serde_json::from_value(value)
                        .map_err(|error| Error::invalid(key, error.to_string()))?,
                ),
                Json::Bool(value) => SettingValue::Toggle(value),
                _ => return Ok(()),
            };
            self.edit(screen, field, value)
        }
    }

    pub(crate) fn install(self, screen: &mut ScreenState) {
        (self.initialize)(screen);
    }

    pub(crate) fn declare(self, screen: &ScreenState, panel: &mut Panel) -> Result {
        (self.declare)(screen.setting(self.kind).as_ref(), &(self.group)(), panel)
    }

    pub(crate) fn edit(self, screen: &mut ScreenState, field: &str, value: SettingValue) -> Result {
        (self.edit)(screen.setting_mut(self.kind), field, value)
    }
}

impl Shared {
    pub(crate) fn of<T: Settings>() -> Self {
        Self {
            name: type_name::<T>(),
            decode: crate::game::restart::decode::<T>,
            #[cfg(feature = "dev")]
            kind: TypeId::of::<T>(),
            group: group::<T>,
            declare: |world, group, panel| {
                world
                    .get::<T>()
                    .ok_or_else(missing::<T>)?
                    .declare(group, panel)
            },
            edit: |world, queued, field, value| {
                let mut next = queued
                    .iter()
                    .find_map(|value| value.any().downcast_ref::<T>())
                    .or_else(|| world.get::<T>())
                    .ok_or_else(missing::<T>)?
                    .clone();
                next.set_field(field, value)?;
                Ok(Arc::new(next))
            },
        }
    }

    pub(crate) fn declare(self, world: &Resources, panel: &mut Panel) -> Result {
        (self.declare)(world, &(self.group)(), panel)
    }
}

fn missing<T>() -> Error {
    Error::invalid(type_name::<T>(), "shared setting is not registered")
}

pub(crate) fn edit_value(panel: &mut Panel, key: &str, value: &Json) -> Result<SettingValue> {
    let id = panel.controls.find(key).ok_or_else(|| {
        let known = panel.controls.specs().iter().map(thrum_controls::Spec::key);
        crate::error::unknown_name("setting", key, known)
    })?;
    match value {
        Json::Number(value) => panel
            .controls
            .edit_display(id, value.as_f64().unwrap_or(f64::NAN)),
        Json::Bool(value) => panel.controls.edit_value(id, Value::Flag(*value)),
        _ => return Err(Error::invalid(key, "expected a number or toggle")),
    }
    .map_err(|error| control_error(&error))?;
    SettingValue::from_control(panel.controls.value(id))
        .ok_or_else(|| Error::invalid(key, "not a setting control"))
}

pub(crate) fn split(key: &str) -> Result<(&str, &str)> {
    key.split_once('.')
        .ok_or_else(|| Error::invalid(key, "use a setting name and field separated by a dot"))
}

#[derive(Default)]
pub(crate) struct Storage {
    pub(crate) path: Option<PathBuf>,
    /// The browser's saves, which keep a page's local settings in one slot.
    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    pub(crate) browser: Option<crate::save::browser::Browser>,
    written: Map<String, Json>,
    snapshots: Vec<Box<dyn Any + Send>>,
}

#[cfg(all(feature = "play", target_arch = "wasm32"))]
const SLOT: crate::Slot = crate::Slot::new("thrum-settings");

impl Storage {
    fn kept(&self) -> bool {
        #[cfg(all(feature = "play", target_arch = "wasm32"))]
        if self.browser.is_some() {
            return true;
        }
        self.path.is_some()
    }

    pub(crate) fn changed(&self, entries: &[Local], screen: &ScreenState) -> bool {
        self.kept()
            && (self.snapshots.len() != entries.len()
                || entries
                    .iter()
                    .zip(&self.snapshots)
                    .any(|(entry, snapshot)| {
                        !(entry.unchanged)(screen.setting(entry.kind).as_ref(), snapshot.as_ref())
                    }))
    }

    pub(crate) fn checkpoint(&mut self, entries: &[Local], screen: &ScreenState) {
        self.snapshots = entries
            .iter()
            .map(|entry| (entry.snapshot)(screen.setting(entry.kind).as_ref()))
            .collect();
    }

    pub(crate) fn read(&mut self) -> Result<Map<String, Json>> {
        #[cfg(all(feature = "play", target_arch = "wasm32"))]
        if let Some(browser) = &self.browser {
            return browser.read(SLOT).map_or_else(
                || Ok(Map::new()),
                |bytes| {
                    serde_json::from_slice(&bytes.0)
                        .map_err(|error| Error::invalid(SLOT.name(), error.to_string()))
                },
            );
        }
        let Some(path) = &self.path else {
            return Ok(Map::new());
        };
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| storage_error(path, error)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
            Err(error) => Err(storage_error(path, error)),
        }
    }

    pub(crate) fn sync(&mut self, panel: &Panel) -> Result {
        if !self.kept() {
            return Ok(());
        }
        let values: Map<String, Json> = panel
            .controls
            .specs()
            .iter()
            .filter_map(|spec| {
                let key = spec.key();
                let value = panel
                    .readouts
                    .get(key)
                    .cloned()
                    .or_else(|| panel.value(key).map(SettingValue::json))?;
                Some((key.to_owned(), value))
            })
            .collect();
        if self.written == values {
            return Ok(());
        }
        #[cfg(all(feature = "play", target_arch = "wasm32"))]
        if let Some(browser) = &self.browser {
            let bytes = serde_json::to_vec(&values)
                .map_err(|error| Error::invalid(SLOT.name(), error.to_string()))?;
            browser.enqueue(SLOT, Some(crate::save::SlotBytes(bytes)));
            self.written = values;
            return Ok(());
        }
        if let Some(path) = &self.path {
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent).map_err(|error| storage_error(path, error))?;
            }
            let bytes =
                serde_json::to_vec_pretty(&values).map_err(|error| storage_error(path, error))?;
            let next = path.with_extension(format!("{}.tmp", std::process::id()));
            std::fs::write(&next, bytes).map_err(|error| storage_error(path, error))?;
            std::fs::rename(next, path).map_err(|error| storage_error(path, error))?;
            self.written = values;
        }
        Ok(())
    }
}

fn storage_error(path: &std::path::Path, error: impl std::fmt::Display) -> Error {
    Error::invalid(path.display().to_string(), error.to_string())
}

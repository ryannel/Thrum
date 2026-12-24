use std::{
    any::{Any, TypeId},
    sync::Arc,
};

use serde_json::{Map, Value as Json};
use thrum_controls::{ControlError, Controls, Kind, Spec, Value};

use crate::{
    Error, Num, Resource, Result,
    frame::ScreenState,
    names::type_name,
    runtime::{Resources, ValueRef},
    save::file::KeptFile,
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
    note = "Use deterministic world fields such as Num for what the rules read. An f32 belongs to one screen: Game::local_options for what a player chooses, Game::local_settings for what you tune."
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
    /// What a player reads over these settings.
    ///
    /// ```
    /// use thrum::{Settings, __derive::SettingFields};
    /// #[derive(Settings)] struct LookAround { #[toggle(default = true)] on: bool }
    /// assert_eq!(LookAround::TITLE, "Look around");
    /// ```
    const TITLE: &'static str;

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
    /// One of several, by its place among them.
    ///
    /// ```
    /// use thrum::__derive::SettingValue;
    /// #[derive(thrum::Data)] enum Speed { Slow, Fast }
    /// assert_eq!(SettingValue::Choice(1), SettingValue::from(Speed::Fast));
    /// ```
    Choice(
        /// The place, from zero.
        /// ```
        /// let _ = thrum::__derive::SettingValue::Choice(0);
        /// ```
        usize,
    ),
}

impl<T: crate::Choice> From<T> for SettingValue {
    fn from(value: T) -> Self {
        Self::Choice(value.index())
    }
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
            Self::Choice(at) => Json::from(at),
        }
    }
}

/// The names of a choice in the code, which the machine's file keeps, and as a player reads them.
type Named = (&'static [&'static str], &'static [&'static str]);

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
    choices: std::collections::BTreeMap<String, Named>,
    clamps: Option<Vec<crate::game::reload::SettingClamp>>,
    current_shared: bool,
    /// Controls that a menu does not show, because this device has no use for them.
    hidden: Vec<String>,
}

/// For whom a setting is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum For {
    /// An option a player chooses in a menu, kept on their machine.
    Player,
    /// A value the maker tunes in the tools. No shipped game shows or keeps it.
    Maker,
}

#[derive(Clone, Copy)]
pub(crate) enum Owner {
    Local(Local),
    Shared(Shared),
}

impl Owner {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Local(local) => local.title,
            Self::Shared(shared) => shared.title,
        }
    }

    pub(crate) fn kind(self) -> TypeId {
        match self {
            Self::Local(local) => local.kind,
            Self::Shared(shared) => shared.kind,
        }
    }

    /// Its controls with the values the game itself gives them.
    pub(crate) fn defaults(self) -> Result<Panel> {
        let mut panel = Panel::default();
        panel.register(self, |panel| match self {
            Self::Local(local) => (local.defaults)(&(local.group)(), panel),
            Self::Shared(shared) => (shared.defaults)(&(shared.group)(), panel),
        })?;
        Ok(panel)
    }

    /// Its controls with the values they have: a local one's in `value`, a shared one's in the world
    /// and what waits to go there.
    pub(crate) fn now(
        self,
        value: Option<&dyn Any>,
        world: &Resources,
        queued: &[ValueRef],
    ) -> Result<Panel> {
        let mut panel = Panel::default();
        panel.register(self, |panel| match (self, value) {
            (Self::Local(local), Some(value)) => (local.declare)(value, &(local.group)(), panel),
            (Self::Shared(shared), _) => shared.declare(world, queued, panel),
            (Self::Local(_), None) => Ok(()),
        })?;
        Ok(panel)
    }

    /// Whether a player chooses it, so their machine keeps it.
    pub(crate) fn is_option(self) -> bool {
        match self {
            Self::Local(local) => local.whose == For::Player,
            Self::Shared(shared) => shared.is_option(),
        }
    }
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

    /// Leave out the controls whose keys `keeps` refuses.
    pub(crate) fn keep(&mut self, keeps: impl Fn(&str) -> bool) {
        let left = |key: &str| !keeps(key);
        self.hidden = self
            .controls
            .specs()
            .iter()
            .map(Spec::key)
            .filter(|key| left(key))
            .map(str::to_owned)
            .collect();
    }

    /// The controls it has, but for those left out.
    pub(crate) fn shown(&self) -> impl Iterator<Item = &Spec> {
        self.controls.specs().iter().filter(|spec| {
            !matches!(spec.kind(), Kind::Readout { .. })
                && !self.hidden.iter().any(|hidden| hidden == spec.key())
        })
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
        match self.controls.value(self.controls.find(key)?) {
            Value::Number(value) => Some(SettingValue::Number(*value)),
            Value::Flag(value) => Some(SettingValue::Toggle(*value)),
            Value::Text(label) => {
                let (_, labels) = self.choices.get(key)?;
                let at = labels.iter().position(|other| other == label)?;
                Some(SettingValue::Choice(at))
            }
            Value::Rows(_) => None,
        }
    }

    /// A control's value as the machine's file keeps it: a choice by its name in the code, which
    /// stays the same when its words or its place change.
    fn kept(&self, key: &str) -> Option<Json> {
        if let Some(value) = self.readouts.get(key) {
            return Some(value.clone());
        }
        match (self.value(key)?, self.choices.get(key)) {
            (SettingValue::Choice(at), Some((names, _))) => {
                names.get(at).map(|name| (*name).into())
            }
            (value, _) => Some(value.json()),
        }
    }

    /// A stored or typed value as this control takes it.
    fn read(&self, key: &str, value: &Json) -> Result<SettingValue> {
        match (value, self.choices.get(key)) {
            (Json::String(name), Some((names, labels))) => names
                .iter()
                .position(|other| other == name)
                .or_else(|| labels.iter().position(|other| other == name))
                .map(SettingValue::Choice)
                .ok_or_else(|| Error::invalid(key, format!("choose {}", labels.join(", ")))),
            (Json::Number(at), Some((names, labels))) => at
                .as_u64()
                .and_then(|at| usize::try_from(at).ok())
                .filter(|at| *at < names.len())
                .map(SettingValue::Choice)
                .ok_or_else(|| Error::invalid(key, format!("choose {}", labels.join(", ")))),
            (Json::Number(value), None) => serde_json::from_value(value.clone().into())
                .map(SettingValue::Number)
                .map_err(|error| Error::invalid(key, error.to_string())),
            (Json::Bool(value), None) => Ok(SettingValue::Toggle(*value)),
            (_, None) => Err(Error::invalid(key, "expected a number or toggle")),
            (_, Some(_)) => Err(Error::invalid(key, "expected one of the choices")),
        }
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

    /// A value from the machine's file, held to the range its slider has today.
    pub(crate) fn stored(&self, key: &str, value: &Json) -> Result<SettingValue> {
        Ok(self.within_range(key, self.read(key, value)?))
    }

    /// Hold a stored number to the range its slider has today.
    fn within_range(&self, key: &str, value: SettingValue) -> SettingValue {
        let kind = self
            .controls
            .find(key)
            .map(|id| self.controls.specs()[id.index()].kind());
        match (value, kind) {
            (SettingValue::Number(value), Some(&Kind::Slider { min, max, .. })) => {
                SettingValue::Number(value.clamp(min, max))
            }
            (value, _) => value,
        }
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

    /// Declare a choice of several in the shared typed controls model.
    ///
    /// ```
    /// use thrum::__derive::{Panel, SettingValue};
    /// #[derive(thrum::Data)] enum Speed { Slow, Fast }
    /// let mut panel = Panel::default();
    /// panel.choice("feel.speed", "Speed", &Speed::Fast).unwrap();
    /// assert_eq!(panel.value("feel.speed"), Some(SettingValue::Choice(1)));
    /// ```
    ///
    /// # Errors
    /// The key or label is invalid.
    pub fn choice<T: crate::Choice>(&mut self, key: &str, label: &str, value: &T) -> Result {
        let chosen = T::LABELS.get(value.index()).copied().unwrap_or_default();
        self.controls
            .text_choices(key, label, chosen, T::LABELS)
            .map_err(|error| control_error(&error))?;
        self.choices.insert(key.to_owned(), (T::NAMES, T::LABELS));
        Ok(())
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
    pub(crate) whose: For,
    pub(crate) kind: TypeId,
    pub(crate) name: &'static str,
    group: fn() -> String,
    initialize: fn(&mut ScreenState),
    snapshot: fn(&dyn Any) -> Box<dyn Any + Send>,
    unchanged: fn(&dyn Any, &dyn Any) -> bool,
    declare: fn(&dyn Any, &str, &mut Panel) -> Result,
    edit: fn(&mut dyn Any, &str, SettingValue) -> Result,
    /// What its player reads over its controls.
    pub(crate) title: &'static str,
    /// Declare it as the game has it, before its player chose anything.
    defaults: fn(&str, &mut Panel) -> Result,
    restore_readout: fn(&mut dyn Any, &str, &StoredReadout) -> Result,
}

#[derive(Clone, Copy)]
pub(crate) struct Shared {
    pub(crate) whose: For,
    pub(crate) name: &'static str,
    pub(crate) decode: crate::runtime::DecodeValue,
    pub(crate) kind: TypeId,
    group: fn() -> String,
    declare: fn(&Resources, &[ValueRef], &str, &mut Panel) -> Result,
    pub(crate) edit: fn(&Resources, &[ValueRef], &str, SettingValue) -> Result<ValueRef>,
    snapshot: fn(&Resources, &[ValueRef]) -> Box<dyn Any + Send>,
    unchanged: fn(&Resources, &[ValueRef], &dyn Any) -> bool,
    pub(crate) title: &'static str,
    defaults: fn(&str, &mut Panel) -> Result,
    pub(crate) at_defaults: fn(&Resources, &[ValueRef]) -> bool,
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
    pub(crate) fn of<T: SettingFields>(whose: For) -> Self {
        Self {
            whose,
            kind: TypeId::of::<T>(),
            name: type_name::<T>(),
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
            title: T::TITLE,
            defaults: |group, panel| T::default().declare(group, panel),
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
            self.edit(screen, field, panel.stored(key, &value)?)
        }
    }

    pub(crate) fn install(self, screen: &mut ScreenState) {
        (self.initialize)(screen);
    }

    /// Change a value of it that a frame function holds.
    pub(crate) fn change(self, value: &mut dyn Any, field: &str, to: SettingValue) -> Result {
        (self.edit)(value, field, to)
    }

    pub(crate) fn declare(self, screen: &ScreenState, panel: &mut Panel) -> Result {
        (self.declare)(screen.setting(self.kind).as_ref(), &(self.group)(), panel)
    }

    pub(crate) fn edit(self, screen: &mut ScreenState, field: &str, value: SettingValue) -> Result {
        (self.edit)(screen.setting_mut(self.kind), field, value)
    }
}

impl Shared {
    pub(crate) fn of<T: Settings>(whose: For) -> Self {
        Self {
            whose,
            name: type_name::<T>(),
            decode: crate::game::restart::decode::<T>,
            kind: TypeId::of::<T>(),
            group: group::<T>,
            declare: |world, queued, group, panel| {
                current::<T>(world, queued)
                    .ok_or_else(missing::<T>)?
                    .declare(group, panel)
            },
            edit: |world, queued, field, value| {
                let mut next = current::<T>(world, queued)
                    .ok_or_else(missing::<T>)?
                    .clone();
                next.set_field(field, value)?;
                Ok(Arc::new(next))
            },
            snapshot: |world, queued| Box::new(current::<T>(world, queued).cloned()),
            unchanged: |world, queued, snapshot| {
                snapshot.downcast_ref::<Option<T>>().map(Option::as_ref)
                    == Some(current::<T>(world, queued))
            },
            title: T::TITLE,
            defaults: |group, panel| T::default().declare(group, panel),
            at_defaults: |world, queued| current::<T>(world, queued) == Some(&T::default()),
        }
    }

    /// Whether a player chooses it, so their machine keeps it.
    pub(crate) fn is_option(&self) -> bool {
        self.whose == For::Player
    }

    /// Its value with what a machine keeps of it, if that is another than the game's own. What
    /// cannot be read is left, and said when the file is next looked at.
    pub(crate) fn chosen_in(self, world: &Resources, kept: &Map<String, Json>) -> Option<ValueRef> {
        let mut panel = Panel::default();
        panel
            .register(Owner::Shared(self), |panel| self.declare(world, &[], panel))
            .ok()?;
        let mut chosen = Vec::new();
        for (key, value) in kept {
            if panel.owner(key).is_some()
                && let Ok((_, field)) = split(key)
                && let Ok(value) = panel.stored(key, value)
                && let Ok(next) = (self.edit)(world, &chosen, field, value)
            {
                chosen = vec![next];
            }
        }
        let own = (self.at_defaults)(world, &chosen);
        chosen.pop().filter(|_| !own)
    }

    /// Declare its controls with the values it is about to have.
    pub(crate) fn declare(
        self,
        world: &Resources,
        queued: &[ValueRef],
        panel: &mut Panel,
    ) -> Result {
        (self.declare)(world, queued, &(self.group)(), panel)
    }
}

/// A shared setting's value once the tick admits what is queued.
fn current<'a, T: Settings>(world: &'a Resources, queued: &'a [ValueRef]) -> Option<&'a T> {
    queued
        .iter()
        .find_map(|value| value.any().downcast_ref::<T>())
        .or_else(|| world.get::<T>())
}

fn missing<T>() -> Error {
    Error::invalid(type_name::<T>(), "shared setting is not registered")
}

pub(crate) fn edit_value(panel: &mut Panel, key: &str, value: &Json) -> Result<SettingValue> {
    let id = panel.controls.find(key).ok_or_else(|| {
        let known = panel.controls.specs().iter().map(Spec::key);
        crate::error::unknown_name("setting", key, known)
    })?;
    let edited = match (value, panel.choices.get(key)) {
        (value, Some((_, labels))) => {
            let SettingValue::Choice(at) = panel.read(key, value)? else {
                return Err(Error::invalid(key, "expected one of the choices"));
            };
            let label = labels[at].to_owned();
            panel.controls.edit_value(id, Value::Text(label))
        }
        (Json::Number(value), None) => panel
            .controls
            .edit_display(id, value.as_f64().unwrap_or(f64::NAN)),
        (Json::Bool(value), None) => panel.controls.edit_value(id, Value::Flag(*value)),
        _ => return Err(Error::invalid(key, "expected a number or toggle")),
    };
    edited.map_err(|error| control_error(&error))?;
    panel
        .value(key)
        .ok_or_else(|| Error::invalid(key, "not a setting control"))
}

pub(crate) fn split(key: &str) -> Result<(&str, &str)> {
    key.split_once('.')
        .ok_or_else(|| Error::invalid(key, "use a setting name and field separated by a dot"))
}

/// Where a machine keeps its player's options.
#[derive(Default)]
pub(crate) struct Storage {
    pub(crate) file: KeptFile,
    /// Stored values of options this build does not declare, written back as they were.
    pub(crate) carried: Map<String, Json>,
    /// What this player chose for the whole game, while they play in somebody else's.
    own: Map<String, Json>,
    written: Map<String, Json>,
    snapshots: Vec<Box<dyn Any + Send>>,
}

/// The slot that keeps them in a browser.
#[cfg(all(feature = "play", target_arch = "wasm32"))]
pub(crate) const SLOT: crate::Slot = crate::Slot::new("thrum-settings");

/// The options a file holds, by their keys.
pub(crate) fn kept_in(file: &KeptFile) -> Result<Map<String, Json>> {
    file.read()?.map_or_else(
        || Ok(Map::new()),
        |bytes| {
            serde_json::from_slice(&bytes)
                .map_err(|error| Error::invalid("settings", error.to_string()))
        },
    )
}

/// Everything a player has chosen, on the screen and in the world.
pub(crate) struct Chosen<'a> {
    pub(crate) local: Vec<Local>,
    /// None while the world is another player's.
    pub(crate) shared: Vec<Shared>,
    pub(crate) screen: &'a ScreenState,
    pub(crate) world: &'a Resources,
    pub(crate) queued: &'a [ValueRef],
}

impl Chosen<'_> {
    /// Their controls, with the values the tick is about to have.
    pub(crate) fn panel(&self) -> Result<Panel> {
        let mut panel = Panel::default();
        for &entry in &self.local {
            panel.register(Owner::Local(entry), |panel| {
                entry.declare(self.screen, panel)
            })?;
        }
        for &entry in &self.shared {
            panel.register(Owner::Shared(entry), |panel| {
                entry.declare(self.world, self.queued, panel)
            })?;
        }
        Ok(panel)
    }
}

impl Storage {
    pub(crate) fn changed(&self, options: &Chosen<'_>) -> bool {
        self.file.is_kept()
            && (self.snapshots.len() != options.local.len() + options.shared.len()
                || options
                    .local
                    .iter()
                    .zip(&self.snapshots)
                    .any(|(entry, before)| {
                        !(entry.unchanged)(
                            options.screen.setting(entry.kind).as_ref(),
                            before.as_ref(),
                        )
                    })
                || options
                    .shared
                    .iter()
                    .zip(&self.snapshots[options.local.len()..])
                    .any(|(entry, before)| {
                        !(entry.unchanged)(options.world, options.queued, before.as_ref())
                    }))
    }

    pub(crate) fn checkpoint(&mut self, options: &Chosen<'_>) {
        let local = options
            .local
            .iter()
            .map(|entry| (entry.snapshot)(options.screen.setting(entry.kind).as_ref()));
        let shared = options
            .shared
            .iter()
            .map(|entry| (entry.snapshot)(options.world, options.queued));
        self.snapshots = local.chain(shared).collect();
    }

    pub(crate) fn read(&self) -> Result<Map<String, Json>> {
        kept_in(&self.file)
    }

    /// Write the player's options where they have changed.
    pub(crate) fn sync(&mut self, panel: &Panel) -> Result {
        if !self.file.is_kept() {
            return Ok(());
        }
        let values = self.options(panel);
        if self.written != values {
            let bytes = serde_json::to_vec_pretty(&values)
                .map_err(|error| Error::invalid("settings", error.to_string()))?;
            self.file.write(bytes);
            self.written = values;
        }
        Ok(())
    }

    /// Every option's value now, as the file holds them.
    fn options(&mut self, panel: &Panel) -> Map<String, Json> {
        for (key, value) in values(panel, Owner::is_option) {
            if matches!(panel.owner(&key), Some(Owner::Shared(_))) {
                self.own.insert(key, value);
            }
        }
        let mut options = self.carried.clone();
        options.extend(self.own.clone());
        options.extend(values(panel, Owner::is_option));
        options
    }

    /// Take over the file and what it was last given, and return every value of this screen's.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(crate) fn carry_on(&mut self, from: &mut Self, panel: &Panel) -> Map<String, Json> {
        self.file = std::mem::take(&mut from.file);
        self.written = std::mem::take(&mut from.written);
        self.own = std::mem::take(&mut from.own);
        let mut all = std::mem::take(&mut from.carried);
        all.extend(values(panel, |_| true));
        all
    }
}

/// The player's options of a panel, as a machine's file holds them.
#[cfg(all(
    feature = "dev",
    feature = "play",
    any(target_os = "macos", target_arch = "wasm32")
))]
pub(crate) fn options(panel: &Panel) -> Map<String, Json> {
    values(panel, Owner::is_option).collect()
}

/// The values of a panel's settings, as a machine's file holds them.
fn values(panel: &Panel, includes: impl Fn(Owner) -> bool) -> impl Iterator<Item = (String, Json)> {
    panel.controls.specs().iter().filter_map(move |spec| {
        let key = spec.key();
        includes(panel.owner(key)?)
            .then(|| panel.kept(key))
            .flatten()
            .map(|value| (key.to_owned(), value))
    })
}

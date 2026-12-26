//! Development-only reflection and connection support. World edits are retained tick inputs.

use crate::{Error, Result};
use serde_json::Value;

/// JSON field or group of fields copied for the dev link.
#[doc(hidden)]
pub type FieldValue = Value;

/// Build the field object of a game-data derive.
#[doc(hidden)]
pub fn fields_value<const N: usize>(fields: [(&str, FieldValue); N]) -> FieldValue {
    Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

/// Refuse a missing or uneditable path in a dev link field request.
pub(crate) fn field_missing(field: &[String]) -> Error {
    Error::invalid(field.join("."), "no writable field at that path")
}

/// Refuse a path into a value that has the `known` fields and not the one asked for.
#[doc(hidden)]
pub fn field_unknown(field: &[String], known: &[&str]) -> Error {
    match field.first() {
        Some(name) => crate::error::unknown_name("field", name, known.iter().copied()),
        None => Error::invalid(
            "dev field",
            format!("expected an object with some of {}", known.join(", ")),
        ),
    }
}

pub(crate) fn select_field(mut fields: Value, field: &[String]) -> Result<Value> {
    for key in field {
        if let Value::Object(object) = &fields
            && !object.contains_key(key)
        {
            let known = object.keys().map(String::as_str);
            return Err(crate::error::unknown_name("field", key, known));
        }
        let child = match &mut fields {
            Value::Object(object) => object.remove(key),
            Value::Array(values) => key
                .parse::<usize>()
                .ok()
                .and_then(|index| values.get_mut(index))
                .map(Value::take),
            _ => None,
        };
        fields = child.ok_or_else(|| field_missing(field))?;
    }
    Ok(fields)
}

pub(crate) fn array(value: &Value, length: std::ops::RangeInclusive<usize>) -> Result<&[Value]> {
    value
        .as_array()
        .filter(|values| length.contains(&values.len()))
        .map(Vec::as_slice)
        .ok_or_else(|| {
            Error::invalid(
                "dev field",
                format!("expected an array with {length:?} values"),
            )
        })
}

pub(crate) fn scalar<T: serde::de::DeserializeOwned>(field: &[String], value: &Value) -> Result<T> {
    if !field.is_empty() {
        return Err(field_missing(field));
    }
    serde_json::from_value(value.clone())
        .map_err(|error| Error::invalid("dev field", error.to_string()))
}

pub(crate) fn names_match(full: &str, name: &str) -> bool {
    full == name || full.rsplit("::").next() == Some(name)
}

/// A type's name without lifetimes or the modules its parts live in, as in `PerPlayer<Score>`.
pub(crate) fn short_type(full: &str) -> String {
    let full = full.replace("'_, ", "").replace("<'_>", "");
    let mut short = String::new();
    let mut word = String::new();
    for character in full.chars() {
        if character.is_alphanumeric() || matches!(character, '_' | ':') {
            word.push(character);
        } else {
            short.push_str(word.rsplit("::").next().unwrap_or_default());
            word.clear();
            short.push(character);
        }
    }
    short + word.rsplit("::").next().unwrap_or_default()
}

/// The shape of a sequence: `name` over a plain item, or the item's own shape beside its length.
pub(crate) fn sequence_shape(item: Value, length: &str, count: usize) -> Value {
    match item {
        Value::String(item) if length == "length" => format!("[{item}; {count}]").into(),
        Value::String(item) => format!("List<{item}, {count}>").into(),
        item => serde_json::json!({"list": item, length: count}),
    }
}

/// The shape of an enum: its variants' names when they hold nothing, or each variant's fields.
#[doc(hidden)]
pub fn variants_shape(variants: Vec<FieldValue>) -> FieldValue {
    if variants
        .iter()
        .all(|variant| variant.as_object().is_some_and(|fields| fields.len() == 1))
    {
        let names: Vec<_> = variants
            .into_iter()
            .map(|mut variant| variant["$variant"].take())
            .collect();
        serde_json::json!({ "$variant": names })
    } else {
        serde_json::json!({ "one_of": variants })
    }
}

pub(crate) trait ComponentEdit: Send + Sync {
    fn apply(&self, entity: crate::Entity, changes: &mut crate::entity::Changes);
}

pub(crate) struct SetComponent<T>(pub(crate) T);

impl<T: crate::Data> ComponentEdit for SetComponent<T> {
    fn apply(&self, entity: crate::Entity, changes: &mut crate::entity::Changes) {
        changes.dev_set(entity, self.0.clone());
    }
}

#[derive(Clone)]
pub(crate) enum WorldEdit {
    Component(crate::Entity, std::sync::Arc<dyn ComponentEdit>),
    Resource(crate::runtime::ValueRef),
    Spawn(std::sync::Arc<crate::prefab::Prepared>),
    Despawn(crate::Entity),
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use std::time::Instant;
#[cfg(target_arch = "wasm32")]
pub(crate) use web_time::Instant;

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

pub(crate) struct Profile {
    pub(crate) active: bool,
    rows: Box<[AtomicU64]>,
    /// Each rule's time and runs over the ticks since the host last took them, for frame costs.
    call: Box<[(AtomicU64, AtomicU32)]>,
    call_ticks: AtomicU32,
    starting_scene: AtomicUsize,
    work: AtomicU64,
}

impl Profile {
    pub(crate) fn new(slots: usize) -> Self {
        Self {
            active: true,
            starting_scene: AtomicUsize::default(),
            rows: (0..slots).map(|_| AtomicU64::default()).collect(),
            call: (0..slots)
                .map(|_| (AtomicU64::default(), AtomicU32::default()))
                .collect(),
            call_ticks: AtomicU32::default(),
            work: AtomicU64::default(),
        }
    }

    /// Take each rule's time and runs over the ticks since the last take, and those ticks.
    pub(crate) fn take_call(&self) -> (u32, Vec<(usize, u64, u32)>) {
        let rules = self
            .call
            .iter()
            .enumerate()
            .filter_map(|(index, (nanos, runs))| {
                let runs = runs.swap(0, Relaxed);
                let nanos = nanos.swap(0, Relaxed);
                (runs > 0).then_some((index, nanos, runs))
            })
            .collect();
        (self.call_ticks.swap(0, Relaxed), rules)
    }

    pub(crate) fn clock(&self) -> Instant {
        self.work.fetch_add(1, Relaxed);
        Instant::now()
    }

    pub(crate) fn record(&self, index: usize, start: Instant) {
        let nanos = self.clock().saturating_duration_since(start).as_nanos();
        let nanos = u64::try_from(nanos).unwrap_or(u64::MAX);
        self.rows[index].fetch_add(nanos, Relaxed);
        let (call, runs) = &self.call[index];
        call.fetch_add(nanos, Relaxed);
        runs.fetch_add(1, Relaxed);
    }

    pub(crate) fn begin_tick(&self, scene: usize) {
        self.call_ticks.fetch_add(1, Relaxed);
        self.starting_scene.store(scene, Relaxed);
        for row in &self.rows {
            row.store(0, Relaxed);
        }
    }

    pub(crate) fn starting_scene(&self) -> usize {
        self.starting_scene.load(Relaxed)
    }

    pub(crate) fn nanos(&self, index: usize) -> u64 {
        self.rows[index].load(Relaxed)
    }

    pub(crate) fn count_prefab(&self) {
        self.work.fetch_add(1, Relaxed);
    }

    pub(crate) fn work(&self) -> u64 {
        self.work.load(Relaxed)
    }
}

#[derive(serde::Serialize)]
pub(crate) struct RuleTime {
    pub(crate) scene: &'static str,
    pub(crate) phase: Option<FieldValue>,
    pub(crate) rule: &'static str,
    pub(crate) nanos: u64,
}

/// Sampled control changes accepted by the dev link.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionEdit {
    /// Hold a button. The edge is supplied by the game when the hold begins.
    Hold {
        /// Whether this sample begins the hold.
        #[serde(skip)]
        edge: bool,
    },
    /// Release a held button or give steering back to the device.
    Release,
    /// Press and release across the next sample.
    Press,
    /// Steer an axis, stick, heading, aim or zoom, in turns for headings and aims.
    Steer {
        /// Value for an axis, heading or zoom, horizontal value for a stick, or an aim's yaw.
        x: f32,
        /// Vertical value for a stick, or an aim's pitch.
        #[serde(default)]
        y: f32,
    },
    /// A typed absolute heading, normalized from a steering request.
    #[serde(skip)]
    Heading {
        /// The angle supplied by the linked device.
        angle: crate::Angle,
    },
    /// A typed absolute aim, normalized from a steering request.
    #[serde(skip)]
    Aim {
        /// The turn and lift supplied by the linked device.
        aim: crate::Aim,
    },
    /// A typed zoom, normalized from a steering request.
    #[serde(skip)]
    Zoom {
        /// How many times larger things are drawn.
        times: f32,
    },
}

impl ActionEdit {
    /// Whether the edit places a look, which stays where it was put rather than being held.
    pub(crate) const fn places_look(self) -> bool {
        matches!(
            self,
            Self::Heading { .. } | Self::Aim { .. } | Self::Zoom { .. }
        )
    }

    /// Whether the edit stands while its action's context is away, as an aim holds still.
    pub(crate) const fn holds_still(self) -> bool {
        matches!(self, Self::Aim { .. } | Self::Zoom { .. })
    }

    pub(crate) fn direction(self) -> Result<(f32, f32)> {
        match self {
            Self::Release => Ok((0.0, 0.0)),
            Self::Steer { x, y } if x.is_finite() && y.is_finite() => Ok((x, y)),
            _ => Err(Error::invalid(
                "dev input",
                "expected a finite steering value",
            )),
        }
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct SeatAction {
    pub(crate) seat: usize,
    pub(crate) map: String,
    pub(crate) field: String,
    pub(crate) edit: ActionEdit,
    #[serde(default)]
    pub(crate) ticks: Option<u32>,
}

impl SeatAction {
    pub(crate) fn same_control(&self, other: &Self) -> bool {
        self.seat == other.seat && self.map == other.map && self.field == other.field
    }
}

/// A virtual device control tied to the player's stay. The screen binding
/// epoch gates a hold or press. For an absolute heading it records whether
/// the request arrived in context, or which epoch last sampled the angle.
pub(crate) struct LinkedAction {
    pub(crate) action: SeatAction,
    pub(crate) player: crate::Player,
    pub(crate) context: Option<crate::InputContext>,
    pub(crate) epoch: Option<u64>,
}

impl LinkedAction {
    pub(crate) fn eligible(&self, screen: &crate::frame::input::ScreenInput) -> bool {
        self.epoch.is_some() && self.epoch == screen.binding_epoch(self.context)
    }
}

pub use thrum_link::costs;
#[cfg(feature = "play")]
#[cfg_attr(
    not(any(target_os = "macos", target_os = "ios", target_arch = "wasm32")),
    expect(dead_code, reason = "only a game with a picture is pointed at")
)]
pub(crate) mod pointing;
mod wire;
#[cfg(all(feature = "play", target_os = "macos"))]
pub(crate) use wire::PixelAsk;
pub(crate) use wire::VERSION;

pub(crate) use wire::{
    Address, Connection, CostOperation, EntityWatch, Envelope, Group, Layers, PendingCodeReload,
    PictureAsk, Pointed, Request, SceneValue,
};

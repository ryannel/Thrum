//! The lobby's typed setting. Rendering edits a copy and sends only a change.

use std::{
    any::{TypeId, type_name},
    sync::Arc,
};

use super::{Lobby, Panel};
use crate::{
    Content, ContentType, Error, Res, Resource, Result, Scene, SceneType, Screen, Ui,
    runtime::{DecodeValue, Value, ValueRef},
};

/// The screen function supplying a standard lobby's host panel.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Resource, Default)] struct Setup(u32);
/// fn panel(ui: &mut Ui<'_>, setup: &mut Setup) {
///     if ui.button("Hard").clicked() { setup.0 = 2; }
/// }
/// let _lobby = Lobby::standard().host_panel(panel);
/// ```
#[doc(hidden)]
pub trait HostPanel<T, M> {
    /// Register this screen function on the lobby.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn panel(_: &mut Ui<'_>, _: &mut Score) {}
    /// #[derive(Resource, Default)] struct Score(u32);
    /// let _lobby = Lobby::standard().host_panel(panel);
    /// ```
    fn add_to(self, scene: &mut Scene<Lobby>);
}

impl<T, F> HostPanel<T, ()> for F
where
    T: Resource + Default,
    F: FnMut(&mut Ui<'_>, &mut T) + Send + 'static,
{
    fn add_to(mut self, scene: &mut Scene<Lobby>) {
        scene.each_frame(
            move |mut ui: Ui<'_>, value: Res<'_, T>, mut panel: Screen<'_, Panel>| {
                edit::<T>(&mut panel, &value, |value| self(&mut ui, value));
            },
        );
    }
}

impl<T, C, F> HostPanel<T, (C,)> for F
where
    T: Resource + Default,
    C: ContentType,
    F: FnMut(&mut Ui<'_>, &mut T, Content<'_, C>) + Send + 'static,
{
    fn add_to(mut self, scene: &mut Scene<Lobby>) {
        scene.each_frame(
            move |mut ui: Ui<'_>,
                  value: Res<'_, T>,
                  content: Content<'_, C>,
                  mut panel: Screen<'_, Panel>| {
                edit::<T>(&mut panel, &value, |value| self(&mut ui, value, content));
            },
        );
    }
}

fn edit<T: Resource>(panel: &mut Panel, value: &T, edit: impl FnOnce(&mut T)) {
    if !panel.can_configure {
        return;
    }
    let mut draft = value.clone();
    edit(&mut draft);
    if !value.same_encoding(&draft) {
        panel.setup_requested = Some(Arc::new(draft));
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SetupWire {
    pub(crate) kind: TypeId,
    pub(crate) name: &'static str,
    pub(crate) decode: DecodeValue,
    pub(crate) schema: u128,
}

impl SetupWire {
    pub(super) fn of<T: Resource>() -> Self {
        Self {
            kind: TypeId::of::<T>(),
            name: type_name::<T>(),
            schema: T::SCHEMA_ID,
            decode: crate::game::restart::decode::<T>,
        }
    }
}

type Choose = dyn Fn(&dyn Value) -> Option<ValueRef> + Send + Sync;

pub(in crate::game) struct SetupSelector {
    pub(super) scene: TypeId,
    pub(in crate::game) setup: SetupWire,
    pub(in crate::game) name: &'static str,
    named: bool,
    choose: Box<Choose>,
}

impl SetupSelector {
    pub(super) fn of<T, S, F>(choose: F) -> Self
    where
        T: Resource + Default,
        S: SceneType,
        F: Fn(&T) -> S + Send + Sync + 'static,
    {
        Self {
            scene: TypeId::of::<S>(),
            setup: SetupWire::of::<T>(),
            name: type_name::<F>(),
            named: crate::rule::RuleIdentity::of::<F>().id().is_some(),
            choose: Box::new(move |value| {
                value
                    .any()
                    .downcast_ref::<T>()
                    .map(|value| -> ValueRef { Arc::new(choose(value)) })
            }),
        }
    }

    pub(in crate::game) fn check(&self, module: Option<crate::RulesModule>) -> Result {
        let module = module
            .ok_or_else(|| Error::invalid(self.name, "starts_with needs a checked rules module"))?;
        module.check(self.name, self.named, "starts_with")
    }

    pub(super) fn pick(&self, value: &dyn Value) -> Option<ValueRef> {
        (self.choose)(value)
    }
}

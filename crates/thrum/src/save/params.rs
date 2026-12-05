use std::{
    any::{Any, TypeId, type_name},
    sync::Arc,
};

use crate::{
    Loaded, Result, SaveStatus, SaveType, Slot,
    frame::{EventCursor, FrameArgument, FrameContext},
    rule::params::{Context, Param, ParameterList, ReadContext, ReadOnly},
    scene::Landing,
};

#[derive(Clone, Copy)]
pub(crate) struct SaveRequest {
    pub(crate) kind: TypeId,
    pub(crate) name: &'static str,
    pub(crate) slot: Slot,
}

impl SaveRequest {
    pub(crate) fn for_type<T: SaveType>(slot: Slot) -> Self {
        Self {
            kind: TypeId::of::<T>(),
            name: type_name::<T>(),
            slot,
        }
    }
}

/// Ask a registered capture to write the committed result of this tick.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Save)] struct Checkpoint(u32);
/// fn shrine(mut saving: Saving) { saving.request::<Checkpoint>(Slot::AUTO); }
/// ```
pub struct Saving<'a>(&'a mut Vec<SaveRequest>);

impl Saving<'_> {
    /// Queue a typed capture, to be run only if the tick commits.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Checkpoint(u32);
    /// fn bank(mut saving: Saving) { saving.request::<Checkpoint>(Slot::AUTO); }
    /// ```
    pub fn request<T: SaveType>(&mut self, slot: Slot) {
        self.0.push(SaveRequest::for_type::<T>(slot));
    }
}

// SAFETY: Scratch owns the requests until they are added to the candidate.
#[expect(unsafe_code, reason = "trusted SDK save parameter")]
unsafe impl Param for Saving<'_> {
    type State = SaveRequests;
    type Item<'a> = Saving<'a>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.writer::<SaveRequests>(name);
    }

    fn read(state: &mut Self::State, _: &ReadContext<'_>) -> Result {
        state.0.clear();
        Ok(())
    }

    fn item<'a>(state: &'a mut Self::State, _: &ReadContext<'_>) -> Self::Item<'a> {
        Saving(&mut state.0)
    }

    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        context.candidate.save_requests.append(&mut state.0);
        Ok(())
    }
}

#[doc(hidden)]
#[derive(Default)]
/// Scratch for a rule’s committed save requests.
/// ```
/// use thrum::prelude::*;
/// #[derive(Save)] struct Checkpoint;
/// fn request(mut saves: Saving<'_>) { saves.request::<Checkpoint>(Slot::AUTO); }
/// ```
pub struct SaveRequests(pub(crate) Vec<SaveRequest>);

/// The typed save admitted for the current scene entry, if any.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Save)] struct Checkpoint(u32);
/// fn start(save: Restored<Checkpoint>) { let _ = save.get(); }
/// ```
pub struct Restored<'a, T>(Option<&'a T>);

impl<T: SaveType> Restored<'_, T> {
    /// Read the save during entry. Other rules receive `None`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Checkpoint(u32);
    /// fn start(save: Restored<Checkpoint>) { let _ = save.get(); }
    /// ```
    pub const fn get(&self) -> Option<&T> {
        self.0
    }
}

// SAFETY: The loan is to an immutable save scoped to the current invocation.
#[expect(unsafe_code, reason = "trusted SDK restore parameter")]
unsafe impl<T: SaveType> Param for Restored<'_, T> {
    type State = Option<Arc<T>>;
    type Item<'a> = Restored<'a, T>;

    fn describe(_: &str, list: &mut ParameterList) {
        #[cfg(not(feature = "multiplayer"))]
        let _ = list;
        #[cfg(feature = "multiplayer")]
        list.confirmed_only("Restored");
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = if matches!(context.stage, Landing::EnteringScene) {
            context
                .candidate
                .restored
                .as_ref()
                .and_then(|save| Arc::downcast::<T>(Arc::clone(save)).ok())
        } else {
            None
        };
        Ok(())
    }
    fn item<'a>(state: &'a mut Self::State, _: &ReadContext<'_>) -> Self::Item<'a> {
        Restored(state.as_deref())
    }
}

impl<T: SaveType> ReadOnly for Restored<'_, T> {}

pub(crate) type RestoredValue = Arc<dyn Any + Send + Sync>;

#[cfg(feature = "multiplayer")]
#[derive(Clone, Copy, Default)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "only the match rehearsal instantiates it until the platform drivers are wired"
    )
)]
pub(crate) enum ScreenSaveRole {
    #[default]
    Local,
    Guest,
    WindowlessMatch,
}

#[cfg(feature = "multiplayer")]
#[derive(Default)]
pub(crate) struct ScreenSaveAccess {
    pub(crate) role: ScreenSaveRole,
    pub(crate) refused: std::cell::RefCell<Vec<(Slot, &'static str)>>,
}

#[cfg(feature = "multiplayer")]
impl ScreenSaveAccess {
    pub(crate) const fn denied(&self) -> bool {
        !matches!(self.role, ScreenSaveRole::Local)
    }

    pub(crate) fn refuse(&self, slot: Slot, restoring: bool) -> bool {
        let reason = match self.role {
            ScreenSaveRole::Local => return false,
            ScreenSaveRole::Guest => "only the host's screen can save or restore in a match",
            ScreenSaveRole::WindowlessMatch if restoring => {
                "this match has no host screen. Restore through the lobby's continues declaration"
            }
            ScreenSaveRole::WindowlessMatch => "this match has no host screen that can save",
        };
        self.refused.borrow_mut().push((slot, reason));
        true
    }
}

/// A frame's view of local save slots and its route to request a capture.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Save)] struct Checkpoint(u32);
/// fn menu(saves: Saves) { let _ = saves.can_save::<Checkpoint>(); }
/// ```
pub struct Saves<'a>(&'a FrameContext<'a>);

impl Saves<'_> {
    /// Whether this screen may save this type from the last committed world.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Checkpoint(u32);
    /// fn menu(saves: Saves) { let _ = saves.can_save::<Checkpoint>(); }
    /// ```
    pub fn can_save<T: SaveType>(&self) -> bool {
        #[cfg(feature = "multiplayer")]
        if self.0.match_saves.denied() {
            return false;
        }
        self.0.player == crate::Player::FIRST && self.0.saves.allowed(TypeId::of::<T>())
    }

    /// Save this picture's committed world without advancing either clock.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Checkpoint(u32);
    /// fn bank(saves: Saves) { saves.save::<Checkpoint>(Slot::AUTO); }
    /// ```
    pub fn save<T: SaveType>(&self, slot: Slot) {
        #[cfg(feature = "multiplayer")]
        if self.0.match_saves.refuse(slot, false) {
            return;
        }
        if self.can_save::<T>() {
            self.0
                .save_requests
                .borrow_mut()
                .push(SaveRequest::for_type::<T>(slot));
        }
    }

    /// Read the slot using the requested type's version chain.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Checkpoint(u32);
    /// fn can_continue(saves: Saves) -> bool {
    ///     matches!(saves.peek::<Checkpoint>(Slot::AUTO), Loaded::Ready(_))
    /// }
    /// ```
    pub fn peek<T: SaveType>(&self, slot: Slot) -> Loaded<T> {
        match self.0.saves.slot_bytes(slot) {
            Ok(Some(bytes)) => bytes.read_at(
                self.0.save_content,
                Some(self.0.save_prefabs),
                self.0.frame.tick,
            ),
            Ok(None) => Loaded::Missing,
            Err(error) => Loaded::Failed(error.to_string()),
        }
    }

    /// Read the last write's status.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn written(saves: Saves) -> bool { matches!(saves.status(Slot::AUTO), SaveStatus::Written { .. }) }
    /// ```
    pub fn status(&self, slot: Slot) -> SaveStatus {
        self.0.saves.status(slot)
    }
}

impl FrameArgument for Saves<'_> {
    type Scratch = ();
    type Item<'a> = Saves<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Self::Item<'a>> {
        Ok(Saves(context))
    }
}

#[derive(Clone)]
pub(crate) struct RestoreRequest {
    pub(crate) save: SaveRequest,
}

use std::sync::Arc;

use crate::{Result, SceneType};

use super::{EventCursor, FrameArgument, FrameContext};

/// A frame function's route for requesting a change of scene.
///
/// ```
/// use thrum::{Request, Scene};
/// #[derive(Scene)] struct Results { score: u32 }
/// fn show(mut request: Request) { request.scene(Results { score: 12 }); }
/// ```
pub struct Request<'a>(&'a FrameContext<'a>);

/// The scene request just queued by a frame.
///
/// ```
/// use thrum::{Request, Scene, Slot};
/// #[derive(Scene)] struct Arena;
/// #[derive(thrum::Save)] struct Checkpoint(u32);
/// fn go(mut request: Request) { request.scene(Arena).restoring::<Checkpoint>(Slot::AUTO); }
/// ```
pub struct SceneRequest<'a> {
    context: &'a FrameContext<'a>,
    queued: bool,
}

impl SceneRequest<'_> {
    /// Enter the scene using the named slot's typed value.
    ///
    /// ```
    /// use thrum::{Request, Scene, Slot};
    /// #[derive(Scene)] struct Arena;
    /// #[derive(thrum::Save)] struct Checkpoint(u32);
    /// fn go(mut request: Request) { request.scene(Arena).restoring::<Checkpoint>(Slot::AUTO); }
    /// ```
    pub fn restoring<T: crate::SaveType>(self, slot: crate::Slot) {
        if self.queued {
            #[cfg(feature = "multiplayer")]
            if self.context.match_saves.refuse(slot, true) {
                // Refusing a restore must not leave the plain scene request queued.
                self.context.requested_scene.borrow_mut().take();
                return;
            }
            self.context
                .requested_restore
                .replace(Some(crate::save::params::RestoreRequest {
                    save: crate::save::params::SaveRequest::for_type::<T>(slot),
                }));
        }
    }
}

impl Request<'_> {
    /// Ask to enter a scene at the next admitting tick. The running scene must
    /// list the target with [`crate::Scene::accepts`].
    ///
    /// ```
    /// use thrum::{Request, Scene};
    /// #[derive(Scene)] struct Results;
    /// fn show(mut request: Request) { request.scene(Results); }
    /// ```
    pub fn scene<S: SceneType>(&mut self, scene: S) -> SceneRequest<'_> {
        self.value(Arc::new(scene))
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn described_scene(&mut self, scene: crate::runtime::ValueRef) {
        self.value(scene);
    }

    fn value(&mut self, scene: crate::runtime::ValueRef) -> SceneRequest<'_> {
        let mut next = self.0.requested_scene.borrow_mut();
        let queued = next.is_none();
        if queued {
            *next = Some(scene);
        }
        SceneRequest {
            context: self.0,
            queued,
        }
    }
}

impl FrameArgument for Request<'_> {
    type Scratch = ();
    type Item<'a> = Request<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Self::Item<'a>> {
        Ok(Request(context))
    }
}

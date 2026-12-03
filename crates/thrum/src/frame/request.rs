use std::{cell::RefCell, sync::Arc};

use crate::{Result, SceneType, runtime::ValueRef};

use super::{EventCursor, FrameArgument, FrameContext};

/// A frame function's route for requesting a change of scene.
///
/// ```
/// use thrum::{Request, Scene};
/// #[derive(Scene)] struct Results { score: u32 }
/// fn show(mut request: Request) { request.scene(Results { score: 12 }); }
/// ```
pub struct Request<'a>(&'a RefCell<Option<ValueRef>>);

impl Request<'_> {
    /// Ask to enter a scene at the next admitting tick. The running scene must
    /// list the target with [`crate::Scene::accepts`].
    ///
    /// ```
    /// use thrum::{Request, Scene};
    /// #[derive(Scene)] struct Results;
    /// fn show(mut request: Request) { request.scene(Results); }
    /// ```
    pub fn scene<S: SceneType>(&mut self, scene: S) {
        let mut next = self.0.borrow_mut();
        if next.is_none() {
            *next = Some(Arc::new(scene));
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
        Ok(Request(context.requested_scene))
    }
}

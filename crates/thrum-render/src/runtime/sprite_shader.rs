//! Synchronous frame-boundary publication of an asynchronously validated sprite pipeline.
use super::{
    FrameError, FrameHost, FrameWorld, PreparedRenderer, SceneSource, creation::CreationPhase,
};
use crate::sprite::SpriteShaderUpdate;
use std::task::Poll;

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Poll one optional 2D hook replacement between frames. Returns false
    /// while validation is pending. Keep the update and poll on the next
    /// frame. Submitted commands retain their pipeline and bind groups.
    ///
    /// # Errors
    /// Requires a sprite scene. A rejected candidate leaves every slot intact.
    pub fn apply_sprite_shader(
        &mut self,
        update: &mut SpriteShaderUpdate,
    ) -> Result<bool, FrameError> {
        let PreparedRenderer::TwoD(prepared) = &mut self.prepared else {
            return Err(FrameError::InvalidState("a sprite shader needs a 2D host"));
        };
        let _region = self
            .creations
            .region(CreationPhase::Transition, "sprite-shader");
        match prepared.apply_shader(update, &self.visual_owner) {
            Poll::Ready(result) => result.map(|()| true),
            Poll::Pending => Ok(false),
        }
    }
}

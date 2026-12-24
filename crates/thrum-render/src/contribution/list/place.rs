//! A place in a list of effects whose member comes and goes while the scene runs.

use std::sync::{Arc, Mutex, PoisonError};

use crate::{
    contribution::{
        ContributionFrame, ContributionPasses, SceneContribution, SceneDrawStage, SceneSurface,
    },
    runtime::FrameError,
    sun_path::SunPathProvider,
};

type Member = Box<dyn SceneContribution>;
type Post = Arc<Mutex<Option<Option<Member>>>>;

/// Where a host puts the member of [`SceneContributions::push_place`](super::SceneContributions::push_place).
/// A new member is prepared alone, before the next frame, along the path a change of quality takes:
/// submitted frames finish first, and the last picture stays up while the world runs on. A place
/// with no member adds no pass and draws nothing.
#[derive(Clone, Default)]
pub struct ScenePlace(Post);

impl ScenePlace {
    /// Put a member here in place of the one there is, or leave the place empty.
    pub fn put(&self, member: Option<Box<dyn SceneContribution>>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(member);
    }

    pub(super) fn waits(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    pub(super) fn take(&self) -> Option<Member> {
        let posted = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        Some(posted.unwrap_or_else(|| Box::new(Vacant)))
    }
}

/// The member of an empty place.
pub(super) struct Vacant;

impl SceneContribution for Vacant {
    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        _: &SceneSurface<'_>,
    ) -> Result<crate::contribution::ContributionCandidate, FrameError> {
        Ok(crate::contribution::ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            |_: &mut Self| {},
        ))
    }

    fn draw_stages(&self) -> Vec<SceneDrawStage> {
        Vec::new()
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses::default()
    }

    fn rebuild(&mut self, _: &SceneSurface<'_>) -> Result<(), FrameError> {
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    /// Whatever bent the Sun's light here has gone.
    fn stage_reprepare(&mut self, sun_path: Option<&mut SunPathProvider>) {
        if let Some(provider) = sun_path {
            *provider = provider.disabled();
        }
    }
}

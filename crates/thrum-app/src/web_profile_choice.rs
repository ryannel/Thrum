//! The browser shell's profile choice state, free of browser and device types so it is tested
//! natively.
//!
//! A hosted game learns what the live device enabled from here: the first device from its open,
//! nothing from an observed loss until a replacement publishes, and one notice for each published
//! replacement. Everything comes from the opened device's enabled features and generation, never
//! from what the shell requested, and [`DeviceProfiles::choice`] works the choice out with
//! `thrum_asset_gpu::profile_choice`, the one calculation the loader of that generation uses too.
// Its public type is reached through `thrum_app::web`, which only wasm32 builds; native builds
// compile this module for its tests alone.
#![cfg_attr(
    not(target_arch = "wasm32"),
    allow(
        unreachable_pub,
        reason = "public through thrum_app::web on wasm32 only"
    )
)]
#![cfg_attr(
    not(target_arch = "wasm32"),
    expect(dead_code, reason = "the shell reads a device's record on wasm32 only")
)]

use thrum_asset::{Profile, ProfileChoice};
use thrum_render::capabilities::DeviceCapabilities;

/// The texture compression families a profile choice reads from a device's enabled features.
const FAMILIES: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_ASTC
    .union(wgpu::Features::TEXTURE_COMPRESSION_BC)
    .union(wgpu::Features::TEXTURE_COMPRESSION_BC_SLICED_3D);

/// What one opened device enabled for cooked content: its generation and the texture compression
/// families it can sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceProfiles {
    generation: u64,
    families: wgpu::Features,
}

impl DeviceProfiles {
    /// Read from an opened device's immutable capability record, as a game's `prepare` may.
    #[must_use]
    pub fn of(capabilities: &DeviceCapabilities) -> Self {
        Self::enabled(capabilities.generation(), capabilities.features())
    }

    /// From device `generation`'s enabled `features`; only the compression families are kept.
    #[must_use]
    pub fn enabled(generation: u64, features: wgpu::Features) -> Self {
        Self {
            generation,
            families: features & FAMILIES,
        }
    }

    /// The device generation these profiles belong to.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// The enabled texture compression families (ASTC, BC and sliced 3D BC bits only).
    #[must_use]
    pub const fn families(&self) -> wgpu::Features {
        self.families
    }

    /// The ordered profiles this device samples, with the game's optional texture `preference`.
    /// Give it to `DevClient::choose` before fetching for this generation.
    #[must_use]
    pub fn choice(&self, preference: Option<&[Profile]>) -> ProfileChoice {
        thrum_asset_gpu::profile_choice(self.generation, self.families, preference)
    }
}

/// Present, withdrawn or replaced profiles, with one pending notice per published generation.
#[derive(Debug)]
pub(crate) struct ProfileState {
    current: DeviceProfiles,
    lost: bool,
    notices: Vec<DeviceProfiles>,
}

impl ProfileState {
    /// The first device's profiles, reported from the open, with no notice.
    pub(crate) fn opened(profiles: DeviceProfiles) -> Self {
        Self {
            current: profiles,
            lost: false,
            notices: Vec::new(),
        }
    }

    /// Withdraw the choice once loss of the current device is observed.
    pub(crate) fn observe_loss(&mut self) {
        self.lost = true;
    }

    /// A replacement published: report it and give exactly one notice, even when its families
    /// equal the last. A generation at or below the current one is not a new publication.
    pub(crate) fn published(&mut self, profiles: DeviceProfiles) {
        if profiles.generation <= self.current.generation {
            return;
        }
        self.current = profiles;
        self.lost = false;
        self.notices.push(profiles);
    }

    /// The live device's profiles, or `None` from an observed loss until a replacement publishes.
    pub(crate) fn current(&self) -> Option<DeviceProfiles> {
        (!self.lost).then_some(self.current)
    }

    /// The oldest notice not yet taken, once.
    pub(crate) fn take_notice(&mut self) -> Option<DeviceProfiles> {
        (!self.notices.is_empty()).then(|| self.notices.remove(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::Features as F;

    const ASTC: F = F::TEXTURE_COMPRESSION_ASTC;
    const BC: F = F::TEXTURE_COMPRESSION_BC;

    fn textures(profiles: DeviceProfiles) -> Vec<Profile> {
        profiles.choice(None).textures().to_vec()
    }

    #[test]
    fn web_profile_choice_reports_the_opened_device_from_first_open() {
        let opened = DeviceProfiles::enabled(1, ASTC | BC | F::TIMESTAMP_QUERY);
        let mut state = ProfileState::opened(opened);
        let current = state.current().expect("choice from first open");
        assert_eq!(current.generation(), 1);
        assert_eq!(current.families(), ASTC | BC, "only compression families");
        assert_eq!(
            textures(current),
            [Profile::AppleAstc, Profile::DesktopBc, Profile::Portable]
        );
        assert_eq!(current.choice(None).generation(), 1);
        assert_eq!(state.take_notice(), None, "the first open gives no notice");
    }

    #[test]
    fn web_profile_choice_without_compression_is_portable_only() {
        let state = ProfileState::opened(DeviceProfiles::enabled(1, F::empty()));
        assert_eq!(textures(state.current().unwrap()), [Profile::Portable]);
    }

    #[test]
    fn web_profile_choice_withdraws_on_loss_until_a_replacement_publishes() {
        let mut state = ProfileState::opened(DeviceProfiles::enabled(1, ASTC | BC));
        state.observe_loss();
        assert_eq!(state.current(), None, "nothing during loss");
        assert_eq!(state.take_notice(), None, "no notice during loss");
        state.observe_loss();
        assert_eq!(state.current(), None);
        state.published(DeviceProfiles::enabled(2, BC));
        let current = state.current().expect("replacement published");
        assert_eq!((current.generation(), current.families()), (2, BC));
        assert_eq!(textures(current), [Profile::DesktopBc, Profile::Portable]);
        assert_eq!(state.take_notice(), Some(current));
        assert_eq!(state.take_notice(), None, "exactly one notice");
    }

    #[test]
    fn web_profile_choice_notices_a_replacement_with_equal_families() {
        let mut state = ProfileState::opened(DeviceProfiles::enabled(1, BC));
        state.observe_loss();
        state.published(DeviceProfiles::enabled(2, BC));
        state.observe_loss();
        state.published(DeviceProfiles::enabled(3, BC));
        let notices: Vec<_> = std::iter::from_fn(|| state.take_notice()).collect();
        assert_eq!(
            notices,
            [
                DeviceProfiles::enabled(2, BC),
                DeviceProfiles::enabled(3, BC)
            ],
            "one notice for each published generation, in order"
        );
    }

    #[test]
    fn web_profile_choice_failed_replacement_gives_no_notice_and_retry_names_its_generation() {
        let mut state = ProfileState::opened(DeviceProfiles::enabled(1, ASTC | BC));
        state.observe_loss();
        // Generation 2's candidate failed or was abandoned before publication: the shell does not
        // report it, so the state still withdraws and gives no notice.
        assert_eq!(state.current(), None);
        assert_eq!(state.take_notice(), None);
        // The retry used generation 3, because the failed attempt used up 2.
        state.published(DeviceProfiles::enabled(3, ASTC | BC));
        assert_eq!(state.current().map(|p| p.generation()), Some(3));
        assert_eq!(state.take_notice().map(|p| p.generation()), Some(3));
        assert_eq!(state.take_notice(), None);
    }

    #[test]
    fn web_profile_choice_ignores_a_repeated_publication() {
        let mut state = ProfileState::opened(DeviceProfiles::enabled(1, BC));
        state.observe_loss();
        state.published(DeviceProfiles::enabled(2, F::empty()));
        state.published(DeviceProfiles::enabled(2, F::empty()));
        state.published(DeviceProfiles::enabled(1, BC));
        assert_eq!(state.take_notice().map(|p| p.generation()), Some(2));
        assert_eq!(state.take_notice(), None);
        assert_eq!(state.current().map(|p| p.generation()), Some(2));
    }

    #[test]
    fn web_profile_choice_preference_keeps_its_order() {
        let state = ProfileState::opened(DeviceProfiles::enabled(4, ASTC | BC));
        let choice = state.current().unwrap().choice(Some(&[Profile::DesktopBc]));
        assert_eq!(choice.generation(), 4);
        assert_eq!(choice.textures(), [Profile::DesktopBc, Profile::Portable]);
    }
}

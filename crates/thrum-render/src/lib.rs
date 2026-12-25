//! An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.
//!
//! V1 GPU execution foundations. The platform owns one device and queue; this
//! crate prepares resources and encodes work using that device. Its bounded
//! frame runtime coordinates submission; features never create another device
//! or submit independent work. Compile graphs at setup or
//! configuration/generation changes, retain their plans, then reuse per frame.
//! Timestamp resolve/readback is a later host submission after a nonblocking
//! completion callback; it never waits in the frame encode/submit path.
//! The synthetic lit output is diagnostic, not a complete clustered/CSM scene
//! or a cooked-content readiness claim.

// What only 3D scenes reach is left out of a 2D game's export, and is no fault here.
#![cfg_attr(thrum_flat, allow(dead_code, unused_imports, unused_variables))]

pub mod abi;
mod apple_tile;
pub mod atmosphere;
pub mod binding;
pub mod capabilities;
pub mod contribution;
pub mod error;
pub mod extract;
pub mod frame;
pub mod governor;
pub mod graph;
mod graph_record;
pub mod history;
#[cfg(any(live_shaders, test))]
mod joined_text;
mod light;
mod light_group;
#[cfg(any(live_shaders, test))]
#[cfg_attr(
    not(live_shaders),
    expect(
        dead_code,
        unreachable_pub,
        reason = "only a build that reloads shaders installs and exports new versions"
    )
)]
mod live_pipeline;
#[cfg(live_shaders)]
pub mod live_shaders;
pub mod look;
pub mod memory;
mod pass_key;
pub mod pick;
pub mod present;
mod records;
#[doc(hidden)]
pub mod registry_audit;
pub mod render_config;
pub mod runtime;
mod shader_constants;
mod shaders;
pub mod solid;
pub mod sprite;
#[doc(hidden)]
pub use records::{RecordLayout, RecordMember, RecordScalar, layouts as record_layouts};
#[doc(hidden)]
pub use shaders::{composed_source, composed_sources};
mod command_recording;
pub mod sun_path;
pub mod synthetic;
#[cfg(test)]
mod test_device;
#[cfg(test)]
mod timestamp_permit;
pub mod timing;
mod visibility;
pub mod wetness;

mod shared_gpu;
pub(crate) use shared_gpu::SharedGpu;

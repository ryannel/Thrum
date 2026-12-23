//! Motion and birth contracts, and the device-only parts of preparing and submitting them.

mod bindings;
mod births;
#[cfg(target_os = "macos")]
mod fixture;
mod gpu_absent;
mod gpu_candidate;
mod gpu_time;
mod motion;

#[global_allocator]
static ALLOCATOR: thrum_test_support::allocations::CountingAllocator =
    thrum_test_support::allocations::CountingAllocator;

use glam::{Vec2, Vec3};
use std::time::Duration;
use thrum_particles::{Appearance, Birth, Kind, Spread};
use thrum_render::contribution::EffectTime;

fn kind(capacity: u32) -> Kind {
    Kind {
        capacity,
        drag: Spread::fixed(0.0),
        gravity: Spread::fixed(9.81),
        wind: Spread::fixed(1.0),
        lifetime: Spread::fixed(6.0),
        appearance: Appearance {
            radius: [0.02, 0.01],
            radius_spread: 0.0,
            opacity: [0.85, 0.0],
            softness: 0.4,
            stretch: 0.01,
            forward: 0.6,
        },
    }
}

fn launch(count: u32) -> Birth {
    Birth {
        kind: 0,
        cause: 11,
        count,
        position: Vec3::new(-1.0, 0.0, 2.0),
        velocity: Vec3::new(1.0, 5.0, 0.0),
        position_spread: Vec3::ZERO,
        velocity_spread: Vec3::ZERO,
        level: None,
    }
}

fn time(tick: u64) -> EffectTime {
    EffectTime {
        epoch: 1,
        timeline: 0,
        tick,
        tick_duration: Duration::from_secs_f64(1.0 / 60.0),
        alpha: 1.0,
        display_phase: 1.0,
        capture: false,
    }
}

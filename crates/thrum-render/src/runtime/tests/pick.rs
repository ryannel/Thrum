//! A pick asked of a prepared host.

use super::*;
use crate::{
    pick::{PickAsk, Picked, Thing},
    runtime::FrameError,
};

/// A world whose every picture is one tick on.
struct Ticking(StaticWorld);

impl FrameWorld for Ticking {
    type Page = SourceTick;

    fn source(&self) -> SourceTick {
        self.0.source()
    }
    fn has_current_page(&self) -> bool {
        true
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, now: Duration) -> Result<WorldAdvance, FrameError> {
        let advance = self.0.advance(now)?;
        Ok(WorldAdvance {
            completed_ticks: 1,
            ..advance
        })
    }
    fn publication(&mut self) -> Result<WorldPublication<SourceTick>, FrameError> {
        self.0.publication()
    }
    fn presentation_alpha_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn display_phase_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn is_interpolating(&self) -> bool {
        false
    }
    fn tick_due_time(&self) -> Option<Duration> {
        None
    }
}

fn draw(host: &mut FrameHost<Ticking, StaticScene>) {
    let report = host.drive(Duration::ZERO, None).expect("a picture");
    assert!(report.submitted);
}

fn ask(host: &mut FrameHost<Ticking, StaticScene>, pixel: [u32; 2]) -> Picked {
    host.ask_pick(PickAsk {
        id: 4,
        pixel,
        interface: None,
    });
    for _ in 0..8 {
        draw(host);
        host.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the picture's end");
        if let Some(answer) = host.take_pick() {
            return answer.expect("a pixel of the picture");
        }
    }
    panic!("no picture answered");
}

#[test]
fn a_pixel_names_the_row_that_drew_it_and_an_unasked_picture_makes_nothing() {
    pollster::block_on(async {
        let Some(crate::test_device::Opened {
            queue,
            capabilities,
            ..
        }) = crate::test_device::open(
            "a_pixel_names_the_row_that_drew_it_and_an_unasked_picture_makes_nothing",
            None,
            crate::capabilities::DeviceProfile::Portable,
            &crate::capabilities::DeviceRestriction::default(),
        )
        else {
            return;
        };
        let source = SourceTick {
            epoch: 2,
            tick: 0,
            timeline: 1,
        };
        let world = Ticking(StaticWorld {
            authority: source,
            publication: source,
        });
        let config = FrameConfig {
            surface: None,
            render_extent: [160, 90],
        };
        let scene = SyntheticScene::grid(1).expect("one row");
        let mut host = FrameHost::new(
            &capabilities,
            &queue,
            config,
            world,
            StaticScene::default(),
            scene,
            1.0,
        )
        .await
        .expect("prepared host");
        for _ in 0..3 {
            draw(&mut host);
            host.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("the picture's end");
        }
        assert!(
            host.pick.flying.is_none() && host.pick.scratch.is_empty(),
            "nobody asked"
        );
        let middle = ask(&mut host, [80, 45]);
        assert_eq!(middle.things[0].thing, Thing::Instance(0), "{middle:?}");
        assert_eq!(middle.extent, [160, 90]);
        assert!(middle.at.is_some());
        let [left, top, right, bottom] = middle.things[0].bounds.expect("a box");
        assert!(left < 80.0 && right > 80.0 && top < 45.0 && bottom > 45.0);
        let corner = ask(&mut host, [1, 1]);
        assert_eq!(corner.things[0].thing, Thing::Sky, "{corner:?}");
        assert!(corner.at.is_none());
        host.ask_pick(PickAsk {
            id: 5,
            pixel: [160, 0],
            interface: None,
        });
        draw(&mut host);
        assert!(host.take_pick().expect("a refusal").is_err());
    });
}

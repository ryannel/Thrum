//! Two rooms separated at z=2. Side doors at x=-5 and x=3.
use std::cell::{Cell, RefCell};
use thrum_audio::RoomScene;
use thrum_core::profile::Number;
use thrum_sim3d::{FixedHit, FixedLevel, PieceBuilder, RayHit, RayMode, Vector3};

pub(crate) const SOURCE: [f32; 3] = [0., 0., 4.];
pub(crate) const OPENINGS: [[f32; 3]; 2] = [[-5., 0., 2.], [3., 0., 2.]];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Door {
    Open,
    Short,
    Long,
    Shut,
    Unloaded,
}

pub(crate) struct Crossing {
    level: FixedLevel,
    loaded: bool,
    hits: RefCell<Vec<FixedHit<RayHit>>>,
    pub(crate) rays: Cell<usize>,
}

fn point([x, y, z]: [i32; 3]) -> Vector3 {
    Vector3::new(
        Number::from_i32(x),
        Number::from_i32(y),
        Number::from_i32(z),
    )
}

impl Crossing {
    pub(crate) fn new(door: Door) -> Self {
        // Units of a quarter metre. Leave both side openings in the wall and
        // block their approaches independently on opposite sides.
        let mut pieces = Vec::new();
        let mut wall = |x, z, width| {
            pieces.push(
                PieceBuilder::default()
                    .solid_box(
                        0,
                        point([x, 0, z]),
                        [point([width, 0, 0]), point([0, 8, 0]), point([0, 0, 1])],
                    )
                    .expect("wall"),
            );
        };
        if door != Door::Unloaded {
            wall(-28, 8, 4);
            wall(-9, 8, 7);
            wall(6, 8, 4);
            wall(23, 8, 9);
            if door != Door::Open {
                wall(0, 8, 2);
            }
            if matches!(door, Door::Long | Door::Shut) {
                wall(6, 4, 2);
            }
            if door == Door::Shut {
                wall(-10, 12, 2);
            }
        }
        Self {
            level: FixedLevel::assemble(&pieces),
            loaded: door != Door::Unloaded,
            hits: RefCell::default(),
            rays: Cell::default(),
        }
    }
}
impl RoomScene for Crossing {
    fn openings(&self) -> Option<&[[f32; 3]]> {
        self.loaded.then_some(&OPENINGS)
    }
    fn clear(&self, from: [f32; 3], to: [f32; 3]) -> Option<bool> {
        // All stops and doors in this demonstration lie on the quarter grid.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "small exact quarter-grid fixture"
        )]
        let grid = |p: [f32; 3]| point(p.map(|x| (4. * x) as i32));
        self.rays.set(self.rays.get() + 1);
        let mut hits = self.hits.borrow_mut();
        self.level
            .ray(
                grid(from),
                grid(to) - grid(from),
                1,
                RayMode::First,
                &mut hits,
            )
            .ok()?;
        Some(hits.is_empty())
    }
}

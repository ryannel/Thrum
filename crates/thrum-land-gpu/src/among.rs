//! What is among the grass: who walks through it, and the pieces of the level that stand on it.
//!
//! A level may have thousands of pieces, and a blade asks after a few. So they are listed by the
//! blocks of ground that they stand on or over, once for as long as the level stays as it is.
use std::{collections::BTreeMap, sync::Arc};

use crate::{
    feed::{Piece, PieceShape, Walker},
    gpu::Kit,
    grass::WALKS,
};

/// How far from a piece the nearest blade stands, in metres.
const CLEAR: f32 = 0.06;
/// Bytes of the walks, which come first.
const AHEAD: u64 = (WALKS * size_of::<Walker>()) as u64;

/// `GrassPiece` of `grass.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Row {
    into: [[f32; 4]; 3],
    round: [f32; 4],
}

impl From<&Piece> for Row {
    fn from(piece: &Piece) -> Self {
        let round = match piece.shape {
            PieceShape::Box => [0.0; 4],
            PieceShape::Cylinder => [1.0, 0.0, 1.0, 0.0],
            PieceShape::Ball => [1.0, 1.0, 1.0, 0.0],
        };
        let into = [0, 1, 2].map(|way| {
            let [x, y, z] = piece.axes[way].map(|part| part / (piece.half[way] + CLEAR));
            let [east, up, south] = piece.middle;
            [x, y, z, -(x * east + y * up + z * south)]
        });
        Self { into, round }
    }
}

/// The blocks that a piece may stand on, from the first to the last along x and z, on a land of so
/// many metres with its first corner there.
fn blocks(piece: &Piece, origin: [f32; 2], block: f32, size: [f32; 2]) -> [[i32; 2]; 2] {
    let reaches = |axis: usize| {
        let ways = piece.axes.iter().zip(piece.half);
        ways.map(|(way, half)| way[axis].abs() * (half + CLEAR))
            .sum::<f32>()
    };
    let ends = |side: usize| {
        let axis = 2 * side;
        let (middle, out) = (piece.middle[axis] - origin[side], reaches(axis));
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a land has a few hundred blocks along a side"
        )]
        let at = |metres: f32| (metres.clamp(-block, size[side] + block) / block).floor() as i32;
        [at(middle - out), at(middle + out)]
    };
    let ([x0, x1], [z0, z1]) = (ends(0), ends(1));
    [[x0, z0], [x1, z1]]
}

/// Walkers and pieces on the device.
pub(crate) struct Among {
    buffer: wgpu::Buffer,
    /// The pieces that are there, and where the first block's corner is.
    held: Option<(Arc<[Piece]>, [f32; 2])>,
    /// The first of the pieces on a block, and how many there are.
    on: BTreeMap<[i32; 2], [u32; 2]>,
}

impl Among {
    pub(crate) fn new(kit: &Kit) -> Self {
        use wgpu::BufferUsages as U;
        Self {
            buffer: kit.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grass walks and pieces"),
                size: (AHEAD + size_of::<Row>() as u64).next_power_of_two(),
                usage: U::STORAGE | U::COPY_DST,
                mapped_at_creation: false,
            }),
            held: None,
            on: BTreeMap::new(),
        }
    }

    pub(crate) const fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// Let these stand on a land of so many metres, in blocks as wide as that. It is true where the
    /// buffer grew, and has to be bound.
    pub(crate) fn follow(
        &mut self,
        kit: &Kit,
        pieces: &Arc<[Piece]>,
        origin: [f32; 2],
        block: f32,
        size: [f32; 2],
    ) -> bool {
        let same = |(held, from): &(Arc<[Piece]>, [f32; 2])| {
            Arc::ptr_eq(held, pieces) && from.map(f32::to_bits) == origin.map(f32::to_bits)
        };
        if self.held.as_ref().is_some_and(same) {
            return false;
        }
        self.held = Some((Arc::clone(pieces), origin));
        let (rows, on) = listed(pieces, origin, block, size);
        self.on = on;
        let bytes: &[u8] = bytemuck::cast_slice(&rows);
        let grew = crate::gpu::grow(kit, &mut self.buffer, AHEAD + bytes.len() as u64);
        kit.queue.write_buffer(&self.buffer, AHEAD, bytes);
        grew
    }

    /// Part the grass round these.
    pub(crate) fn part(&self, kit: &Kit, walks: &[Walker]) {
        kit.queue
            .write_buffer(&self.buffer, 0, bytemuck::cast_slice(walks));
    }

    /// The first of the pieces on a block, and how many there are.
    pub(crate) fn on(&self, block: [i32; 2]) -> [u32; 2] {
        self.on.get(&block).copied().unwrap_or_default()
    }
}

/// The pieces on one block after another, and which of them are on each.
fn listed(
    pieces: &[Piece],
    origin: [f32; 2],
    block: f32,
    size: [f32; 2],
) -> (Vec<Row>, BTreeMap<[i32; 2], [u32; 2]>) {
    let mut by_block: BTreeMap<[i32; 2], Vec<Row>> = BTreeMap::new();
    for piece in pieces {
        let [first, last] = blocks(piece, origin, block, size);
        let row = Row::from(piece);
        for x in first[0]..=last[0] {
            for z in first[1]..=last[1] {
                by_block.entry([x, z]).or_default().push(row);
            }
        }
    }
    let mut rows = Vec::new();
    let mut on = BTreeMap::new();
    for (place, held) in by_block {
        let count = |len: usize| u32::try_from(len).unwrap_or(0);
        on.insert(place, [count(rows.len()), count(held.len())]);
        rows.extend(held);
    }
    (rows, on)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPRIGHT: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    fn floor(middle: [f32; 3], half: [f32; 3], axes: [[f32; 3]; 3]) -> Piece {
        Piece {
            middle,
            half,
            axes,
            shape: PieceShape::Box,
        }
    }

    #[test]
    fn a_piece_is_on_every_block_that_it_stands_over() {
        let turned = std::f32::consts::FRAC_1_SQRT_2;
        let pieces = [
            floor([20.0, 0.0, 20.0], [2.0, 0.1, 2.0], UPRIGHT),
            // A wall across a corner between four blocks, turned by an eighth.
            floor(
                [32.0, 1.0, 32.0],
                [4.0, 1.0, 0.1],
                [
                    [turned, 0.0, turned],
                    [0.0, 1.0, 0.0],
                    [-turned, 0.0, turned],
                ],
            ),
            // Most of this one lies off the land.
            floor([-500.0, 0.0, 4.0], [502.0, 0.1, 2.0], UPRIGHT),
        ];
        let (rows, on) = listed(&pieces, [0.0; 2], 8.0, [64.0; 2]);
        assert_eq!(
            rows.len(),
            on.values().map(|[_, count]| *count as usize).sum()
        );
        let at = |block: [i32; 2]| on.get(&block).map_or(0, |[_, count]| *count);
        assert_eq!(
            [at([2, 2]), at([3, 3]), at([4, 4]), at([5, 5])],
            [1, 1, 1, 0]
        );
        assert_eq!([at([3, 4]), at([4, 3])], [1, 1]);
        assert_eq!([at([0, 0]), at([1, 0])], [1, 0]);
        assert!(on.len() < 12, "{} blocks", on.len());
        // The ends of the wall are at 1 in its own place, and its middle is at 0.
        let [first, _] = on[&[3, 3]];
        let wall = rows[first as usize];
        let place = |at: [f32; 3]| {
            wall.into
                .map(|[x, y, z, w]| x * at[0] + y * at[1] + z * at[2] + w)
        };
        assert!(place([32.0, 1.0, 32.0]).iter().all(|way| way.abs() < 1e-4));
        let end = (4.0 + CLEAR) * turned;
        let [along, ..] = place([32.0 + end, 1.0, 32.0 + end]);
        assert!((along - 1.0).abs() < 1e-4, "{along}");
    }

    /// Whether a point of the world is in a piece, or nearer to it than the nearest blade.
    fn holds(piece: &Piece, at: glam::Vec3) -> bool {
        let from = at - glam::Vec3::from(piece.middle);
        let ways = [0, 1, 2]
            .map(|way| from.dot(glam::Vec3::from(piece.axes[way])) / (piece.half[way] + CLEAR));
        let [x, y, z] = ways;
        match piece.shape {
            PieceShape::Box => ways.iter().all(|way| way.abs() < 1.0),
            PieceShape::Cylinder => y.abs() < 1.0 && x.hypot(z) < 1.0,
            PieceShape::Ball => x.hypot(y).hypot(z) < 1.0,
        }
    }

    #[test]
    fn a_blade_ends_where_a_piece_of_the_level_begins() {
        const BLADES: i32 = 512;
        let Some(gpu) = thrum_test_support::gpu("grass under a floor", None) else {
            return;
        };
        let (device, queue) = gpu.portable(None);
        let turn = glam::Mat3::from_euler(glam::EulerRot::YXZ, 0.7, 0.3, -0.2);
        let turned = [turn.x_axis, turn.y_axis, turn.z_axis].map(|axis| axis.to_array());
        let pieces: Vec<Piece> = [PieceShape::Box, PieceShape::Cylinder, PieceShape::Ball]
            .into_iter()
            .flat_map(|shape| [UPRIGHT, turned].map(|axes| (shape, axes)))
            .map(|(shape, axes)| Piece {
                middle: [0.2, 0.9, -0.1],
                half: [1.3, 0.5, 0.8],
                axes,
                shape,
            })
            .collect();
        // Each row of numbers is a root and how tall the blade would be.
        let blades: Vec<[f32; 4]> = (0..BLADES)
            .map(|step| {
                let part = |by: i32| crate::grass::whole(step * by % 509) / 508.0;
                [
                    part(37) * 4.0 - 2.0,
                    part(53),
                    part(91) * 4.0 - 2.0,
                    0.2 + 1.3 * part(71),
                ]
            })
            .collect();
        let source = [
            include_str!("grass.wgsl"),
            include_str!("under.wgsl"),
            "@group(0) @binding(0) var<uniform> piece: GrassPiece;
            @group(0) @binding(1) var<storage, read_write> blades: array<vec4<f32>>;
            @compute @workgroup_size(64) fn cut(@builtin(global_invocation_id) id: vec3<u32>) {
                blades[id.x].w = grass_under(blades[id.x].xyz, blades[id.x].w, piece);
            }",
        ]
        .concat();
        let program = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cut blades"),
            layout: None,
            module: &device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cut blades"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            }),
            entry_point: Some("cut"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let mut cut = 0;
        for piece in &pieces {
            let filled = |bytes: &[u8], usage| {
                let filled = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("cut blades"),
                    size: bytes.len() as u64,
                    usage: usage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&filled, 0, bytes);
                filled
            };
            let row = Row::from(piece);
            let uniform = filled(bytemuck::bytes_of(&row), wgpu::BufferUsages::UNIFORM);
            let found = filled(bytemuck::cast_slice(&blades), wgpu::BufferUsages::STORAGE);
            let reads = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cut blades"),
                layout: &program.get_bind_group_layout(0),
                entries: &[
                    crate::gpu::bound(0, uniform.as_entire_binding()),
                    crate::gpu::bound(1, found.as_entire_binding()),
                ],
            });
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                pass.set_pipeline(&program);
                pass.set_bind_group(0, &reads, &[]);
                pass.dispatch_workgroups(BLADES.cast_unsigned() / 64, 1, 1);
            }
            queue.submit([encoder.finish()]);
            let ends = thrum_test_support::readback::buffer(&device, &queue, &found, ..);
            let ends: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&ends);
            for (blade, end) in blades.iter().zip(ends) {
                let [x, y, z, tall] = *blade;
                let steps = (0..400).map(|step| tall * crate::grass::whole(step) / 400.0);
                let free = steps
                    .take_while(|up| !holds(piece, glam::Vec3::new(x, y + up, z)))
                    .last();
                let free = free.map_or(0.0, |up| up + tall / 400.0);
                cut += i32::from(end[3] < tall);
                assert!(
                    (free - end[3]).abs() < 0.03,
                    "{} for {free} at {blade:?} under {piece:?}",
                    end[3]
                );
            }
        }
        assert!((600..2_000).contains(&cut), "{cut} blades");
    }
}

//! The six faces of a cube round a lamp, and the image the faces of a picture's lamps are drawn in.
//!
//! A device that traces no rays draws everything that shades a lamp there. One that does draws what
//! its rays cannot meet, which is little, and only round the lamps that reach any of it.

use bytemuck::Zeroable;
use glam::{Mat4, Vec3, Vec4};

use super::MAPS;
use crate::contribution::{
    LampFace, SceneContribution, SceneShadowSurface, SecondaryShadowCascade, ShadowBounds,
};
use crate::graph::{
    Access, AccessKind, FrameGraph, PassBody, PassScope, PipelineKey, ResourceDescriptor,
    ResourceId, ResourceScope,
};
use crate::pass_key::{PassKey, PipelineRole};
use crate::records::{LampMapRefresh, ShadowView};
use crate::runtime::{DeviceSite, PipelineInput};
use crate::synthetic::{Carrier, RenderError, shadow};

/// The image all the faces are drawn in. It holds the faces of eight lamps at the size that makes
/// a face as fine as the map, or of every lamp at half that.
const SIZE: [u32; 2] = [2048, 1536];
const SIDES: [u32; 2] = [256, 128];
/// No caster this near a lamp is drawn, whatever the lamp's own body is.
const NEAREST: f32 = 0.01;
/// Bytes from one face's view to the next: every device can bind a uniform there.
const VIEW_STRIDE: usize = 256;
/// A face is a perspective, whose depth is finest beside the lamp: sixteen bits would leave
/// centimetres between two casters across a room.
pub(super) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);

/// The image, and a view for each face that may be drawn in it.
pub(super) struct Faces {
    pub(super) image: wgpu::TextureView,
    views: wgpu::Buffer,
    pub(super) view_layout: PipelineInput<wgpu::BindGroupLayout>,
    groups: Vec<wgpu::BindGroup>,
}

impl Faces {
    pub(super) fn new(device: &DeviceSite) -> Self {
        let most = MAPS * 6;
        let stride = VIEW_STRIDE as u64;
        let views = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lamp faces"),
            size: stride * most as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view_layout = shadow::caster_view_layout(device);
        let groups = (0..most as u64)
            .map(|face| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("lamp face"),
                    layout: &view_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &views,
                            offset: face * stride,
                            size: wgpu::BufferSize::new(shadow::CASTER_VIEW_RANGE),
                        }),
                    }],
                })
            })
            .collect();
        let image = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("lamp faces"),
                size: wgpu::Extent3d {
                    width: SIZE[0],
                    height: SIZE[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: USAGE,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            image,
            views,
            view_layout,
            groups,
        }
    }

    pub(super) fn surface(&self) -> SceneShadowSurface<'_> {
        SceneShadowSurface {
            view_layout: &self.view_layout,
            depth_format: FORMAT,
            unclipped_depth: false,
        }
    }

    /// Send the views of the faces round the first `lamps` of a picture's maps.
    pub(super) fn send(&self, queue: &wgpu::Queue, refresh: &LampMapRefresh, lamps: u32) {
        let mut views = vec![[0; VIEW_STRIDE]; lamps as usize * 6];
        for (tile, view) in views.iter_mut().enumerate() {
            let record = ShadowView {
                light_view_proj: matrix(&refresh.maps[tile / 6], tile % 6).to_cols_array_2d(),
                // Every caster counts, and one that crosses the near plane is cut there.
                minimum_cast_width: [0.0, 0.0, 1.0, 0.0],
                drawn_part: shadow::kept::Patch::WHOLE.corners(),
            };
            view[..size_of::<ShadowView>()].copy_from_slice(bytemuck::bytes_of(&record));
        }
        queue.write_buffer(&self.views, 0, views.as_flattened());
    }

    /// Point a pass at one face, with its view at group 0.
    pub(super) fn enter(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        refresh: &LampMapRefresh,
        tile: u32,
    ) {
        let [_, side, columns, _] = refresh.count;
        let [x, y] = [tile % columns * side, tile / columns * side];
        pass.set_viewport(x as f32, y as f32, side as f32, side as f32, 0.0, 1.0);
        pass.set_scissor_rect(x, y, side, side);
        pass.set_bind_group(0, &self.groups[tile as usize], &[]);
    }

    /// Draw what no ray meets round the first `lamps` maps.
    pub(super) fn draw_beyond_rays(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (refresh, lamps): (&LampMapRefresh, u32),
        contribution: &dyn SceneContribution,
        boxes: &[ShadowBounds],
    ) {
        for tile in 0..lamps * 6 {
            let face = seen_from(refresh, tile, true);
            if boxes.iter().any(|bounds| face.overlaps(*bounds)) {
                self.enter(pass, refresh, tile);
                contribution.draw_lamp_shadow(&face, pass);
            }
        }
    }
}

/// What one face sees, for whoever draws in it.
pub(super) fn seen_from(
    refresh: &LampMapRefresh,
    tile: u32,
    beyond_rays: bool,
) -> SecondaryShadowCascade {
    let lamp = &refresh.maps[(tile / 6) as usize];
    SecondaryShadowCascade::for_lamp(
        matrix(lamp, (tile % 6) as usize),
        lamp[0][3],
        LampFace {
            beyond_rays,
            carrier: carrier(lamp),
        },
    )
}

/// Where the lamp of a map is and whoever carries it.
pub(super) fn carrier(lamp: &[[f32; 4]; 5]) -> Option<([f32; 3], Carrier)> {
    let [at_x, at_y, at_z, _] = lamp[0];
    let [x, y, z, radius] = lamp[4];
    let height = lamp[3][3];
    let carrier = Carrier {
        foot: [x, y, z],
        radius,
        height,
    };
    (height > 0.0).then_some(([at_x, at_y, at_z], carrier))
}

/// Say how large the faces of so many lamps are drawn.
pub(super) fn lay_out(refresh: &mut LampMapRefresh, lamps: u32) {
    let fit = SIZE[0] / SIDES[0] * (SIZE[1] / SIDES[0]);
    let side = SIDES[usize::from(lamps * 6 > fit)];
    refresh.count[1] = side;
    refresh.count[2] = SIZE[0] / side;
}

/// The maps to make where rays are traced: first those of lamps that reach a caster no ray meets,
/// which get faces, and how many they are.
pub(super) fn reached_first(due: &LampMapRefresh, boxes: &[ShadowBounds]) -> (LampMapRefresh, u32) {
    let mut refresh = LampMapRefresh::zeroed();
    let maps = &due.maps[..due.count[0] as usize];
    let reaches = |lamp: &&[[f32; 4]; 5]| boxes.iter().any(|bounds| bounds.within_reach(lamp[0]));
    let mut faced = 0;
    for lamp in maps.iter().filter(reaches) {
        let row = &mut refresh.maps[faced as usize];
        *row = *lamp;
        row[2][3] = near_plane(lamp);
        faced += 1;
    }
    let rest = maps.iter().filter(|lamp| !reaches(lamp));
    for (row, lamp) in refresh.maps[faced as usize..].iter_mut().zip(rest) {
        *row = *lamp;
    }
    refresh.count[0] = due.count[0];
    lay_out(&mut refresh, faced);
    (refresh, faced)
}

/// The directions one face of the cube looks in, across and up. `faces.wgsl` finds a direction's
/// face and place on it by the same rule.
pub(super) fn axes(face: usize) -> [Vec3; 3] {
    let axis = face / 2;
    let towards = if face.is_multiple_of(2) { 1.0 } else { -1.0 };
    let along = |step: usize| Vec3::AXES[(axis + step) % 3];
    [towards * along(0), towards * along(2), along(1)]
}

pub(super) fn view(face: usize, centre: Vec3, near: f32) -> Mat4 {
    let [ahead, across, up] = axes(face);
    let row = |axis: Vec3| axis.extend(-axis.dot(centre));
    Mat4::from_cols(
        row(across),
        row(up),
        Vec4::new(0.0, 0.0, 0.0, near),
        row(ahead),
    )
    .transpose()
}

fn matrix(lamp: &[[f32; 4]; 5], face: usize) -> Mat4 {
    let [x, y, z, _] = lamp[0];
    view(face, Vec3::new(x, y, z), lamp[2][3])
}

/// How near a lamp its faces see: as far as the largest cube that turns inside its body.
pub(super) fn near_plane(lamp: &[[f32; 4]; 5]) -> f32 {
    // Each lane is the axis over its square, so the body's half size is one over its length.
    let half = lamp[1..4]
        .iter()
        .map(|axis| Vec4::from_array(*axis).truncate().length())
        .fold(0.0, f32::max);
    if half > 0.0 {
        (half * 3.0_f32.sqrt()).recip().max(NEAREST)
    } else {
        NEAREST
    }
}

/// Declare the pass that draws the faces, and answer with their image. `after` are the simulation
/// passes that a contributed caster waits for.
pub(super) fn append_graph(
    graph: &mut FrameGraph,
    prepared_keys: &mut std::collections::BTreeSet<PipelineKey>,
    base_key: PipelineKey,
    mut accesses: Vec<Access>,
    after: &[usize],
) -> Result<ResourceId, RenderError> {
    let faces = graph.resource(
        ResourceDescriptor::Texture {
            dimension: crate::graph::TextureKind::D2,
            width: SIZE[0],
            height: SIZE[1],
            layers: 1,
            mips: 1,
            samples: 1,
            format: FORMAT,
            usage: USAGE,
        },
        ResourceScope::History {
            owner: super::FACES_OWNER,
            epoch: base_key.device_generation,
            initialized: true,
        },
    )?;
    let key = PipelineRole::LampCasters.key(base_key);
    prepared_keys.insert(key);
    accesses.push(Access::new(
        faces.clone(),
        0..1,
        AccessKind::AttachmentClear,
    ));
    let drawn = graph.declare(
        PassKey::LampCasters,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(key),
            accesses,
            external_side_effect: true,
        },
    );
    for &simulate in after {
        graph.dependency(simulate, drawn)?;
    }
    Ok(faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lamp_that_reaches_what_no_ray_meets_gets_faces() {
        let mut due = LampMapRefresh::zeroed();
        for (map, x) in [0.0, 20.0, 40.0].into_iter().enumerate() {
            due.maps[map][0] = [x, 0.0, 0.0, 5.0];
        }
        due.count[0] = 3;
        let person = |x: f32| {
            ShadowBounds::new([x - 0.5, 0.0, 0.0], [x + 0.5, 2.0, 1.0]).expect("a person's box")
        };
        let places = |boxes: &[ShadowBounds]| {
            let (refresh, faced) = reached_first(&due, boxes);
            assert_eq!(refresh.count[0], 3, "every map is made");
            for (row, lamp) in refresh.maps.iter().enumerate() {
                assert_eq!(lamp[2][3] > 0.0, row < faced as usize);
            }
            (refresh.maps[0][0][0], faced)
        };
        assert_eq!(places(&[]), (0.0, 0));
        assert_eq!(
            places(&[person(23.0)]),
            (20.0, 1),
            "the lamp by them is first"
        );
        assert_eq!(places(&[person(10.0)]).1, 0, "out of every lamp's reach");
        assert_eq!(places(&[person(2.0), person(44.0)]).1, 2);
    }
}

use super::{Falls, Segment, active};
use crate::optics::BodyBounds;
use crate::{foam::Foam, interaction::Interaction};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, Vec3, Vec4};
use thrum_render::{
    atmosphere::EnvironmentProducts,
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, EffectCadence,
        SceneSurface,
    },
};
use thrum_water_model::{Map, PathPoint};

pub(in crate::falls) const ROWS: usize = 32;
pub(crate) const PASS: &str = "waterfall sheet";
const TRANSLUCENCY: &str = "waterfall translucency";
const SPLASHES_PER_SEGMENT: usize = 24;
const RIBBONS_PER_SEGMENT: usize = 6;
const STRANDS_PER_SEGMENT: usize = 8;
const STRAND_SIDES: usize = 8;
const TONGUE_EDGE: f32 = 3.625;
const TONGUE_COLUMNS: usize = 12;
const PACKET_SLOTS: usize = 4;
const VERTICES_PER_SEGMENT: usize =
    STRANDS_PER_SEGMENT * 6 * (STRAND_SIDES * (ROWS + 3) + PACKET_SLOTS) + 6 * SPLASHES_PER_SEGMENT;
const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    world_time: [f32; 4],
    velocity_along: [f32; 4],
    discharge: [f32; 4],
    across_fraction: [f32; 4],
    edge_receiver: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Clock {
    phase: [f32; 4],
}

pub(crate) struct Sheet {
    mesh: wgpu::Buffer,
    clock: wgpu::Buffer,
    group: wgpu::BindGroup,
    pipelines: [wgpu::RenderPipeline; 3],
    vertices: Vec<Vertex>,
    packets: Vec<Vertex>,
    reflectors: Vec<BodyBounds>,
    packet_start: u32,
    key: Option<([u64; 2], u32)>,
    levels: Vec<u64>,
    next_levels: Vec<u64>,
}

pub(crate) fn declaration(translucent: bool, gather: bool) -> AfterOpaquePass {
    AfterOpaquePass {
        name: if translucent { TRANSLUCENCY } else { PASS }.into(),
        kind: AfterOpaqueKind::Render,
        cadence: EffectCadence::EveryFrame,
        accesses: Vec::new(),
        depth: translucent,
        write_depth: !translucent,
        refraction: false,
        images: if translucent && gather {
            crate::optics::sampled(1)
        } else {
            AfterOpaqueImages::None
        },
    }
}

impl Sheet {
    pub(crate) fn new(
        surface: &SceneSurface<'_>,
        environment: &EnvironmentProducts,
        library: &str,
        falls: &Falls,
        interaction: Option<&Interaction>,
        foam: Option<&Foam>,
        gather: Option<&crate::optics::Gather>,
    ) -> Result<Self, String> {
        let device = surface.device;
        let capacity = falls
            .records
            .iter()
            .map(|(_, record)| record.segment_capacity())
            .sum::<usize>();
        let size = (capacity * VERTICES_PER_SEGMENT * size_of::<Vertex>()) as u64;
        if size > surface.limits.max_buffer_size
            || capacity > u32::MAX as usize / VERTICES_PER_SEGMENT
        {
            return Err("fall paths exceed the device's prepared sheet capacity".into());
        }
        let mesh = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(PASS),
            size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let clock = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("waterfall sheet clock"),
            size: size_of::<Clock>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let drawing = declaration(false, false).input_layout(device);
        let mut layout_entries = vec![binding::uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT, 0)];
        let mut group_entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: clock.as_entire_binding(),
        }];
        if let Some(waves) = interaction {
            layout_entries.extend(Interaction::sample_layout(1, wgpu::ShaderStages::VERTEX));
            group_entries.extend(waves.sample_entries(1));
        }
        if let Some(stocks) = foam {
            layout_entries.extend(Foam::sample_layout().map(|mut entry| {
                entry.visibility = wgpu::ShaderStages::VERTEX;
                entry
            }));
            group_entries.extend(stocks.sample_entries());
        }
        if let Some(gather) = gather {
            layout_entries.push(crate::optics::uniform(wgpu::ShaderStages::FRAGMENT));
            group_entries.push(crate::optics::entry(gather.buffer()));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS),
            entries: &layout_entries,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: &layout,
            entries: &group_entries,
        });
        let make_layout = |drawing: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(PASS),
                bind_group_layouts: &[
                    Some(surface.view_layout),
                    Some(drawing),
                    Some(&environment.layout),
                    Some(&layout),
                ],
                immediate_size: 0,
            })
        };
        let pipeline_layout = make_layout(&drawing);
        let cloud = if surface.sun_optical_depth {
            "cloud_factor(point)"
        } else {
            "1.0"
        };
        let stocks = foam.map_or_else(
            || "fn fall_foam(_point: vec2<f32>) -> vec2<f32> { return vec2(0.0); }".into(),
            |foam| foam.stock_source()
                + "fn fall_foam(point: vec2<f32>) -> vec2<f32> { return foam_at(point, vec4(0.0)).stocks.xy; }",
        );
        let source = format!(
            "{library}\n{}\nconst FALL_LOOP: f32 = {:?};\nconst FALL_CONTACT_DROPS: f32 = {}.0;\nconst FALL_TEAR: f32 = {:?};\nconst FALL_TONGUE_EDGE: f32 = {TONGUE_EDGE:?};\nfn fall_cloud(point: vec3<f32>) -> f32 {{ return {cloud}; }}\n{}\n{stocks}\n{}\n{}",
            crate::VIEW_RECORDS,
            thrum_sea_model::LOOP_SECONDS,
            SPLASHES_PER_SEGMENT / 2,
            falls.profile.sheet.tear,
            Interaction::sample_source(3, 1, 2, interaction.is_some()),
            include_str!("../foam/noise.wgsl"),
            concat!(include_str!("pattern.wgsl"), include_str!("sheet.wgsl"))
        );
        let make_shader = |source: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(PASS),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let shader = make_shader(
            source.clone()
                + include_str!("crest_environment.wgsl")
                + include_str!("unclipped.wgsl"),
        );
        let translucent_drawing = declaration(true, gather.is_some()).input_layout(device);
        let translucent_layout = make_layout(&translucent_drawing);
        let transmission = if gather.is_some() {
            concat!(
                include_str!("../optics/regions.wgsl"),
                include_str!("crest_refraction.wgsl")
            )
        } else {
            include_str!("crest_environment.wgsl")
        };
        let translucent_shader =
            make_shader(source + transmission + include_str!("receiving_depth.wgsl"));
        let targets = surface.color_formats.map(|format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        });
        let pipelines = [
            ("sheet_solid", true),
            ("sheet_thin", false),
            ("packet_shade", false),
        ]
        .map(|(entry, depth)| {
            let (pipeline_layout, shader) = if depth {
                (&pipeline_layout, &shader)
            } else {
                (&translucent_layout, &translucent_shader)
            };
            let mut targets = targets.clone();
            // RGB carries the usual composited scene. The gather reads the
            // remaining opaque alpha as the waterfall's source confidence.
            targets[0].as_mut().expect("colour").blend = Some(wgpu::BlendState {
                color: wgpu::BlendState::ALPHA_BLENDING.color,
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: if depth {
                        wgpu::BlendFactor::OneMinusSrcAlpha
                    } else {
                        wgpu::BlendFactor::One
                    },
                    operation: wgpu::BlendOperation::Add,
                },
            });
            let maximum = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Max,
            };
            targets[2].as_mut().expect("reactive").blend = Some(wgpu::BlendState {
                color: maximum,
                alpha: maximum,
            });
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(PASS),
                layout: Some(pipeline_layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("sheet_vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &ATTRIBUTES,
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: depth.then_some(wgpu::DepthStencilState {
                    format: surface.depth_format,
                    depth_write_enabled: Some(depth),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        Ok(Self {
            mesh,
            clock,
            group,
            pipelines,
            vertices: Vec::new(),
            packets: Vec::new(),
            reflectors: Vec::new(),
            packet_start: 0,
            key: None,
            levels: Vec::new(),
            next_levels: Vec::new(),
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "wrapped seconds and frame delta fit shader floats"
    )]
    pub(crate) fn record(
        &mut self,
        queue: &wgpu::Queue,
        falls: &Falls,
        map: &Map,
        now: f64,
        previous: f64,
        reset: bool,
    ) {
        let spacing = falls.quality.knobs()[0].value;
        let key = (map.query_revision(), spacing);
        // Interpolated maps can share a revision within one tick even though
        // their receiving stages and source gauges differ.
        self.next_levels.clear();
        self.next_levels.extend(
            (0..)
                .map_while(|i| map.body(i))
                .map(|body| body.stage.value.to_bits()),
        );
        self.next_levels
            .extend(falls.records.iter().map(|(id, _)| map.gauge(*id).to_bits()));
        if self.key != Some(key) || self.levels != self.next_levels {
            std::mem::swap(&mut self.levels, &mut self.next_levels);
            self.vertices.clear();
            self.packets.clear();
            self.reflectors.clear();
            for segments in active(&falls.records, map, falls.profile.sheet) {
                let first = self.vertices.len();
                mesh(
                    &mut self.vertices,
                    &mut self.packets,
                    &segments,
                    map,
                    f64::from(spacing) * 0.001,
                    falls.profile.sheet,
                );
                let points = self.vertices[first..]
                    .iter()
                    .filter(|vertex| !(-1.5..0.0).contains(&vertex.across_fraction[1]))
                    .map(|vertex| Vec3::from_slice(&vertex.world_time));
                let (low, high) = points.fold(
                    (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                    |(low, high), point| (low.min(point), high.max(point)),
                );
                let drift = Vec3::new(0.22, 0.42, 0.22);
                self.reflectors.extend(BodyBounds::fall(
                    (low - drift).to_array(),
                    (high + drift).to_array(),
                ));
            }
            self.packet_start =
                u32::try_from(self.vertices.len()).expect("prepared sheet vertices");
            self.vertices.append(&mut self.packets);
            if !self.vertices.is_empty() {
                queue.write_buffer(&self.mesh, 0, bytemuck::cast_slice(&self.vertices));
            }
            self.key = Some(key);
        }
        queue.write_buffer(
            &self.clock,
            0,
            bytemuck::bytes_of(&Clock {
                phase: [
                    now.rem_euclid(thrum_sea_model::LOOP_SECONDS) as f32,
                    if reset {
                        0.0
                    } else {
                        (now - previous).max(0.0) as f32
                    },
                    f32::from(reset),
                    0.0,
                ],
            }),
        );
    }

    pub(crate) fn reflectors(&self) -> &[BodyBounds] {
        &self.reflectors
    }

    pub(crate) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
        environment: &EnvironmentProducts,
        translucent: bool,
    ) {
        if self.vertices.is_empty() {
            return;
        }
        let count = u32::try_from(self.vertices.len()).expect("prepared waterfall vertex count");
        pass.set_bind_group(
            2,
            environment
                .group(frame.exposure_side)
                .expect("exposure side"),
            &[],
        );
        pass.set_bind_group(3, &self.group, &[]);
        pass.set_vertex_buffer(0, self.mesh.slice(..));
        pass.set_pipeline(&self.pipelines[usize::from(translucent)]);
        pass.draw(0..self.packet_start, 0..1);
        if translucent && self.packet_start < count {
            pass.set_pipeline(&self.pipelines[2]);
            pass.draw(self.packet_start..count, 0..1);
        }
    }

    pub(crate) fn resource_bytes(&self) -> [(String, u64); 2] {
        [
            (PASS.into(), self.mesh.size()),
            ("waterfall sheet clock".into(), self.clock.size()),
        ]
    }
}

fn point_at(segment: &Segment, fraction: f64) -> (DVec3, DVec3, f64, f64) {
    let distance = fraction * segment.bottom.distance;
    let path = &segment.data.path;
    let index = path
        .partition_point(|point| point.distance <= distance)
        .clamp(1, path.len() - 1);
    let a = path[index - 1];
    let stored = path[index];
    let b = if stored.distance > segment.bottom.distance && a.distance < segment.bottom.distance {
        segment.bottom
    } else {
        stored
    };
    let world = |p: PathPoint| DVec3::new(p.place[0], p.height, p.place[1]);
    let alpha = (distance - a.distance) / (b.distance - a.distance).max(1e-9);
    let position = world(a).lerp(world(b), alpha);
    let velocity = (world(b) - world(a)) / (b.time - a.time).max(1e-9);
    (
        position,
        velocity,
        (b.time - a.time).mul_add(alpha, a.time),
        distance,
    )
}

fn trickle_roll(vertex: Vertex, fraction: f32) -> Vec3 {
    let along = vertex.velocity_along[3];
    let opening = 0.91 + 0.15 * (3.41 * along).sin() + 0.11 * (7.91 * along).cos();
    let roll = ((fraction + 0.13) / (0.36 * opening)).clamp(0.0, 1.0);
    let (out, down) = (roll * std::f32::consts::FRAC_PI_2).sin_cos();
    let flow = Vec3::from_slice(&vertex.velocity_along) * Vec3::new(1.0, 0.0, 1.0);
    (0.019 + 0.14 * down * out) * Vec3::Y + out * 0.33 * opening * flow.normalize_or_zero()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "row counts are clamped to the prepared vertex capacity and output uses shader metres"
)]
fn mesh(
    vertices: &mut Vec<Vertex>,
    packets: &mut Vec<Vertex>,
    segments: &[Segment],
    map: &Map,
    spacing: f64,
    sheet: thrum_water_model::SheetProfile,
) {
    let rows = segments
        .iter()
        .map(|segment| (segment.bottom.distance / spacing).ceil())
        .fold(1.0, f64::max)
        .min(ROWS as f64) as usize;
    for (index, segment) in segments.iter().enumerate() {
        let lip = segment.data.lip.map(DVec2::from_array);
        let centre = (lip[0] + lip[1]) * 0.5;
        let across = (lip[1] - lip[0]).normalize_or_zero();
        let level = segment
            .plunge
            .map_or(segment.bottom.height, |hit| hit.level);
        // A path entering at the bank is already below the pool's level,
        // so its foot stays on the rock as the surface moves.
        let contact = match segment.plunge {
            None => 0.0,
            Some(hit) if segment.bottom.height < hit.level - 0.01 => 1.0,
            Some(_) => 2.0,
        };
        let at = |fraction: f64, side: usize| {
            let sample = |segment: &Segment| {
                if fraction >= 0.0 {
                    return point_at(segment, fraction);
                }
                let lip = segment.data.path[0];
                let Some(tongue) = segment.tongue else {
                    let (point, velocity, time, distance) = point_at(segment, 0.0);
                    return (
                        point + DVec3::Y * segment.data.launch_depth,
                        velocity,
                        time,
                        distance,
                    );
                };
                let world =
                    |point: PathPoint| DVec3::new(point.place[0], point.height, point.place[1]);
                let z = world(lip) + DVec3::Y * segment.data.launch_depth;
                let a = world(tongue);
                (
                    z.lerp(a, -fraction),
                    (z - a) / -tongue.time,
                    -fraction * tongue.time,
                    -fraction * tongue.distance,
                )
            };
            let (mut world, mut velocity, mut time, mut distance) = sample(segment);
            let edge = side != 1;
            let outer = side / 2;
            let neighbour = if outer == 0 {
                index.checked_sub(1)
            } else {
                index.checked_add(1)
            };
            let joined = neighbour.and_then(|i| segments.get(i)).filter(|other| {
                edge && DVec2::from_array(other.data.lip[1 - outer]).distance_squared(lip[outer])
                    < 1e-10
            });
            let mut discharge = segment.data.discharge;
            let mut launch = segment.data.launch_speed;
            let mut launch_depth = segment.data.launch_depth;
            let mut top = segment.data.path[0].height;
            let lip_place = if edge { lip[outer] } else { centre };
            if let Some(neighbour) = joined {
                let (p, v, t, d) = sample(neighbour);
                world = (world + p) * 0.5;
                velocity = (velocity + v) * 0.5;
                time = f64::midpoint(time, t);
                distance = f64::midpoint(distance, d);
                discharge = f64::midpoint(discharge, neighbour.data.discharge);
                launch = f64::midpoint(launch, neighbour.data.launch_speed);
                launch_depth = f64::midpoint(launch_depth, neighbour.data.launch_depth);
                top = f64::midpoint(top, neighbour.data.path[0].height);
            } else {
                let offset = lip_place - centre;
                world += DVec3::new(offset.x, 0.0, offset.y);
            }
            let physical = sheet.sample(discharge, launch, top - world.y, distance.max(0.0));
            if fraction >= 0.0 {
                let join = (1.0 - distance / (0.25 + 3.0 * launch_depth)).clamp(0.0, 1.0);
                world.y += launch_depth * join * join;
                let normal = DVec3::new(across.x, 0.0, across.y)
                    .cross(velocity)
                    .normalize_or_zero();
                let forward = DVec3::new(velocity.x, 0.12, velocity.z);
                let outward = if normal.dot(forward) >= 0.0 {
                    normal
                } else {
                    -normal
                };
                if !edge {
                    let bulb = (4.0 * fraction * (1.0 - fraction)).max(0.0);
                    world += outward * bulb * 0.65 * physical.thickness;
                }
            }
            Vertex {
                world_time: world.as_vec3().extend(time as f32).to_array(),
                velocity_along: velocity
                    .as_vec3()
                    .extend(lip_place.dot(across) as f32)
                    .to_array(),
                discharge: [
                    launch as f32,
                    physical.white as f32,
                    physical.presence as f32,
                    physical.thickness as f32,
                ],
                across_fraction: [
                    across.x as f32,
                    segment.bottom.distance as f32,
                    across.y as f32,
                    fraction as f32,
                ],
                edge_receiver: [
                    f32::from(edge),
                    level as f32,
                    contact,
                    f32::from(joined.is_some()),
                ],
            }
        };
        let strip = |t| [at(t, 0), at(t, 1), at(t, 2)];
        let stations = || {
            [-0.65, -0.33, 0.0]
                .into_iter()
                .chain((1..=rows).map(|row| row as f64 / rows as f64))
        };
        let half = strip(0.5)[1];
        let foot = strip(1.0);
        let trickle = half.discharge[2] < 0.53;
        let thickness = f64::from(foot[1].discharge[3]) / sheet.tear;
        let spread = ((2.48 - thickness) / 0.73).clamp(0.0, 1.0) as f32;
        if trickle || spread > 0.0 {
            crest_roll(vertices, map, strip, half.velocity_along[3], trickle);
        }
        if trickle || spread > 0.0 {
            falling_filaments(
                vertices,
                packets,
                map,
                strip,
                stations,
                half.velocity_along[3],
                trickle,
            );
        } else {
            let mut top = ribbons(strip(-1.0));
            for fraction in stations() {
                let bottom = ribbons(strip(fraction));
                for (a, b) in top.into_iter().zip(bottom) {
                    stitch(vertices, a, b);
                }
                top = bottom;
            }
        }
        if segment.plunge.is_some() {
            splash(vertices, foot);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the crest is emitted in shader metres with a fixed number of columns"
)]
fn crest_roll(
    vertices: &mut Vec<Vertex>,
    map: &Map,
    strip: impl Fn(f64) -> [Vertex; 3],
    seed: f32,
    trickle: bool,
) {
    let tongue = |fraction| {
        let section = strip(fraction);
        std::array::from_fn::<_, { TONGUE_COLUMNS + 1 }, _>(|column| {
            let width_fraction = column as f32 / TONGUE_COLUMNS as f32;
            let mut vertex = section_vertex(section, width_fraction);
            // Joined paths share one film. Feather only where it
            // meets the rock at the actual outer edge of the lip.
            let taper = |end: Vertex, distance: f32| {
                (1.0 - end.edge_receiver[3]) * (1.0 - 3.6 * distance).max(0.0)
            };
            let edge = taper(section[0], width_fraction) + taper(section[2], 1.0 - width_fraction);
            vertex.edge_receiver[0] = TONGUE_EDGE + 0.25 * edge;
            let along = vertex.velocity_along[3];
            vertex.edge_receiver[2] =
                0.48 + 0.14 * (0.83 * along).cos() + 0.13 * (2.23 * along).sin();
            if trickle {
                let centre = 0.5 + 0.14 * (31.7 * seed).sin();
                let opening = (1.0 - ((width_fraction - centre) / 0.43).abs()).max(0.0);
                let opening = opening * opening * (3.0 - 2.0 * opening);
                vertex.edge_receiver[2] = -(0.14 + 0.80 * opening);
            }
            let mut lifted =
                Vec3::from_slice(&vertex.world_time) + trickle_roll(vertex, fraction as f32);
            // This part of a trickle is still a film on the brink.
            // Follow the rendered bed where the stored path crosses it.
            if let Some(rock) = map.bed().height([f64::from(lifted.x), f64::from(lifted.z)]) {
                lifted.y = lifted.y.max(rock as f32 + 0.022);
            }
            vertex.world_time = lifted.extend(vertex.world_time[3]).to_array();
            vertex
        })
    };
    let mut top = tongue(-1.0);
    let stations = if trickle { 22 } else { 20 };
    for fraction in (1..=stations).map(|row| -1.0 + f64::from(row) / 16.0) {
        let bottom = tongue(fraction);
        for column in 0..TONGUE_COLUMNS {
            vertices.extend([
                top[column],
                top[column + 1],
                bottom[column],
                top[column + 1],
                bottom[column + 1],
                bottom[column],
            ]);
        }
        top = bottom;
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the lanes are bounded and the mesh uses shader floats"
)]
fn falling_filaments<I: Iterator<Item = f64>>(
    vertices: &mut Vec<Vertex>,
    packets: &mut Vec<Vertex>,
    map: &Map,
    strip: impl Fn(f64) -> [Vertex; 3],
    stations: impl Fn() -> I,
    seed: f32,
    trickle: bool,
) {
    let count = if trickle { 1 } else { 5 };
    let spacing = 1.0 / count as f32;
    for lane in 0..count {
        let jitter = (31.7 * seed + 7.11 * lane as f32).sin();
        let variation = if trickle { 0.14 } else { 0.52 };
        let station = (lane as f32 + 0.5 + variation * jitter) * spacing;
        let width = 0.89 + 0.25 * (19.3 * seed + 13.1 * lane as f32).cos();
        let root = if trickle { 0.17 * width } else { 0.06 * width };
        let sample = |fraction: f64| {
            let shift = fraction.max(0.0) as f32
                * 0.095
                * (jitter + 0.49 * (11.7 * seed + fraction as f32 * 5.1).sin());
            section_vertex(strip(fraction), (station + shift).clamp(0.025, 0.975))
        };
        filament(vertices, sample, stations(), map, root, width, -1.0);
        if !trickle && lane % 2 == 0 {
            let departure = 0.22 + 0.17 * f64::from(jitter.abs());
            let branch = |fraction: f64| {
                let mut point = sample(fraction);
                let opening = ((fraction - departure) / 0.47).clamp(0.0, 1.0) as f32;
                let opening = opening * opening * (3.0 - 2.0 * opening);
                let across = Vec3::new(point.across_fraction[0], 0.0, point.across_fraction[2]);
                let flow = Vec3::from_slice(&point.velocity_along) * Vec3::new(1.0, 0.0, 1.0);
                let split = opening * (across * (0.24 * jitter) + flow.normalize_or_zero() * 0.09);
                let position = Vec3::from_slice(&point.world_time) + split;
                point.world_time = position.extend(point.world_time[3]).to_array();
                point
            };
            filament(
                vertices,
                branch,
                stations().filter(|station| *station > departure),
                map,
                0.0,
                0.50 * width,
                departure,
            );
        }
        let path = [0.06, 0.55, 0.98].map(|fraction| {
            let mut point = sample(fraction);
            let position = strand_centre(point, fraction, &sample, map);
            point.world_time = position.extend(point.world_time[3]).to_array();
            point
        });
        fall_packets(packets, path, 0.055 * width, 0.86);
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the number of packet slots is fixed"
)]
fn fall_packets(
    vertices: &mut Vec<Vertex>,
    [start, middle, end]: [Vertex; 3],
    radius: f32,
    cover: f32,
) {
    let p0 = Vec3::from_slice(&start.world_time);
    let end_point = Vec3::from_slice(&end.world_time);
    let forward = ((end_point - p0) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
    let seed = start.velocity_along[3];
    let spread = cover * (0.11 + 0.12 * (seed * 38.17).sin());
    let pm = Vec3::from_slice(&middle.world_time) + forward * spread;
    let p1 = end_point + forward * (0.55 * spread);
    let duration = (end.world_time[3] - start.world_time[3]).max(0.001);
    let t = ((middle.world_time[3] - start.world_time[3]) / duration).clamp(0.05, 0.95);
    // A quadratic in flight time shares three points of the prepared path.
    let quadratic = (pm - p0 - (p1 - p0) * t) / (t * (t - 1.0));
    let linear = p1 - p0 - quadratic;
    for slot in 0..PACKET_SLOTS {
        let phase = slot as f32 / PACKET_SLOTS as f32;
        for [x, y] in [
            [-1.0, -1.0],
            [1.0, -1.0],
            [-1.0, 1.0],
            [-1.0, 1.0],
            [1.0, -1.0],
            [1.0, 1.0],
        ] {
            vertices.push(Vertex {
                world_time: p0.extend(duration).to_array(),
                velocity_along: linear.extend(seed).to_array(),
                discharge: quadratic.extend(radius).to_array(),
                across_fraction: [x, -1.75, y, phase],
                edge_receiver: [cover, 0.0, 0.0, 0.0],
            });
        }
    }
}

fn section_vertex(section: [Vertex; 3], distance: f32) -> Vertex {
    let (a, b, t) = if distance <= 0.5 {
        (section[0], section[1], 2.0 * distance)
    } else {
        (section[1], section[2], 2.0 * distance - 1.0)
    };
    let interpolate = |a, b| Vec4::from_array(a).lerp(Vec4::from_array(b), t).to_array();
    Vertex {
        world_time: interpolate(a.world_time, b.world_time),
        velocity_along: interpolate(a.velocity_along, b.velocity_along),
        discharge: interpolate(a.discharge, b.discharge),
        across_fraction: interpolate(a.across_fraction, b.across_fraction),
        edge_receiver: interpolate(a.edge_receiver, b.edge_receiver),
    }
}

#[expect(clippy::cast_precision_loss, reason = "ribbon indices are bounded")]
fn ribbons(section: [Vertex; 3]) -> [[Vertex; 3]; RIBBONS_PER_SEGMENT] {
    let at = |distance: f32| {
        let mut vertex = section_vertex(section, distance);
        vertex.edge_receiver[0] = 0.0;
        vertex.edge_receiver[3] = 0.0;
        vertex
    };
    let half_width = 0.5 / RIBBONS_PER_SEGMENT as f32;
    std::array::from_fn(|index| {
        let middle = (2.0 * index as f32 + 1.0) * half_width;
        let centre = at(middle);
        let [ax, _, az, fraction] = centre.across_fraction;
        let along = centre.velocity_along[3];
        let fold = (0.5 + 0.5 * (along * 5.63).sin()) * (0.5 + 0.5 * (along * 12.29).cos());
        let separation = ((fraction - 0.41 - 0.23 * fold) / 0.43).clamp(0.0, 1.0);
        let split = separation * separation * (3.0 - 2.0 * separation);
        let film = centre.discharge[2];
        let tearing = 0.20 + 0.80 * (1.0 - film);
        let narrowed = half_width * (1.0 - split * tearing * (0.10 + 0.34 * fold));
        let velocity = Vec3::from_slice(&centre.velocity_along);
        let normal = Vec3::new(ax, 0.0, az).cross(velocity).normalize_or_zero();
        let outward = normal
            * if normal.dot(Vec3::new(velocity.x, 0.12, velocity.z)) >= 0.0 {
                1.0
            } else {
                -1.0
            };
        let depth = (0.034 + 0.24 * fold) * split * (1.0 - fraction).max(0.0).sqrt();
        [-1.0_f32, 0.0, 1.0].map(|edge| {
            let mut vertex = at(edge.mul_add(narrowed, middle));
            let position =
                Vec3::from_slice(&vertex.world_time) + outward * depth * (1.0 - 0.42 * edge.abs());
            vertex.world_time = position.extend(vertex.world_time[3]).to_array();
            vertex.edge_receiver[0] = edge.abs();
            vertex.edge_receiver[3] = along;
            vertex
        })
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "prepared positions fit GPU metres"
)]
fn strand_centre(
    vertex: Vertex,
    fraction: f64,
    sample: &impl Fn(f64) -> Vertex,
    map: &Map,
) -> Vec3 {
    let world = Vec3::from_slice(&vertex.world_time);
    let before = Vec3::from_slice(&sample((fraction - 0.08).max(0.0)).world_time);
    let after = Vec3::from_slice(&sample((fraction + 0.08).clamp(0.0, 1.0)).world_time);
    let smoothing = (4.0 * fraction * (1.0 - fraction)).max(0.0) as f32;
    let join = ((0.96 - fraction as f32) / 0.83).clamp(0.0, 1.0);
    let join = join * join * (3.0 - 2.0 * join);
    let mut position = world.lerp((before + after) * 0.5, 0.46 * smoothing)
        + trickle_roll(vertex, fraction as f32) * join;
    let flight = (fraction as f32).clamp(0.0, 1.0);
    let separation = (std::f32::consts::PI * flight).sin().powi(2);
    let flow = Vec3::from_slice(&vertex.velocity_along) * Vec3::new(1.0, 0.0, 1.0);
    let launch = 0.16 + 0.15 * (vertex.velocity_along[3] * 11.71).sin();
    position += flow.normalize_or_zero() * (launch * separation);
    if fraction < 0.15
        && let Some(rock) = map
            .bed()
            .height([f64::from(position.x), f64::from(position.z)])
    {
        position.y = position.y.max(rock as f32 + 0.035);
    }
    position
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "station and geometry values are emitted as shader floats"
)]
fn filament(
    vertices: &mut Vec<Vertex>,
    sample: impl Fn(f64) -> Vertex,
    stations: impl Iterator<Item = f64>,
    map: &Map,
    root: f32,
    width_scale: f32,
    start: f64,
) {
    let launch = sample(0.0);
    let departure = launch.velocity_along[3];
    let [x, _, z, _] = launch.across_fraction;
    let across = Vec3::new(x, 0.0, z);
    let falling = Vec3::from_slice(&sample(0.32).velocity_along);
    let forward = Vec3::new(launch.velocity_along[0], 0.10, launch.velocity_along[2]);
    // Keep the ring's winding fixed through the whole stream. Choosing its
    // side from each local tangent can turn a section inside out.
    let orientation = if across.cross(falling).dot(forward) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let downstream = orientation * Vec3::new(z, 0.0, -x);
    let front_plane = downstream.dot(Vec3::from_slice(&sample(0.55).world_time));
    let section = |fraction: f64| {
        let mut vertex = sample(fraction);
        let [ax, distance, az, _] = vertex.across_fraction;
        let across = orientation * Vec3::new(ax, 0.0, az);
        let velocity = Vec3::from_slice(&vertex.velocity_along);
        let outward = across.cross(velocity).normalize_or_zero();
        let tip = 1.0 - fraction.clamp(0.0, 1.0) as f32;
        let throat = tip.max(0.16).sqrt();
        let edge = vertex.velocity_along[3];
        let swell = 0.86 + 0.13 * (edge * 6.21 + fraction as f32 * 9.35).sin();
        let growth = ((fraction - start) / 0.20).clamp(0.0, 1.0) as f32;
        let radius = width_scale
            * swell
            * (1.65 * vertex.discharge[3].sqrt()).clamp(0.045, 0.118)
            * throat
            * growth
            * growth
            * (3.0 - 2.0 * growth);
        let leave_lip = ((fraction as f32 + 0.11) / 0.38).clamp(0.0, 1.0);
        let lift = leave_lip * leave_lip * (3.0 - 2.0 * leave_lip);
        let centre =
            strand_centre(vertex, fraction, &sample, map) + outward * lift * (radius + 0.038 * tip);
        let age = vertex.world_time[3];
        vertex.across_fraction = [across.x, -2.0 - distance, across.z, fraction as f32];
        vertex.velocity_along[3] = departure;
        vertex.edge_receiver[3] = front_plane;
        let tongue = radius + root * (1.0 - lift);
        std::array::from_fn::<_, STRAND_SIDES, _>(|index| {
            let turn = index as f32 / STRAND_SIDES as f32;
            let (depth, width) = (std::f32::consts::TAU * turn).sin_cos();
            let section =
                across * (width * tongue) + outward * (depth * radius * (0.23 + 0.77 * lift));
            vertex.world_time = (centre + section).extend(age).to_array();
            vertex.edge_receiver[0] = 4.0 * turn;
            vertex
        })
    };
    let mut top = section(start);
    for station in stations {
        let bottom = section(station);
        for (i, &first) in top.iter().enumerate() {
            let next = (i + 1) % top.len();
            vertices.extend([
                first,
                top[next],
                bottom[i],
                top[next],
                bottom[next],
                bottom[i],
            ]);
        }
        top = bottom;
    }
}

fn stitch(vertices: &mut Vec<Vertex>, top: [Vertex; 3], bottom: [Vertex; 3]) {
    for edge in 0..2 {
        vertices.extend([
            top[edge],
            top[edge + 1],
            bottom[edge],
            top[edge + 1],
            bottom[edge + 1],
            bottom[edge],
        ]);
    }
}

// Render the liquid thrown back out of the impact as separate drops. The
// plunge's impulse and foam birth still use the original receiving level.
#[expect(clippy::cast_precision_loss, reason = "the drop count is bounded")]
fn splash(vertices: &mut Vec<Vertex>, foot: [Vertex; 3]) {
    for drop in 0..SPLASHES_PER_SEGMENT {
        let fraction = (drop as f32 + 0.5) / SPLASHES_PER_SEGMENT as f32;
        let mut vertex = foot[1];
        vertex.world_time = Vec4::from_array(foot[0].world_time)
            .lerp(Vec4::from_array(foot[2].world_time), fraction)
            .to_array();
        vertex.world_time[1] = vertex.edge_receiver[1];
        vertex.velocity_along[3] = (foot[2].velocity_along[3] - foot[0].velocity_along[3])
            .mul_add(fraction, foot[0].velocity_along[3]);
        vertex.discharge[2] = drop as f32;
        vertex.across_fraction[1] = -1.0;
        vertices.extend([0.0, 1.0, 2.0, 2.0, 1.0, 3.0].map(|corner| {
            vertex.across_fraction[3] = corner;
            vertex
        }));
    }
}

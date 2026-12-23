use super::{Budget, Contact, Report, Whitewater, Witness};
use crate::{
    column::{COMPONENT_LIMIT, Component},
    map_gpu::declarations_at,
    surf::SurfGpu,
};
use bytemuck::{Pod, Zeroable};
use std::fmt::Write;
use thrum_render::binding;
use thrum_render::{
    contribution::{
        ContributionFrame, EffectAccess, EffectCadence, EffectGraph, EffectPass, EffectTime,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
    runtime::DeviceSite,
};

mod impacts;
#[cfg(test)]
mod tests;

pub(super) const SIDE: u32 = 256;
const CELLS: u64 = (SIDE * SIDE) as u64;
const SPACING: [f32; 2] = [0.25, 2.0];
const MAX_TICKS: u64 = 8;
const STOCK_RECORDS: u64 = 4 * CELLS + 2;
const SPRAY_SIDE: u32 = 32;
// Each moving body or impact owns one workgroup. These banks are
// independent of the scrolling windows that carry the foam field.
const IMPACT_LIMIT: usize = 16;
const FAN_COUNT: u32 = 64;
const SPRAY_RECORD_BYTES: u64 = 32;
const PASS: &str = "whitewater";
const SURF_FIRST: u32 = 12;
const SHORE_BIRTHS: u32 = 17;
const PLUNGE_BINDING: u32 = 25;
pub(super) const HULL_LIMIT: usize = 16;
const ENTRY_POINTS: [&str; 4] = [
    "prepare_transport",
    "step_foam",
    "measure_held",
    "resample_foam",
];

/// What the recorded frame asks of the foam pass.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Idle,
    Step,
    /// Re-sample the stocks into a window of another size instead of stepping.
    Resample,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HullRecord {
    location_axis: [f32; 4],
    extent_rate: [f32; 4],
    velocity: [f32; 4],
    section: [f32; 4],
}

impl From<&Contact> for HullRecord {
    fn from(contact: &Contact) -> Self {
        let hull = contact.hull;
        let (depth, [fx, fz]) = contact
            .propeller
            .map_or((0.0, [0.0; 2]), |p| (p.depth, p.thrust));
        let [x, z] = hull.place;
        let [dx, dz] = hull.forward;
        let [length, width] = hull.extent;
        Self {
            location_axis: [x, z, dx, dz],
            extent_rate: [length, width, hull.drag_power, depth],
            velocity: [hull.velocity[0], hull.velocity[1], fx, fz],
            section: contact
                .waterline
                .and_then(|w| w.parameters(hull.extent))
                .unwrap_or([-1., 0., 0., 0.]),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    origins: [[i32; 4]; 4],
    banks: [u32; 4],
    time_wind: [f32; 4],
    camera: [f32; 4],
    jacobian_variance: [f32; 4],
    long_bounds: [f32; 4],
    hulls: [HullRecord; HULL_LIMIT],
    components: [Component; COMPONENT_LIMIT],
    strikes: [[f32; 4]; IMPACT_LIMIT],
    release: [[f32; 4]; IMPACT_LIMIT],
    // Fixed footer read by the submitted-frame browser probe.
    window: [u32; 4],
    hold: [f32; 4],
}

#[derive(Clone, Copy)]
struct Endpoint {
    tick: u64,
    origins: [[i32; 2]; 2],
    bank: u32,
}

#[derive(Clone, Copy)]
struct Frame {
    time: EffectTime,
    generation: u64,
    side: u32,
    endpoints: [Endpoint; 2],
    report: Report,
    spray_until: f64,
}

#[derive(PartialEq, Eq)]
enum ContactWork {
    Idle,
    Draw,
    EmitAndDraw,
}

pub(crate) struct Foam {
    whitewater: Whitewater,
    stocks: wgpu::Buffer,
    settings: wgpu::Buffer,
    scratch: wgpu::Buffer,
    shore_births: Option<wgpu::Buffer>,
    plunge_births: Option<wgpu::Buffer>,
    group: wgpu::BindGroup,
    pipelines: [thrum_render::runtime::ComputePipeline; 4],
    prepare_shore_births: Option<thrum_render::runtime::ComputePipeline>,
    emit_spray: Option<thrum_render::runtime::ComputePipeline>,
    contact: Option<thrum_render::runtime::ComputePipeline>,
    contact_work: ContactWork,
    impacts: impacts::Impacts,
    staged_impacts: impacts::Impacts,
    shore_spray: bool,
    shore_slots: u32,
    splash_duration: f32,
    stock_source: Option<wgpu::Buffer>,
    committed: Option<Frame>,
    recorded: Option<Frame>,
    work: Work,
    initial_report: Report,
    flow: bool,
    waves: bool,
}

fn buffer(device: &DeviceSite, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

fn wave_birth_source(waves: bool) -> &'static str {
    if waves {
        include_str!("wave_births.wgsl")
    } else {
        "fn foam_wave(_point: vec2<f32>, _gains: vec4<f32>, _spacing: f32) -> FilteredWave {
        return FilteredWave(0.0, vec3(1.0, 0.0, 1.0), vec2(0.0));
     }\n"
    }
}

fn transport_source(river: bool, plunge: bool) -> String {
    let (prepare, finish) = if river {
        (
            include_str!("river_transport.wgsl"),
            include_str!("river_transport_finish.wgsl"),
        )
    } else {
        (
            include_str!("transport.wgsl"),
            include_str!("transport_finish.wgsl"),
        )
    };
    if plunge {
        format!(
            "const PLUNGE_BINDING: u32 = {PLUNGE_BINDING}u;\n{}{prepare}            stocks = add_births(stocks, rates + plunge_births(point, spacing), dt);\n{finish}",
            include_str!("plunge.wgsl")
        )
    } else {
        format!("{prepare}            stocks = add_births(stocks, rates, dt);\n{finish}")
    }
}

impl Foam {
    const SPRAY_COUNT: u32 = SPRAY_SIDE * SPRAY_SIDE;
    // One writer per 4×4 block, with separate fine and coarse windows.
    const RIM_SAMPLES: u32 = 8;
    const JET_SAMPLES: u32 = 3;
    const SHORE_SPRAY_COUNT: u32 = 2 * (SIDE / 4) * (SIDE / 4);
    pub(crate) fn spray_draw(&self) -> (u32, u32) {
        if self.shore_spray {
            (6 * 6, self.shore_slots)
        } else {
            (6, Self::SPRAY_COUNT)
        }
    }

    pub(crate) fn contact_visible(&self) -> bool {
        self.contact_work != ContactWork::Idle
    }
    pub(crate) fn draw_contact(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.contact_visible() {
            let first = self.spray_draw().1;
            pass.draw(0..36, first..first + Self::contact_count());
        }
    }

    fn contact_count() -> u32 {
        u32::try_from(HULL_LIMIT + IMPACT_LIMIT).expect("bounded emitter count") * FAN_COUNT
    }

    fn sample_prefix(surf: bool) -> String {
        let [fine, coarse] = SPACING;
        let handoff_cells = if surf { 2 * CELLS } else { 1 };
        format!(
            "const FOAM_SIDE: i32 = {SIDE};\nconst FOAM_SPACING = array({fine:?}, {coarse:?});\n\
             const FOAM_STOCK_RECORDS: u32 = {STOCK_RECORDS}u;\n\
             const FOAM_HANDOFF_CELLS: u32 = {handoff_cells}u;\nconst FOAM_HANDOFF: bool = {surf};\n\
             const HULL_LIMIT: u32 = {HULL_LIMIT}u;\nconst COMPONENT_LIMIT: u32 = {COMPONENT_LIMIT}u;\n\
             const IMPACT_LIMIT:u32 = {IMPACT_LIMIT}u;\nconst FAN_COUNT:u32 = {FAN_COUNT}u;\nconst SPRAY_SIDE: u32 = {SPRAY_SIDE}u;\n"
        ) + include_str!("../column/records.wgsl")
    }

    fn shore_source(surf: Option<&SurfGpu>, shore_spray: bool) -> String {
        if let Some(surf) = surf {
            SurfGpu::source(0, SURF_FIRST, surf.features())
                + &format!("const SHORE_SPRAY = {shore_spray};\n")
                + &format!(
                    "const RIM_START={}u; const RIM_SAMPLES={}u; const JET_SAMPLES={}u;\n",
                    Self::SHORE_SPRAY_COUNT,
                    Self::RIM_SAMPLES,
                    Self::JET_SAMPLES
                )
                + include_str!("spray_rim.wgsl")
                + include_str!("spray_shore.wgsl")
                + include_str!("shore.wgsl")
        } else {
            "fn shore_state(_level:u32, _local:vec2<i32>)->u32 {return 0u;}
             fn stranded_shore(_local: vec2<i32>) -> bool { return false; }
             fn shore_uprush(_level: u32, _local: vec2<i32>, plain: vec2<f32>) -> vec2<f32> { return plain; }
             fn shore_rates(_level: u32, _local: vec2<i32>, loss: f32) -> vec2<f32> {
                 return vec2(loss, 0.22 * loss);
             }"
            .to_owned()
        }
    }

    fn source(surf: bool, waves: bool) -> String {
        Self::sample_prefix(surf)
            + crate::column::source(waves)
            + include_str!("sample_bindings.wgsl")
            + include_str!("sample_column.wgsl")
            + include_str!("sample.wgsl")
    }

    pub(crate) fn sample_source(&self) -> String {
        Self::source(self.prepare_shore_births.is_some(), self.waves)
    }

    pub(crate) fn stock_source(&self) -> String {
        Self::sample_prefix(self.prepare_shore_births.is_some())
            + include_str!("sample_bindings.wgsl")
            + include_str!("sample.wgsl")
    }

    pub(crate) fn sample_layout() -> [wgpu::BindGroupLayoutEntry; 2] {
        [
            binding::storage(9, wgpu::ShaderStages::FRAGMENT, true, 0),
            binding::uniform(10, wgpu::ShaderStages::FRAGMENT, 0),
        ]
    }

    pub(crate) fn sample_entries(&self) -> [wgpu::BindGroupEntry<'_>; 2] {
        [
            wgpu::BindGroupEntry {
                binding: 9,
                resource: self.stocks.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: self.settings.as_entire_binding(),
            },
        ]
    }

    fn shore_capacity(shore_spray: bool, surf: Option<&SurfGpu>) -> u32 {
        if !shore_spray {
            0
        } else if surf.is_some_and(|s| s.splash_duration() > 0.0) {
            Self::SHORE_SPRAY_COUNT + (Self::RIM_SAMPLES + Self::JET_SAMPLES) * SIDE
        } else {
            Self::SHORE_SPRAY_COUNT
        }
    }

    fn spray_bytes(shore_slots: u32, enabled: bool, contact: bool) -> u64 {
        let base = if shore_slots > 0 {
            shore_slots
        } else if enabled {
            Self::SPRAY_COUNT
        } else {
            1
        };
        let count = if contact {
            base + Self::contact_count()
        } else {
            base
        };
        SPRAY_RECORD_BYTES * u64::from(count)
    }

    pub(crate) fn new(
        device: &DeviceSite,
        whitewater: Whitewater,
        initial_report: Report,
        field_layout: &[wgpu::BindGroupLayoutEntry],
        field: &[wgpu::BindGroupEntry<'_>],
        wake: bool,
        surf: Option<&SurfGpu>,
        map: Option<&crate::map_gpu::MapGpu>,
        flow: Option<(thrum_water_model::FlowBandsProfile, u32)>,
        plunge_capacity: Option<usize>,
        waves: bool,
        spray: bool,
        previous: Option<&Self>,
    ) -> Self {
        use wgpu::BufferUsages as Usage;
        use wgpu::ShaderStages as Stages;
        let shore_spray = spray && surf.is_some();
        let contact_enabled = wake && spray;
        let shore_slots = Self::shore_capacity(shore_spray, surf);
        let spray_bytes = Self::spray_bytes(shore_slots, spray, contact_enabled);
        let stocks = buffer(
            device,
            "foam endpoints",
            STOCK_RECORDS * 16 + if surf.is_some() { 2 * CELLS * 4 } else { 16 } + spray_bytes,
            Usage::STORAGE | Usage::COPY_SRC | Usage::COPY_DST,
        );
        let settings = buffer(
            device,
            "foam settings",
            size_of::<Settings>() as u64,
            Usage::UNIFORM | Usage::STORAGE | Usage::COPY_DST,
        );
        let scratch = buffer(
            device,
            "foam transport",
            2 * CELLS * 32,
            Usage::STORAGE | Usage::COPY_SRC,
        );
        let shore_births = surf.map(|_| {
            buffer(
                device,
                "shore birth sources",
                2 * CELLS * 48,
                Usage::STORAGE,
            )
        });
        let plunge_births = plunge_capacity.map(|capacity| {
            buffer(
                device,
                "plunge birth sources",
                (16 + capacity * size_of::<crate::falls::Source>()) as u64,
                Usage::STORAGE | Usage::COPY_DST,
            )
        });
        let mut entries: Vec<_> = field_layout
            .iter()
            .map(|&entry| {
                let mut entry = entry;
                entry.visibility = Stages::COMPUTE;
                entry
            })
            .collect();
        entries.extend([
            binding::storage(9, Stages::COMPUTE, false, 0),
            binding::uniform(10, Stages::COMPUTE, 0),
            binding::storage(11, Stages::COMPUTE, false, 0),
        ]);
        if surf.is_some() {
            entries.extend(SurfGpu::layout(SURF_FIRST, Stages::COMPUTE));
            entries.push(binding::storage(SHORE_BIRTHS, Stages::COMPUTE, false, 0));
        }
        if plunge_births.is_some() {
            entries.push(binding::storage(PLUNGE_BINDING, Stages::COMPUTE, true, 0));
        }
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS),
            entries: &entries,
        });
        let mut bindings: Vec<_> = field
            .iter()
            .cloned()
            .chain([
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: stocks.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: settings.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: scratch.as_entire_binding(),
                },
            ])
            .collect();
        if let Some((surf, births)) = surf.zip(shore_births.as_ref()) {
            bindings.extend(surf.entries(SURF_FIRST));
            bindings.push(wgpu::BindGroupEntry {
                binding: SHORE_BIRTHS,
                resource: births.as_entire_binding(),
            });
        }
        if let Some(buffer) = &plunge_births {
            bindings.push(wgpu::BindGroupEntry {
                binding: PLUNGE_BINDING,
                resource: buffer.as_entire_binding(),
            });
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: &group_layout,
            entries: &bindings,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[Some(&group_layout)],
            immediate_size: 0,
        });
        let shore = Self::shore_source(surf, shore_spray);
        let mut source = (include_str!("../field.wgsl").to_owned()
            + &Self::source(surf.is_some(), waves))
            .replace("@group(3)", "@group(0)")
            .replace(
                "var<storage, read> foam_stocks",
                "var<storage, read_write> foam_stocks",
            )
            + &map.map_or_else(|| declarations_at(0), |map| map.sampling_source(0))
            + &crate::interaction::Interaction::sample_source(0, 7, 8, wake)
            + &crate::flow::carriage_source(flow.is_some())
            + &shore
            + include_str!("../crest_map.wgsl")
            + include_str!("section.wgsl")
            + include_str!("../underwater/bubbles.wgsl")
            + include_str!("wash.wgsl")
            + include_str!("sweep.wgsl")
            + include_str!("births.wgsl")
            + include_str!("noise.wgsl")
            + wave_birth_source(waves)
            + &transport_source(flow.is_some(), plunge_births.is_some())
            + include_str!("step.wgsl");
        if spray && !shore_spray {
            source.push_str(include_str!("spray.wgsl"));
        }
        if contact_enabled {
            let first = if shore_spray {
                shore_slots
            } else {
                Self::SPRAY_COUNT
            };
            writeln!(source, "\nconst CONTACT_START:u32={first}u;").expect("write contact start");
            source.push_str(include_str!("bow.wgsl"));
            source.push_str(include_str!("contact_spray.wgsl"));
        }
        if let Some((profile, first)) = flow {
            source.push_str(&crate::flow::constants(profile, first));
            source.push_str(include_str!("flow.wgsl"));
            let [onset, full] = super::CHART_LOSS_BREAKING;
            writeln!(
                &mut source,
                "const CHART_LOSS_BIRTH_RATE: f32 = {:?};
const CHART_LOSS_BREAKING = vec2<f32>({onset:?}, {full:?});",
                super::CHART_LOSS_BIRTH_RATE
            )
            .expect("foam loss constant");
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = |entry_point| {
            device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        // Only the parcel tail changes on a spray edit. The stock kernels
        // use the same layout and read the selected mode from the settings.
        let pipelines =
            previous.map_or_else(|| ENTRY_POINTS.map(pipeline), |foam| foam.pipelines.clone());
        let prepare_shore_births = surf.map(|_| pipeline("prepare_shore_births"));
        let contact = contact_enabled.then(|| pipeline("emit_contact_spray"));
        let emit_spray = (spray && !shore_spray).then(|| pipeline("emit_crest_spray"));
        Self {
            whitewater,
            stocks,
            settings,
            scratch,
            shore_births,
            plunge_births,
            group,
            pipelines,
            prepare_shore_births,
            emit_spray,
            contact,
            contact_work: ContactWork::Idle,
            impacts: impacts::Impacts::default(),
            staged_impacts: impacts::Impacts::default(),
            shore_spray,
            shore_slots,
            splash_duration: surf.map_or(0.0, SurfGpu::splash_duration),
            stock_source: None,
            committed: None,
            recorded: None,
            work: Work::Idle,
            initial_report,
            flow: flow.is_some(),
            waves,
        }
    }

    pub(crate) fn declare(
        &self,
        graph: &mut EffectGraph,
        mut inputs: Vec<EffectAccess>,
    ) -> EffectAccess {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: self.stocks.size(),
                usage: self.stocks.usage(),
            },
            ResourceScope::Persistent {
                owner: 0x666f_616d,
                epoch: 0,
                initialized: true,
            },
        ));
        let read = EffectAccess {
            resource,
            range: 0..self.stocks.size(),
            kind: AccessKind::StorageRead,
            view: None,
            history: None,
        };
        if let Some(births) = &self.plunge_births {
            let resource = graph.resources.len();
            graph.resources.push((
                ResourceDescriptor::Buffer {
                    bytes: births.size(),
                    usage: births.usage(),
                },
                ResourceScope::Persistent {
                    owner: 0x706c_6e67,
                    epoch: 0,
                    initialized: true,
                },
            ));
            inputs.push(EffectAccess {
                resource,
                range: 0..births.size(),
                kind: AccessKind::StorageRead,
                view: None,
                history: None,
            });
        }
        inputs.push(EffectAccess {
            kind: AccessKind::StorageReadWrite,
            ..read.clone()
        });
        graph.passes.push(EffectPass {
            name: PASS.into(),
            cadence: EffectCadence::Skippable,
            async_eligible: false,
            accesses: inputs,
        });
        read
    }

    pub(crate) fn resource_bytes(&self) -> impl Iterator<Item = (String, u64)> + '_ {
        [
            ("foam endpoints".into(), self.stocks.size()),
            ("foam transport".into(), self.scratch.size()),
            ("foam settings".into(), self.settings.size()),
        ]
        .into_iter()
        .chain(
            self.shore_births
                .iter()
                .map(|buffer| ("shore birth sources".into(), buffer.size())),
        )
        .chain(
            self.plunge_births
                .iter()
                .map(|buffer| ("plunge birth sources".into(), buffer.size())),
        )
    }

    pub(crate) fn write_plunges(&self, queue: &wgpu::Queue, rows: &[crate::falls::Source]) {
        if let Some(buffer) = &self.plunge_births {
            let count = u32::try_from(rows.len()).expect("prepared plunge count");
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(&[count, 0, 0, 0]));
            if !rows.is_empty() {
                queue.write_buffer(buffer, 16, bytemuck::cast_slice(rows));
            }
        }
    }

    pub(crate) fn update_forcing(
        &mut self,
        wind: [f32; 2],
        jacobian_variances: [f32; 4],
        long_bounds: [f32; 4],
    ) {
        self.whitewater.wind = wind;
        self.whitewater.jacobian_variance = jacobian_variances;
        self.whitewater.long_bounds = long_bounds;
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "window and step values have bounded GPU representations"
    )]
    pub(crate) fn record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &ContributionFrame,
        long: &[thrum_sea_model::Component],
        chop: f64,
        seconds: f64,
        hits: &[thrum_water_model::Impulse],
        budget: Budget,
    ) -> bool {
        // Retry the copy on a cancelled frame, before any resampling or step.
        if let Some(source) = &self.stock_source {
            encoder.copy_buffer_to_buffer(source, 0, &self.stocks, 0, STOCK_RECORDS * 16);
        }
        self.recorded = None;
        self.work = Work::Idle;
        let time = frame.time;
        let mut settings = Settings::zeroed();
        let previous = self.committed;
        // A fixed capture may read the existing endpoints but cannot change
        // their dimensions or clear either bank.
        let side = if time.capture {
            previous.map_or(budget.side, |old| old.side)
        } else {
            budget.side
        };
        settings.window[0] = side;
        settings.window[2] = self.splash_duration.to_bits();
        let restart = previous.is_none_or(|old| {
            old.time.epoch != time.epoch
                || old.time.timeline != time.timeline
                || old.time.tick_duration != time.tick_duration
                || old.time.tick > time.tick
                || old.generation != frame.generation
        });
        // Only the level size changed: keep the stocks the two windows share.
        let resized = !restart && previous.is_some_and(|old| old.side != side);
        let reset = restart || resized;
        let holding =
            !reset && previous.is_some_and(|old| time.tick - old.time.tick < budget.cadence);
        let endpoints = if time.capture || holding {
            previous.map(|old| old.endpoints)
        } else {
            let old = previous.map(|old| old.endpoints[1]);
            let origins = SPACING.map(|spacing| {
                [frame.camera[0], frame.camera[2]]
                    .map(|v| (v / spacing).floor().clamp(-1e8, 1e8) as i32 - side.cast_signed() / 2)
            });
            let next = Endpoint {
                tick: time.tick,
                origins,
                bank: old.map_or(0, |old| 1 - old.bank),
            };
            let mut report = previous.map_or(self.initial_report, |old| old.report);
            let endpoints = if let Some(previous) = previous.filter(|_| resized) {
                // Both endpoints stand at this tick, so the draw reads the re-sampled bank.
                settings.window[1] = previous.side;
                self.work = Work::Resample;
                [
                    Endpoint {
                        tick: time.tick,
                        ..previous.endpoints[1]
                    },
                    next,
                ]
            } else if reset {
                encoder.clear_buffer(&self.stocks, 0, None);
                report.resets += 1;
                [
                    Endpoint {
                        bank: 1 - next.bank,
                        ..next
                    },
                    next,
                ]
            } else {
                let old = old.expect("foam previous endpoint");
                let elapsed = time.tick - old.tick;
                let ticks = elapsed.min(MAX_TICKS);
                report.dropped_ticks += elapsed - ticks;
                settings.time_wind[0] = time.tick_duration.as_secs_f32() * ticks as f32;
                self.work = Work::Step;
                [old, next]
            };
            report.ticks = endpoints.map(|end| end.tick);
            self.recorded = Some(Frame {
                time,
                generation: frame.generation,
                side,
                endpoints,
                spray_until: previous
                    .filter(|_| !reset)
                    .map_or(f64::NEG_INFINITY, |p| p.spray_until),
                report,
            });
            Some(endpoints)
        };
        if let Some([old, next]) = endpoints {
            settings.banks = [old.bank, next.bank, 0, 0];
            for (row, coordinates) in settings
                .origins
                .iter_mut()
                .zip(old.origins.into_iter().chain(next.origins))
            {
                row[..2].copy_from_slice(&coordinates);
            }
            let interval = (next.tick - old.tick) as f32;
            settings.time_wind[1] = if interval == 0.0 {
                1.0
            } else {
                let offset = if time.tick >= old.tick {
                    (time.tick - old.tick) as f32
                } else {
                    -((old.tick - time.tick) as f32)
                };
                ((offset - 1.0 + time.alpha) / interval).clamp(0.0, 1.0)
            };
            if holding && !time.capture && budget.cadence > 1 && time.tick > next.tick {
                let age_ticks = (time.tick - next.tick) as f32 - 1.0 + time.alpha;
                settings.hold[0] = age_ticks.max(0.0) * time.tick_duration.as_secs_f32();
            }
        }
        settings.hold[1] = seconds as f32;
        settings.hold[2] = f32::from(self.has_spray());
        settings.time_wind[2..].copy_from_slice(&self.whitewater.wind);
        settings.jacobian_variance = self.whitewater.jacobian_variance;
        settings.long_bounds = self.whitewater.long_bounds;
        if self.flow {
            settings.long_bounds[2] = f32::from(self.whitewater.input.chart_loss_births());
        }
        let origin = [frame.camera[0], frame.camera[2]];
        let tick_seconds = time.tick_duration.as_secs_f32();
        // A normal step samples its committed tick. Catch-up steps sample
        // the middle of the elapsed interval they deposit and transport over.
        let midpoint = if settings.time_wind[0] > tick_seconds {
            0.5 * settings.time_wind[0]
        } else {
            0.0
        };
        settings.window[3] = ((1.0 - time.alpha) * tick_seconds).to_bits();
        settings.camera = [
            origin[0],
            origin[1],
            (1.0 - time.alpha) * tick_seconds - midpoint,
            chop as f32,
        ];
        // Long spectra have stable slots for forcing transitions. A
        // dormant slot contributes nothing even during inverse iteration.
        // Preserve the sum order of every nonzero component.
        for component in long.iter().filter(|wave| wave.amplitude != 0.0) {
            settings.components[settings.banks[3] as usize] =
                Component::at(component, origin, seconds);
            settings.banks[3] += 1;
        }
        let page = self.whitewater.input.0.lock().expect("foam hull input");
        // The attached part of the bow sheet follows a presented hull
        // even while its foam banks hold. Only Step can admit births.
        if page.0 == time.tick {
            settings.banks[2] = u32::try_from(page.1.len()).expect("bounded foam sources");
            for (out, body) in settings.hulls.iter_mut().zip(&page.1) {
                *out = body.into();
            }
        }
        let mut active_contact = false;
        // A hold can still admit gameplay impacts. Keep the existing
        // endpoints and their clock so this never delays the next step.
        if holding && !time.capture && !hits.is_empty() {
            self.recorded = previous;
        }
        if let Some(record) = &mut self.recorded {
            self.staged_impacts.stage(&self.impacts, restart, hits);
            record.report.dropped_impacts = self.staged_impacts.dropped;
        }
        if self.work == Work::Step {
            let used =
                self.staged_impacts
                    .release(&mut settings, time.tick, seconds as f32, tick_seconds);
            active_contact = self.contact.is_some()
                && (used > 0
                    || page.0 == time.tick && page.1.iter().any(|b| b.hull.drag_power > 0.0));
            if active_contact && let Some(f) = &mut self.recorded {
                f.spray_until = seconds + 1.1;
            }
        }
        self.contact_work = if active_contact {
            ContactWork::EmitAndDraw
        } else if self.contact.is_some()
            && self
                .recorded
                .or(self.committed)
                .is_some_and(|f| f.spray_until >= seconds)
        {
            ContactWork::Draw
        } else {
            ContactWork::Idle
        };
        queue.write_buffer(&self.settings, 0, bytemuck::bytes_of(&settings));
        reset && !time.capture
    }

    pub(crate) fn pending(&self) -> bool {
        self.work != Work::Idle
    }

    pub(crate) fn has_spray(&self) -> bool {
        self.shore_spray || self.emit_spray.is_some()
    }

    /// Spray records follow the two stock banks. When that tail changes size,
    /// carry only the persistent banks and their world-space window metadata.
    pub(crate) fn inherit_stocks(&mut self, previous: Self) {
        self.committed = previous.committed;
        self.impacts = previous.impacts;
        self.stock_source = Some(previous.stock_source.unwrap_or(previous.stocks));
    }

    pub(crate) fn encode(&self, pass: &mut wgpu::ComputePass<'_>) {
        let groups = self.recorded.expect("foam step recorded").side.div_ceil(8);
        pass.set_bind_group(0, &self.group, &[]);
        let [prepare, step, held, resample] = &self.pipelines;
        if self.work == Work::Resample {
            pass.set_pipeline(resample);
            pass.dispatch_workgroups(groups, groups, 2);
            return;
        }
        if let Some(pipeline) = &self.prepare_shore_births {
            pass.set_pipeline(pipeline);
            pass.dispatch_workgroups(groups, groups, 2);
        }
        for pipeline in [prepare, step] {
            pass.set_pipeline(pipeline);
            pass.dispatch_workgroups(groups, groups, 2);
        }
        pass.set_pipeline(held);
        pass.dispatch_workgroups(1, 1, 1);
        if let Some(pipeline) = self
            .contact
            .as_ref()
            .filter(|_| self.contact_work == ContactWork::EmitAndDraw)
        {
            pass.set_pipeline(pipeline);
            pass.dispatch_workgroups(Self::contact_count() / FAN_COUNT, 1, 1);
        }
        if let Some(pipeline) = self.emit_spray.as_ref()
            && self.whitewater.wind[0].hypot(self.whitewater.wind[1]) > 12.0
        {
            pass.set_pipeline(pipeline);
            pass.dispatch_workgroups(SPRAY_SIDE.div_ceil(8), SPRAY_SIDE.div_ceil(8), 1);
        }
    }

    pub(crate) fn submit(&mut self) -> Option<Report> {
        self.stock_source = None;
        if let Some(frame) = self.recorded.take() {
            self.committed = Some(frame);
            std::mem::swap(&mut self.impacts, &mut self.staged_impacts);
        }
        self.committed.map(|frame| frame.report)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "diagnostics use the same f32 plane placement as the shader"
    )]
    pub(crate) fn witness(&self) -> Option<Witness> {
        self.committed.map(|frame| Witness {
            buffer: self.stocks.clone(),
            parcels: self.scratch.clone(),
            side: SIDE,
            active_side: frame.side,
            spacing: SPACING,
            origins: frame.endpoints.map(|end| {
                std::array::from_fn(|level| {
                    end.origins[level].map(|cell| cell as f32 * SPACING[level])
                })
            }),
            banks: frame.endpoints.map(|end| end.bank as usize),
            report: frame.report,
        })
    }
}

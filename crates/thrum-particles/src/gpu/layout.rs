//! The same declarations determine both pipeline preparation and the CPU
//! binding checks. The lighting dispatch needs no depth or feedback image.
use thrum_render::{
    binding::{self, StageBindings},
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, EffectAccess, EffectCadence,
        EffectGraph,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};
use wgpu::{BindGroupLayoutEntry as Entry, ShaderStages as Stage};

pub(super) const LIT_BYTES: u64 = 48;
pub(super) const PLACE: [Entry; 4] = [
    binding::uniform(0, Stage::COMPUTE, 16),
    binding::storage(1, Stage::COMPUTE, true, 80),
    binding::storage(2, Stage::COMPUTE, true, 96),
    binding::storage(3, Stage::COMPUTE, false, LIT_BYTES),
];
pub(super) const DRAW: [Entry; 1] = [binding::storage(0, Stage::VERTEX, true, LIT_BYTES)];

pub(super) fn graph(slots: u32) -> EffectGraph {
    if slots == 0 {
        return EffectGraph::default();
    }
    let bytes = u64::from(slots) * LIT_BYTES;
    let placed = |kind| EffectAccess {
        resource: 0,
        range: 0..bytes,
        kind,
        view: None,
        history: None,
    };
    let pass = |name: &str, kind, access, depth| AfterOpaquePass {
        name: name.into(),
        kind,
        cadence: EffectCadence::Skippable,
        accesses: vec![placed(access)],
        depth,
        write_depth: false,
        refraction: false,
        images: AfterOpaqueImages::None,
    };
    EffectGraph {
        resources: vec![(
            ResourceDescriptor::Buffer {
                bytes,
                usage: wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::Persistent {
                owner: 0,
                epoch: 0,
                initialized: true,
            },
        )],
        late_sun_visibility: true,
        after_opaque: vec![
            pass(
                "particle flight and light",
                AfterOpaqueKind::ComputeSun,
                AccessKind::StorageWrite,
                false,
            ),
            pass(
                "particle coverage",
                AfterOpaqueKind::Render,
                AccessKind::StorageRead,
                true,
            ),
        ],
        ..EffectGraph::default()
    }
}

pub(super) fn fits(
    limits: &wgpu::Limits,
    graph: &EffectGraph,
    compute: &[Entry],
    view: &[Entry],
    environment: &[Entry],
) -> bool {
    limits.max_bind_groups >= 4
        && StageBindings::fit_every_stage(
            &[
                compute,
                &graph.after_opaque[0].input_entries(),
                environment,
                &PLACE,
            ],
            limits,
        )
        && StageBindings::fit_every_stage(
            &[view, &graph.after_opaque[1].input_entries(), &DRAW],
            limits,
        )
}

pub(super) fn place_shader(environment: &str, visibility: &str, clouds: bool) -> String {
    let light = environment.replace("@group(0)", "@group(2)");
    let cloud = if clouds {
        ""
    } else {
        "fn cloud_factor(_point:vec3f)->f32 {return 1.0;}"
    };
    format!(
        "{light}\n{}\n{visibility}\n{cloud}\n{}",
        include_str!("common.wgsl"),
        include_str!("place.wgsl")
    )
}
pub(super) const DRAW_SHADER: &str =
    concat!(include_str!("common.wgsl"), "\n", include_str!("draw.wgsl"));

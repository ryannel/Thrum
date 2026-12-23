//! A late dispatch may need the main view's Sun maps even on dry land.
//! Keep the visibility change local to this pipeline and its matching group.
use std::sync::OnceLock;

use super::scene_source::{MappedSunFilter, select_mapped_sun};
use crate::{
    contribution::{AfterOpaqueKind, EffectGraph, SceneSurface},
    runtime::{DeviceSite, PipelineInput},
    shaders::wgsl,
};
use wgpu::{BindGroupLayoutEntry as Entry, ShaderStages as Stages};

pub(crate) struct SunView {
    filter: MappedSunFilter,
    variant: OnceLock<Variant>,
}

struct Variant {
    layout: PipelineInput<wgpu::BindGroupLayout>,
    entries: Vec<Entry>,
}

pub(crate) fn requested(graph: &EffectGraph) -> bool {
    graph
        .after_opaque
        .iter()
        .any(|pass| pass.kind == AfterOpaqueKind::ComputeSun)
}

pub(super) fn view_for_pass<'a, T>(
    kind: AfterOpaqueKind,
    ordinary: &'a T,
    variant: Option<&'a T>,
) -> &'a T {
    match (kind, variant) {
        (AfterOpaqueKind::ComputeSun, Some(sun)) => sun,
        _ => ordinary,
    }
}

fn needs_variant(entries: &[Entry]) -> bool {
    entries
        .iter()
        .any(|e| e.binding == 2 && !e.visibility.contains(Stages::COMPUTE))
}

fn compute_entries(entries: &[Entry]) -> Vec<Entry> {
    let mut result = entries.to_vec();
    for entry in &mut result {
        if matches!(entry.binding, 2 | 3 | super::shadow::FILTER_SAMPLER_BINDING) {
            entry.visibility |= Stages::COMPUTE;
        }
    }
    result
}

impl SunView {
    pub(super) fn new(filter: MappedSunFilter) -> Self {
        Self {
            filter,
            variant: OnceLock::new(),
        }
    }

    fn variant(&self, device: &DeviceSite, original: &[Entry]) -> Option<&Variant> {
        needs_variant(original).then(|| {
            self.variant.get_or_init(|| {
                let entries = compute_entries(original);
                let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("main view with Sun visibility in late compute"),
                    entries: &entries,
                });
                Variant { layout, entries }
            })
        })
    }

    // A prepared candidate can be discarded. Only the graph for the target
    // being built decides whether its extra group is needed.
    pub(super) fn for_target(
        &self,
        scene: &super::PreparedSynthetic,
    ) -> Option<wgpu::BindGroupLayout> {
        if !requested(scene.effect_graph()) {
            return None;
        }
        self.variant(scene.capabilities.device(), &scene.view_entries)
            .map(|v| (*v.layout).clone())
    }
}

impl SceneSurface<'_> {
    /// Group 0 and its exact entries for [`AfterOpaqueKind::ComputeSun`].
    /// The ordinary view already suffices with a Sun-path provider or no shadows.
    #[must_use]
    pub fn compute_sun_view(&self) -> (&wgpu::BindGroupLayout, &[Entry]) {
        if let Some(v) = self.compute_sun.variant(self.device, self.view_entries) {
            (&v.layout, &v.entries)
        } else {
            (self.view_layout, self.view_entries)
        }
    }

    /// Main-view mapped Sun at a horizontal receiver through a world point.
    /// Compose with `view.camera_xyz_time` and the lent environment products.
    /// The view has no ray-query or water dependency.
    #[must_use]
    pub fn compute_sun_visibility_shader(&self) -> String {
        point_source(self.shadow.is_some().then_some(self.compute_sun.filter))
    }
}

// Select the actual forward code before attaching the derivative-free
// receiver. Do not select the water-plane filter or a traced surface entry.
fn point_source(filter: Option<MappedSunFilter>) -> String {
    let Some(filter) = filter else {
        return "fn point_sun_visibility(_point: vec3<f32>) -> f32 { return 1.0; }\n".into();
    };
    let forward = wgsl!(@bytes "synthetic.wgsl");
    let section = |start: &str, end: &str| {
        let start = forward.find(start).expect("mapped Sun start");
        &forward[start..start + forward[start..].find(end).expect("mapped Sun end")]
    };
    let bindings = section("@group(0) @binding(2)", "struct MaterialRecord");
    let body = section("struct ShadowReceiver", "fn sun_visibility(");
    let horizon = section("const LOW_SUN_SINE:", "fn ambient_source(");
    let filter = select_mapped_sun(format!("{body}{horizon}"), filter)
        .replace(
            "light.direction_to_light.xyz",
            "environment_sun_direction()",
        )
        .replace(
            "light.direction_to_light.y",
            "environment_sun_direction().y",
        );
    let records = concat!(
        include_str!(concat!(env!("OUT_DIR"), "/scene_shadows.wgsl")),
        wgsl!("records/shadow_cascades.wgsl"),
    );
    format!(
        "{records}\n{bindings}\n{filter}\n
fn point_sun_visibility(point: vec3<f32>) -> f32 {{
    let receiver = ShadowReceiver(point, vec3(1.0, 0.0, 0.0),
        vec3(0.0, 0.0, 1.0), vec3(0.0, 1.0, 0.0));
    return mapped_sun_visibility(view.camera_xyz_time.xyz, receiver);
}}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::super::{CullMode, forward};
    use super::*;
    use wgpu::naga;

    #[test]
    fn only_a_requesting_dispatch_can_change_the_bound_view() {
        for provider in [false, true] {
            for shadows in [false, true] {
                for meshes in [false, true] {
                    let stages = if provider {
                        Stages::COMPUTE | Stages::FRAGMENT
                    } else {
                        Stages::FRAGMENT
                    };
                    let entries = forward::view_entries(
                        meshes,
                        CullMode::Frustum,
                        shadows.then_some(stages),
                        true,
                    );
                    let variant = needs_variant(&entries).then(|| compute_entries(&entries));
                    assert_eq!(variant.is_some(), shadows && !provider);
                    let ordinary =
                        view_for_pass(AfterOpaqueKind::Compute, &entries, variant.as_ref());
                    let request =
                        view_for_pass(AfterOpaqueKind::ComputeSun, &entries, variant.as_ref());
                    assert!(std::ptr::eq(ordinary.as_slice(), entries.as_slice()));
                    assert_eq!(request.len(), entries.len());
                    let mut visible = Vec::new();
                    for (&a, &b) in ordinary.iter().zip(request) {
                        let mut expected = a;
                        if matches!(a.binding, 2 | 3 | 8) {
                            assert_eq!(a.visibility, stages);
                            expected.visibility |= Stages::COMPUTE;
                            visible.push(a.binding);
                        }
                        assert_eq!(b, expected);
                    }
                    assert_eq!(visible, if shadows { vec![2, 3, 8] } else { vec![] });
                }
            }
        }
    }

    #[test]
    fn point_uses_the_selected_forward_filter_and_only_the_lent_bindings() {
        for backend in [wgpu::Backend::Metal, wgpu::Backend::BrowserWebGpu] {
            for enabled in [false, true] {
                let filter = MappedSunFilter::for_main_view(backend, enabled);
                let operation = point_source(enabled.then_some(filter));
                let scalar = backend == wgpu::Backend::BrowserWebGpu;
                assert_eq!(operation.contains("textureGather("), enabled && !scalar);
                assert_eq!(operation.contains("terrain_shadow_aperture()"), enabled);
                let source = format!(
                    "{}\n
                    @group(0) @binding(0) var<uniform> view: ViewRecord;
                    fn environment_sun_direction() -> vec3<f32> {{ return vec3(0.0,1.0,0.0); }}
                    {operation}
                    @group(3) @binding(0) var<storage,read_write> sample: array<f32>;
                    @compute @workgroup_size(1)
                    fn main() {{ sample[0] = point_sun_visibility(vec3(0.0)); }}",
                    wgsl!(@file "records/view.wgsl")
                );
                let module = naga::front::wgsl::parse_str(&source)
                    .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
                let info = naga::valid::Validator::new(
                    naga::valid::ValidationFlags::all(),
                    naga::valid::Capabilities::empty(),
                )
                .validate(&module)
                .expect("valid Portable compute shader");
                let mut reads = Vec::new();
                for (id, var) in module.global_variables.iter() {
                    if let Some(b) = var.binding.as_ref()
                        && b.group == 0
                        && !info.get_entry_point(0)[id].is_empty()
                    {
                        reads.push(b.binding);
                    }
                }
                reads.sort_unstable();
                let expected = if !enabled {
                    vec![]
                } else if scalar {
                    vec![0, 2, 3]
                } else {
                    vec![0, 2, 3, 8]
                };
                assert_eq!(reads, expected);
            }
        }
    }
}

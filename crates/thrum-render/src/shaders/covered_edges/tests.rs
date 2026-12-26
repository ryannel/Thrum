use wgpu::naga::{
    Binding, BuiltIn, Module, ShaderStage, TypeInner,
    front::wgsl::parse_str,
    valid::{Capabilities, ValidationFlags, Validator},
};

use super::without_masks;

/// A quad whose corners lie at depths of their own, so that every pixel has other slopes.
const QUAD: &str = "
struct Corner { @builtin(position) clip: vec4<f32>, @location(0) place: vec3<f32> }
@vertex fn corner(@builtin(vertex_index) index: u32) -> Corner {
    var near = array<f32, 4>(1.0, 2.3, 0.6, 1.7);
    let at = vec2(f32(index & 1u), f32(index >> 1u));
    return Corner(vec4(at * 2.0 - 1.0, 0.5, 1.0), vec3(at * 6.0 * near[index], near[index]));
}
fn slopes(corner: Corner) -> vec4<f32> {
    let at = corner.place.xy / corner.place.z;
    return fract(41.0 * vec4(dpdx(at), dpdy(at)));
}";
const COVERED: &str = "
struct Output { @location(0) colour: vec4<f32>, @builtin(sample_mask) coverage: u32 }
@fragment fn shade(corner: Corner) -> Output {
    if corner.place.z < 0.0 { return Output(vec4(1.0), 0xffffffffu); }
    return Output(slopes(corner), 0xffffffffu);
}";
const PLAIN: &str =
    "@fragment fn shade(corner: Corner) -> @location(0) vec4<f32> { return slopes(corner); }";

fn builtins(module: &Module) -> (Vec<BuiltIn>, Vec<BuiltIn>) {
    let entry = module
        .entry_points
        .iter()
        .find(|entry| entry.stage == ShaderStage::Fragment)
        .expect("a fragment entry");
    let builtin = |binding: &Option<Binding>| match binding {
        Some(Binding::BuiltIn(builtin)) => Some(*builtin),
        _ => None,
    };
    let given = &entry.function.arguments;
    let result = entry.function.result.as_ref().expect("a result");
    let TypeInner::Struct { members, .. } = &module.types[result.ty].inner else {
        panic!("a structure");
    };
    (
        given.iter().filter_map(|a| builtin(&a.binding)).collect(),
        members.iter().filter_map(|m| builtin(&m.binding)).collect(),
    )
}

#[test]
fn a_mask_becomes_a_read_of_the_barycentric_coordinates() {
    let mut module = parse_str(&format!("{QUAD}{COVERED}")).expect("a shader");
    assert!(without_masks(&mut module), "an entry with a mask");
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .expect("a valid shader");
    let (given, written) = builtins(&module);
    assert_eq!(given, [BuiltIn::Barycentric { perspective: true }]);
    assert_eq!(written, []);
}

#[test]
fn a_shader_without_a_mask_stays_as_it_was_written() {
    let mut module = parse_str(&format!("{QUAD}{PLAIN}")).expect("a shader");
    assert!(!without_masks(&mut module));
}

#[cfg(target_os = "macos")]
fn draw(
    site: &crate::runtime::DeviceSite,
    queue: &wgpu::Queue,
    source: String,
    draws: &[std::ops::Range<u32>],
) -> Vec<u8> {
    use thrum_test_support::target::{self, Depth};
    let shader = site.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("covered edges"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = site.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("covered edges"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("corner"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("shade"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(target::FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let target = target::new(site, Depth::Without);
    let mut encoder = site.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("covered edges"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.colour.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        for corners in draws {
            pass.draw(corners.clone(), 0..1);
        }
    }
    queue.submit([encoder.finish()]);
    target.read(site, queue)
}

thrum_test_support::macos_gpu_test! {
    /// Two triangles of one draw may be merged and those of two draws never are, so this finds the
    /// fault on every run, where a scene shows it only on a busy chip.
    fn a_quad_in_one_draw_equals_it_in_two_at_every_pixel() {
        use crate::capabilities::DeviceProfile;
        let Some(opened) = crate::test_device::open(
            "a_quad_in_one_draw_equals_it_in_two_at_every_pixel",
            Some(wgpu::Backend::Metal),
            DeviceProfile::Native,
            &crate::capabilities::DeviceRestriction::default(),
        ) else {
            return;
        };
        let site = opened.capabilities.device();
        assert!(site.features().contains(wgpu::Features::SHADER_BARYCENTRICS));
        let differing = |entry: &str| {
            let [one, two] = [std::slice::from_ref(&(0..4)), &[0..3, 1..4]]
                .map(|draws| draw(site, &opened.queue, format!("{QUAD}{entry}"), draws));
            one.chunks(4).zip(two.chunks(4)).filter(|(one, two)| one != two).count()
        };
        assert_eq!(differing(COVERED), 0);
        assert!(differing(PLAIN) > 0, "Metal merges no triangles here, so nothing was tested");
    }
}

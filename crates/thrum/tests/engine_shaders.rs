//! The engine shaders that a development build reloads, on a device without a GPU: it checks
//! shaders and pipelines as any other does, and runs nothing.

use std::path::Path;

use thrum_render::{
    live_shaders::{
        ReloadError, install, recording, reload, report, retire, take_remake, watch_checkout,
    },
    runtime::{ComputePipeline, DeviceSite},
};

/// The value the program writes, joined from a file and a line of its own.
const VALUE: &str = "fn value() -> u32 {\n    return 1u;\n}\n";
const MAIN: &str = "@group(0) @binding(0) var<storage, read_write> out: array<u32, 1>;
@compute @workgroup_size(1) fn main() { out[0] = value(); }\n";

struct Program {
    site: DeviceSite,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
}

impl Program {
    fn pipeline(&self, label: &str) -> ComputePipeline {
        self.pipeline_with(label, true)
    }

    fn pipeline_with(&self, label: &str, explicit: bool) -> ComputePipeline {
        let layout = self
            .site
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&self.layout)],
                immediate_size: 0,
            });
        let module = self
            .site
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("value shader"),
                source: wgpu::ShaderSource::Wgsl(format!("{VALUE}{MAIN}").into()),
            });
        self.site.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: explicit.then_some(&layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// What a frame records with this pipeline.
    fn draw(&self, pipeline: &ComputePipeline) -> wgpu::ComputePipeline {
        let mut encoder = self
            .site
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor::default())
            .set_pipeline(pipeline);
        self.queue.submit([encoder.finish()]);
        wgpu::ComputePipeline::clone(pipeline)
    }
}

/// Save `text`, moving the time on so that a fast disk cannot hide the change.
fn save(path: &Path, text: &str) {
    let before = std::fs::metadata(path)
        .and_then(|data| data.modified())
        .expect("time of the last save");
    std::fs::write(path, text).expect("save");
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(before + std::time::Duration::from_secs(1)))
        .expect("time of this save");
}

#[test]
fn a_save_is_installed_at_a_frame_and_a_refused_one_keeps_the_last_good_shader() {
    let checkout = thrum_test_support::Scratch::new("live-shaders");
    let file = checkout.join("crates/sea/src/value.wgsl");
    std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
    std::fs::write(&file, VALUE).expect("shader");
    let own = checkout.join("examples/scene/material.wgsl");
    std::fs::create_dir_all(own.parent().expect("folder")).expect("folder");
    std::fs::write(&own, "").expect("hook");
    assert_eq!(
        watch_checkout(checkout.as_ref(), &[own]),
        std::slice::from_ref(&file)
    );
    let (device, queue) = thrum_test_support::device_without_gpu();
    let site = DeviceSite::untracked(device);
    let layout = wgpu::Device::create_bind_group_layout(
        &site,
        &wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        },
    );
    let program = Program {
        site,
        queue,
        layout,
    };
    let every_frame = program.pipeline("every frame");
    let built = program.draw(&every_frame);
    assert!(reload().is_none(), "nothing was saved");

    save(&file, &VALUE.replace("1u", "2u"));
    let reloaded = reload().expect("a save").expect("a good save");
    assert_eq!((reloaded.shaders, reloaded.pipelines), (1, 1));
    assert_eq!(reloaded.files, ["crates/sea/src/value.wgsl"]);
    assert!(reloaded.remake.is_empty() && !take_remake());
    assert_eq!(
        program.draw(&every_frame),
        built,
        "the frame has not started"
    );
    assert!(install());
    let good = program.draw(&every_frame);
    assert_ne!(good, built);
    assert!(!install());

    // The compiler's complaint is led back to the file, whose line 3 is line 3 of no other text.
    save(
        &file,
        "// Two.\nfn value() -> u32 {\n    return missing;\n}\n",
    );
    let error = reload().expect("a save").expect_err("a bad save");
    assert_eq!(
        error.place().map(|(file, line, _)| (file, line)),
        Some(("crates/sea/src/value.wgsl", 3)),
        "{error}"
    );
    assert!(matches!(error, ReloadError::Shader { .. }), "{error}");
    assert_eq!(
        reload().expect("still wrong").expect_err("still wrong"),
        error
    );
    assert!(!install());
    assert_eq!(program.draw(&every_frame), good);
    // A shader made meanwhile takes the last good text, or this would panic.
    let later = program.pipeline("later");
    let later_built = program.draw(&later);

    // Bindings that the program does not offer are refused by the pipeline.
    let bound = "@group(1) @binding(0) var<uniform> more: vec4<u32>;\n";
    save(&file, &format!("{bound}{}", VALUE.replace("1u", "more.x")));
    let error = reload().expect("a save").expect_err("an unknown binding");
    assert!(matches!(error, ReloadError::Pipeline { .. }), "{error}");
    assert_eq!(program.draw(&every_frame), good);

    save(&file, &VALUE.replace("1u", "3u"));
    reload().expect("a save").expect("a good save");
    assert!(reload().is_none(), "the error is cleared");
    let told = report().expect("not yet told").expect("a good save");
    assert_eq!(told.pipelines, 2);
    assert!(report().is_none(), "it was told");
    assert!(install());
    assert_ne!(program.draw(&every_frame), good);
    assert_ne!(program.draw(&later), later_built);

    // One of them stops, as a pass does whose table was made for good.
    for _ in 0..20 {
        recording();
        program.draw(&every_frame);
    }
    // The other takes its layout from its shader, so its bind groups fit no new version.
    let own_layout = program.pipeline_with("own layout", false);
    save(&file, VALUE);
    let reloaded = reload().expect("a save").expect("a good save");
    assert_eq!(reloaded.remake, ["later", "own layout"]);
    assert!(take_remake() && !take_remake());
    assert!(!install(), "the replacement device takes the save");
    drop(own_layout);
    // The replacement device leaves nothing to reload on the old one.
    retire(&program.site);
    assert!(!install());
    save(&file, &VALUE.replace("1u", "4u"));
    let reloaded = reload().expect("a save").expect("a good save");
    assert_eq!((reloaded.shaders, reloaded.pipelines), (0, 0));
}

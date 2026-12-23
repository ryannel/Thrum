use std::path::Path;

use super::{
    ReloadError, install, parse_edits, recording, reload, report, take_remake, watch_checkout,
};
use crate::runtime::{ComputePipeline, DeviceSite};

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

    fn run(&self, pipeline: &ComputePipeline) -> u32 {
        let buffer = |usage| {
            self.site.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 4,
                usage,
                mapped_at_creation: false,
            })
        };
        let out = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let group = self.site.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: out.as_entire_binding(),
            }],
        });
        let mut encoder = self
            .site
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&out, 0, &read, 0, 4);
        self.queue.submit([encoder.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        self.site
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let bytes = read.slice(..).get_mapped_range().expect("mapped").to_vec();
        u32::from_le_bytes(bytes.try_into().expect("one word"))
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
fn a_save_is_installed_at_a_frame_and_a_refused_one_keeps_the_picture() {
    let Some(opened) = crate::test_device::open(
        "a_save_is_installed_at_a_frame_and_a_refused_one_keeps_the_picture",
        None,
        crate::capabilities::DeviceProfile::Portable,
        &crate::capabilities::DeviceRestriction::default(),
    ) else {
        return;
    };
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
    let site = opened.capabilities.site().clone();
    let layout = site
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
        })
        .into_raw();
    let program = Program {
        site,
        queue: opened.queue,
        layout,
    };
    let every_frame = program.pipeline("every frame");
    assert_eq!(program.run(&every_frame), 1);
    assert!(reload().is_none(), "nothing was saved");

    save(&file, &VALUE.replace("1u", "2u"));
    let reloaded = reload().expect("a save").expect("a good save");
    assert_eq!((reloaded.shaders, reloaded.pipelines), (1, 1));
    assert_eq!(reloaded.files, ["crates/sea/src/value.wgsl"]);
    assert!(reloaded.remake.is_empty() && !take_remake());
    assert_eq!(program.run(&every_frame), 1, "the frame has not started");
    assert!(install());
    assert_eq!(program.run(&every_frame), 2);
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
    assert_eq!(program.run(&every_frame), 2);
    // A shader made meanwhile takes the last good text.
    let later = program.pipeline("later");
    assert_eq!(program.run(&later), 2);

    // Bindings that the program does not offer are refused by the pipeline.
    let bound = "@group(1) @binding(0) var<uniform> more: vec4<u32>;\n";
    save(&file, &format!("{bound}{}", VALUE.replace("1u", "more.x")));
    let error = reload().expect("a save").expect_err("an unknown binding");
    assert!(matches!(error, ReloadError::Pipeline { .. }), "{error}");
    assert_eq!(program.run(&every_frame), 2);

    save(&file, &VALUE.replace("1u", "3u"));
    reload().expect("a save").expect("a good save");
    assert!(reload().is_none(), "the error is cleared");
    let told = report().expect("not yet told").expect("a good save");
    assert_eq!(told.pipelines, 2);
    assert!(report().is_none(), "it was told");
    assert!(install());
    assert_eq!((program.run(&every_frame), program.run(&later)), (3, 3));

    // One of them stops, as a pass does whose table was made for good.
    for _ in 0..20 {
        recording();
        program.run(&every_frame);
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
    super::retire(&program.site);
    assert!(!install());
    save(&file, &VALUE.replace("1u", "4u"));
    let reloaded = reload().expect("a save").expect("a good save");
    assert_eq!((reloaded.shaders, reloaded.pipelines), (0, 0));
}

#[test]
fn trial_edits_are_pairs_of_text() {
    let edits = parse_edits("a\n\0b\0c\0");
    let pairs: Vec<_> = edits
        .iter()
        .map(|edit| (edit.find.as_str(), edit.put.as_str()))
        .collect();
    assert_eq!(pairs, [("a\n", "b"), ("c", "")]);
}

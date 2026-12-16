//! A cloud-lit water draw can be short of uniform bindings on WebGPU.
//! Keep the same bytes and products. Only the render layout changes.
use wgpu::{BindGroupLayoutEntry, BindingType, BufferBindingType, ShaderStages};

const RECORDS: [(u32, &str); 3] = [(0, "water"), (6, "map"), (14, "optics")];

pub(super) fn draw_layout(entries: &mut [BindGroupLayoutEntry]) {
    let lens = super::cut_gpu::Buffers::render_bindings().map(|e| e.binding);
    for entry in entries {
        if lens.contains(&entry.binding) {
            entry.visibility = ShaderStages::COMPUTE;
        }
        if RECORDS.iter().any(|&(binding, _)| entry.binding == binding)
            && let BindingType::Buffer { ty, .. } = &mut entry.ty
        {
            *ty = BufferBindingType::Storage { read_only: true };
        }
    }
}

pub(super) fn draw_shader(mut source: String, entries: &[BindGroupLayoutEntry]) -> String {
    for (binding, name) in RECORDS {
        if entries.iter().any(|e| {
            e.binding == binding
                && matches!(
                    e.ty,
                    BindingType::Buffer {
                        ty: BufferBindingType::Storage { .. },
                        ..
                    }
                )
        }) {
            source = source.replace(
                &format!("var<uniform> {name}:"),
                &format!("var<storage, read> {name}:"),
            );
        }
    }
    source
}

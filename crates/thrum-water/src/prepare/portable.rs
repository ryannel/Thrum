//! A cloud-lit water draw can be short of uniform bindings on WebGPU.
//! Keep the same bytes and products. Only the render layout changes.
use thrum_render::binding::StageBindings;
use wgpu::{BindGroupLayoutEntry, BindingType, BufferBindingType, ShaderStages};

const RECORDS: [(u32, &str); 5] = [
    (0, "water"),
    (6, "map"),
    (14, "optics"),
    (8, "wake_settings"),
    (10, "foam_settings"),
];

/// Keep the same subset when borrowing a new pattern or rebuilding a
/// mirror. Standing film itself reads no wave history or lens mesh.
pub(super) fn film_uses(binding: u32, shore: bool) -> bool {
    matches!(binding, 1 | 14 | 20 | 21)
        || (super::optics::mirror::FIRST_BINDING..super::river_work::BINDING).contains(&binding)
        || (shore && matches!(binding, 0 | 3 | 5..=10 | 12 | 13 | 18))
}

/// Fit the final field beside the actual view, environment and pass inputs.
/// Save the original records for lens compute only when drawing needs a
/// different layout. This decision is independent of the reflection method.
pub(super) fn fit_receiver(
    entries: &mut Vec<BindGroupLayoutEntry>,
    [view, environment, inputs]: [&[BindGroupLayoutEntry]; 3],
    limits: &wgpu::Limits,
    can_repack: bool,
    fallback_only: bool,
) -> Result<Option<Vec<BindGroupLayoutEntry>>, String> {
    let fits = |field: &[BindGroupLayoutEntry]| {
        StageBindings::fit_every_stage(&[view, environment, inputs, field], limits)
    };
    if fits(entries) {
        return Ok(None);
    }
    if can_repack {
        if fallback_only {
            entries.retain(|entry| entry.binding != 12);
        }
        let lens = entries.clone();
        draw_layout(entries, fits);
        if fits(entries) {
            return Ok(Some(lens));
        }
    }
    Err("water surface exceeds the device's binding budget".into())
}

fn draw_layout(
    entries: &mut [BindGroupLayoutEntry],
    fits: impl Fn(&[BindGroupLayoutEntry]) -> bool,
) {
    let lens = super::cut_gpu::Buffers::render_bindings().map(|e| e.binding);
    for entry in entries.iter_mut() {
        if lens.contains(&entry.binding) {
            entry.visibility = ShaderStages::COMPUTE;
        }
    }
    // Move one uniform at a time. The cloud products can use two extra
    // storage slots over a valley, while a clear sky needs neither.
    for (binding, _) in RECORDS {
        if fits(entries) {
            break;
        }
        if let Some(entry) = entries.iter_mut().find(|e| e.binding == binding)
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

#[cfg(test)]
mod tests;

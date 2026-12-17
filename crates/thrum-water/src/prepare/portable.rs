//! A cloud-lit water draw can be short of uniform bindings on WebGPU.
//! Keep the same bytes and products. Only the render layout changes.
use thrum_render::binding::StageBindings;
use wgpu::{BindGroupLayoutEntry, BindingType, BufferBindingType, ShaderStages};

const RECORDS: [(u32, &str); 3] = [(0, "water"), (6, "map"), (14, "optics")];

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
mod tests {
    use super::{
        BindGroupLayoutEntry, RECORDS, ShaderStages, StageBindings, draw_shader, fit_receiver,
    };
    use thrum_render::binding;

    #[test]
    fn cloud_lit_shore_fits_the_fragment_budget_even_without_a_mirror() {
        let limits = wgpu::Limits {
            max_uniform_buffers_per_shader_stage: 12,
            max_storage_buffers_per_shader_stage: 8,
            ..Default::default()
        };
        let fragment = ShaderStages::FRAGMENT;
        // The small receiver has twelve uniforms in the other groups
        // and three in its draw. The lens holds the last three storage slots.
        let view = [
            binding::uniform(0, fragment, 0),
            binding::uniform(1, fragment, 0),
        ];
        let environment: [_; 10] =
            std::array::from_fn(|i| binding::uniform(u32::try_from(i).unwrap(), fragment, 0));
        let mut field = RECORDS
            .map(|(i, _)| binding::uniform(i, fragment, 0))
            .to_vec();
        field.extend(super::super::cut_gpu::Buffers::render_bindings());
        field.extend((30..35).map(|i| binding::storage(i, fragment, true, 0)));
        let original = field.clone();
        let groups: [&[BindGroupLayoutEntry]; 3] = [&view, &environment, &[]];
        let count = |entries: &[BindGroupLayoutEntry]| {
            StageBindings::count(groups.into_iter().chain([entries]), fragment)
        };
        assert_eq!(count(&field).uniform_buffers, 15);
        assert!(fit_receiver(&mut field, groups, &limits, false, false).is_err());
        let lens = fit_receiver(&mut field, groups, &limits, true, false)
            .unwrap()
            .unwrap();
        assert_eq!(lens, original);
        assert_eq!(count(&field).uniform_buffers, 12);
        assert_eq!(count(&field).storage_buffers, 8);
        assert!(count(&field).fits(&limits));
        let shader = draw_shader(
            "var<uniform> water: W; var<uniform> map: M; var<uniform> optics: O;".into(),
            &field,
        );
        assert_eq!(shader.matches("var<storage, read>").count(), 3);
        let ample = wgpu::Limits {
            max_uniform_buffers_per_shader_stage: 15,
            ..limits
        };
        let mut wide = original.clone();
        assert!(
            fit_receiver(&mut wide, groups, &ample, true, false)
                .unwrap()
                .is_none()
        );
        assert_eq!(wide, original);
    }
}

//! Inspect raw claims before a keyed collection or validation can hide a collision.
use crate::{
    light_group::tests::CLAIMS,
    shaders::{self, Shader},
};

type Claim = (&'static str, u32, &'static str);

fn unique(raw: &[Claim]) -> Result<(), String> {
    for (i, &(_, slot, owner)) in raw.iter().enumerate() {
        if let Some((_, _, first)) = raw[..i].iter().find(|claim| claim.1 == slot) {
            return Err(format!("group 1 slot {slot}: {first} and {owner}"));
        }
    }
    Ok(())
}

fn claim(name: &str, slot: u32) -> Claim {
    let &(key, _, owner) = CLAIMS
        .iter()
        .find(|c| c.0.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("unregistered group 1 resource {name}"));
    (key, slot, owner)
}

fn check(raw: &[Claim]) {
    unique(raw).unwrap_or_else(|message| panic!("{message}"));
    for c in raw {
        assert!(
            CLAIMS.contains(c),
            "group 1 claim disagrees with table: {c:?}"
        );
    }
}

#[test]
fn collision_names_both_owners() {
    let raw = [claim("chart_lighting", 30), claim("sun_path_mapping", 30)];
    assert_eq!(
        unique(&raw).unwrap_err(),
        "group 1 slot 30: ATMOSPHERE chart lighting and WATERS Sun-path mapping"
    );
}

#[test]
fn layout_and_shaders_match_table() {
    check(CLAIMS);
    // Identify layout entries by resource order, independently of their slot.
    let order = "light local_lights cluster_heads cluster_indices environment_light
        chart_lighting reflection_tags aerial_scatter aerial_transmittance sky_reflection
        sky_dfg surface_transmittance aerial_sampler sky_reflection_sampler aerial_frame
        scene_exposure cloud_optical_depth cloud_field ground_band ground_band_mapping
        sun_path_field sun_path_columns sun_path_sampler sun_path_mapping wetness_field
        scene_structure ambient_frame ambient_history soft_frame soft_values soft_samples
        lamp_shadow_quality unshadowed_lamp_references";
    let (layout, mapped) = super::light_layout_entries(super::LightFeatures {
        atmosphere: true,
        overlay: true,
        cloud: shaders::CloudVariant::GpuGround,
        sun_path: true,
        wetness: true,
        trace_lights: true,
        ambient_enabled: true,
        soft_sun: true,
        lamp_shadows: true,
    });
    assert_eq!(layout.len(), CLAIMS.len());
    assert_eq!(layout.len(), order.split_whitespace().count());
    let entries: Vec<_> = order
        .split_whitespace()
        .zip(layout)
        .map(|(name, entry)| claim(name, entry.binding))
        .collect();
    check(&entries);
    let reflect = |shader: Shader| {
        let module = wgpu::naga::front::wgsl::parse_str(&shader.source()).expect("scene WGSL");
        let raw: Vec<_> = module
            .global_variables
            .iter()
            .filter_map(|(_, var)| {
                let resource = var.binding.as_ref()?;
                (resource.group == 1).then(|| claim(var.name.as_deref().unwrap(), resource.binding))
            })
            .collect();
        check(&raw);
        raw
    };
    for variant in shaders::light_variants() {
        for shader in [Shader::Scene(variant), Shader::SecondaryScene(variant)] {
            let raw = reflect(shader);
            if variant.cloud.ground() {
                assert_eq!(raw.len(), mapped);
                for entry in &entries[..mapped] {
                    assert!(raw.contains(entry), "missing {entry:?}");
                }
            }
        }
    }
    let mut full = shaders::light_variants()[4];
    full.sun = crate::capabilities::SunShadowMethod::Traced;
    full.traced_lamps = true;
    full.soft_sun = true;
    full.occlusion = Some(crate::capabilities::AmbientOcclusionMethod::Traced);
    let raw = reflect(Shader::Scene(full));
    for entry in entries {
        assert!(raw.contains(&entry), "missing {entry:?}");
    }
}

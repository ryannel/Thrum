use wgpu::naga;

use super::{OverlayParams, SHADER, fill_layout, line_layout, solid_layout};
use crate::batch::{FillVertex, LineInstance, TileHeader};
use crate::solid::SolidVertex;

#[test]
fn the_shader_validates_with_portable_capabilities_and_has_every_entry() {
    let module = thrum_test_support::records::parse("navigation overlay", SHADER);
    // WebGPU's own capabilities: none of the native extras.
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap_or_else(|error| panic!("{}", error.emit_to_string(SHADER)));
    // The scene gives the view's aux record, its late inputs and the exposure to fragments alone,
    // and the tile grid is bound for fragments: a vertex stage that reads one fails on the device.
    let fragment_only = |binding: &naga::ResourceBinding| {
        matches!((binding.group, binding.binding), (0 | 2, 1) | (1 | 3, _))
    };
    for (index, point) in module.entry_points.iter().enumerate() {
        if point.stage != naga::ShaderStage::Vertex {
            continue;
        }
        for (handle, global) in module.global_variables.iter() {
            if global.binding.as_ref().is_some_and(fragment_only) {
                assert!(
                    info.get_entry_point(index)[handle].is_empty(),
                    "{} reads {:?}",
                    point.name,
                    global.name
                );
            }
        }
    }
    let stages = ["grid", "fill", "line", "marker", "solid"];
    let pairs = stages.map(|stage| [format!("{stage}_vertex"), format!("{stage}_fragment")]);
    let marks = ["mark_line_fragment", "mark_dot_fragment"].map(String::from);
    for entry in pairs.into_iter().flatten().chain(marks) {
        assert!(
            module.entry_points.iter().any(|point| point.name == entry),
            "{entry}"
        );
    }
}

#[test]
fn the_shader_records_match_their_rust_structs() {
    thrum_test_support::records::named(
        "navigation overlay",
        SHADER,
        &[
            thrum_test_support::record!(
                OverlayParams,
                usable,
                queued,
                absent,
                wash,
                placement,
                extent
            ),
            thrum_test_support::record!(TileHeader, origin, size, count, padding),
        ],
    );
}

#[test]
fn vertex_layouts_cover_their_records() {
    let end = |layout: &wgpu::VertexBufferLayout<'_>| {
        layout
            .attributes
            .iter()
            .map(|attribute| attribute.offset + attribute.format.size())
            .max()
            .unwrap_or(0)
    };
    assert_eq!(fill_layout().array_stride, size_of::<FillVertex>() as u64);
    assert_eq!(end(&fill_layout()), size_of::<FillVertex>() as u64);
    assert_eq!(line_layout().array_stride, size_of::<LineInstance>() as u64);
    assert_eq!(end(&line_layout()), size_of::<LineInstance>() as u64);
    assert_eq!(
        std::mem::offset_of!(LineInstance, b),
        usize::try_from(line_layout().attributes[2].offset).unwrap()
    );
    assert_eq!(solid_layout().array_stride, size_of::<SolidVertex>() as u64);
    let offsets: Vec<u64> = solid_layout()
        .attributes
        .iter()
        .map(|attribute| attribute.offset)
        .collect();
    assert_eq!(
        offsets,
        [
            std::mem::offset_of!(SolidVertex, position),
            std::mem::offset_of!(SolidVertex, colour),
            std::mem::offset_of!(SolidVertex, normal),
        ]
        .map(|offset| offset as u64)
    );
}

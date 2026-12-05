use super::*;

#[test]
fn palette_layout_matches_wgsl() {
    let source = format!("{DEFORM}\n{SHADOW}");
    let module = wgpu::naga::front::wgsl::parse_str(&source).expect("skin WGSL");
    let shape = |name| {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(name))
            .expect("type");
        let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("struct");
        };
        (
            *span as usize,
            members
                .iter()
                .map(|member| member.offset as usize)
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        shape("SkinPaletteJoint"),
        (
            size_of::<PaletteJoint>(),
            vec![
                std::mem::offset_of!(PaletteJoint, current),
                std::mem::offset_of!(PaletteJoint, previous),
            ]
        )
    );
    assert_eq!(
        shape("SkinInstance").1,
        vec![
            std::mem::offset_of!(Header, current_model),
            std::mem::offset_of!(Header, history_model),
            std::mem::offset_of!(Header, flags),
            size_of::<Header>(),
        ]
    );
}

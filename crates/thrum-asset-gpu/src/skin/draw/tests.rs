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

#[test]
fn far_args_usage_omits_indirect_on_direct_path() {
    use wgpu::BufferUsages as U;
    let direct = far::args_usage(crate::CookedDrawPath::Direct);
    assert!(direct.contains(U::STORAGE));
    assert!(!direct.contains(U::INDIRECT));
    assert!(!direct.contains(U::COPY_DST));

    let indirect = far::args_usage(crate::CookedDrawPath::Indirect);
    assert!(indirect.contains(U::STORAGE | U::COPY_DST | U::INDIRECT));
}

#[test]
fn requests_rollback_on_unsubmitted_frame_reset_on_seek_and_drop_out_of_frustum() {
    let mut requests = requests::Requests::default();

    // Tick 10: Far at 90 px, committed.
    assert_eq!(requests.select_views(10, &[(0, 90.0)]), Tier::Far);
    requests.submitted(true);

    // Tick 11: tentatively crosses to Mid (110 px), but frame is NOT submitted.
    assert_eq!(requests.select_views(11, &[(0, 110.0)]), Tier::Mid);
    requests.submitted(false);

    // Tick 11 retried at 100 px (inside Far->Mid hysteresis band): must still be Far
    // because the unsubmitted tick 11 rolled back.
    assert_eq!(requests.select_views(11, &[(0, 100.0)]), Tier::Far);
    requests.submitted(true);

    // Repeated draw on the same tick 11 at 110 px returns Mid purely without mutating
    // committed state; a second draw on tick 11 at 100 px still sees Far.
    assert_eq!(requests.select_views(11, &[(0, 110.0)]), Tier::Mid);
    assert_eq!(requests.select_views(11, &[(0, 100.0)]), Tier::Far);

    // Tick 12: crosses to Near (200 px) and commits.
    assert_eq!(requests.select_views(12, &[(0, 200.0)]), Tier::Near);
    requests.submitted(true);

    // Tick 13: leaves main frustum (empty views) -> drops back to Far.
    assert_eq!(requests.select_views(13, &[]), Tier::Far);
    requests.submitted(true);

    // Tick 14: re-enters main frustum at 150 px -> Mid, not stale Near.
    assert_eq!(requests.select_views(14, &[(0, 150.0)]), Tier::Mid);
    requests.submitted(true);

    // Backward seek to tick 5 at 100 px -> resets hysteresis, so Far (not stale Mid).
    assert_eq!(requests.select_views(5, &[(0, 100.0)]), Tier::Far);
}

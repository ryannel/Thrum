use super::*;

fn rock() -> MeshPlacement {
    MeshPlacement::new("meshes/rock", "textures/white")
}

#[test]
fn built_placements_are_rigid_and_compose_in_call_order() {
    let stone = rock()
        .rotate_degrees([0.0, 0.0, 1.0], 90.0)
        .yaw_degrees(90.0)
        .scale(2.0)
        .at([1.0, 0.0, -3.0]);
    assert_eq!(stone.check(0), Ok(()));
    let model = glam::Mat4::from_cols_array_2d(&stone.transform);
    // +X stands up, then the yaw leaves vertical vectors vertical.
    assert!(
        model
            .transform_vector3(glam::Vec3::X)
            .abs_diff_eq(glam::Vec3::new(0.0, 2.0, 0.0), 1e-5)
    );
    // North (-Z) turns to face east (+X) under a 90° clockwise yaw.
    let turned = rock().yaw_degrees(90.0);
    let north =
        glam::Mat4::from_cols_array_2d(&turned.transform).transform_vector3(glam::Vec3::NEG_Z);
    assert!(north.abs_diff_eq(glam::Vec3::X, 1e-5), "{north}");
    assert_eq!(model.w_axis.truncate(), glam::Vec3::new(1.0, 0.0, -3.0));
}

#[test]
fn non_rigid_transforms_are_refused_by_name_and_cause() {
    let mut stretched = rock();
    stretched.transform[1][1] = 3.0;
    let error = stretched.check(4).unwrap_err();
    assert_eq!(error.index, 4);
    assert_eq!(error.mesh, "meshes/rock");
    assert_eq!(error.fault, PlacementFault::Stretched([1.0, 3.0, 1.0]));

    let mut mirrored = rock();
    mirrored.transform[0][0] = -1.0;
    assert_eq!(
        mirrored.check(0).unwrap_err().fault,
        PlacementFault::Mirrored
    );
    assert_eq!(
        rock().scale(-1.0).check(0).unwrap_err().fault,
        PlacementFault::Mirrored
    );
    assert!(matches!(
        rock().scale(0.0).check(0).unwrap_err().fault,
        PlacementFault::Flattened(_)
    ));

    let mut sheared = rock();
    sheared.transform[1][0] = 0.5;
    sheared.transform[1][1] = (1.0_f32 - 0.25).sqrt();
    assert_eq!(sheared.check(0).unwrap_err().fault, PlacementFault::Sheared);

    let mut projective = rock();
    projective.transform[0][3] = 0.1;
    assert_eq!(
        projective.check(0).unwrap_err().fault,
        PlacementFault::Projective
    );
    assert_eq!(
        rock().at([f32::NAN, 0.0, 0.0]).check(0).unwrap_err().fault,
        PlacementFault::NotFinite
    );
    // A zero axis cannot name a turn; the builder refuses it where it is written (below).
}

#[test]
fn finite_transforms_too_large_to_derive_from_are_refused() {
    // Axes of 1e20 square to 1e40, past f32: in f32 the lengths, the tolerance and the
    // determinant all overflow and NaN comparisons admitted this matrix.
    let huge = rock().scale(1e20);
    let error = huge.check(2).unwrap_err();
    assert_eq!(error.index, 2);
    assert_eq!(error.mesh, "meshes/rock");
    assert_eq!(error.fault, PlacementFault::ScaleOutOfRange(1e20));

    // The largest finite values, unevenly: lengths overflow f32, and the stretch must still show.
    let mut extreme = rock();
    extreme.transform[0][0] = f32::MAX;
    extreme.transform[1][1] = f32::MAX;
    extreme.transform[2][2] = f32::MAX / 2.0;
    assert!(matches!(
        extreme.check(0).unwrap_err().fault,
        PlacementFault::Stretched(_)
    ));
    let mut extreme_shear = rock().scale(f32::MAX);
    extreme_shear.transform[1][0] = f32::MAX;
    assert!(matches!(
        extreme_shear.check(0).unwrap_err().fault,
        PlacementFault::Stretched(_) | PlacementFault::Sheared
    ));

    assert_eq!(
        rock().scale(1e-6).check(0).unwrap_err().fault,
        PlacementFault::ScaleOutOfRange(1e-6)
    );
    let far = rock().at([0.0, 0.0, -3e6]).check(1).unwrap_err();
    assert_eq!(far.fault, PlacementFault::TooFar([0.0, 0.0, -3e6]));

    // The edges of the accepted range still draw.
    for placement in [
        rock().scale(1e4).at([1e6, -1e6, 1e6]),
        rock().scale(1e-4).at([-1e6; 3]),
    ] {
        placement.check(0).unwrap();
    }
}

#[test]
fn resting_placements_put_the_lowest_vertex_at_their_height() {
    // A tapered shape: its box corner at (-1.5, -0.8) is not a vertex.
    let points = [
        glam::Vec3::new(-1.5, 0.0, 0.0),
        glam::Vec3::new(1.4, 0.0, 0.0),
        glam::Vec3::new(0.0, -0.8, 0.0),
        glam::Vec3::new(0.0, 0.9, 0.0),
        glam::Vec3::new(0.0, 0.0, 1.0),
    ];
    let lying = rock().at([2.0, 0.5, 0.0]).scale(2.0).on_ground();
    let model = placed_model(&lying, &points);
    assert!((model.w_axis.y - (0.5 + 1.6)).abs() < 1e-5);
    // Standing the mesh's X axis on end rests its -X tip (-1.5) on the ground.
    let standing = rock().rotate_degrees([0.0, 0.0, 1.0], 90.0).on_ground();
    let model = placed_model(&standing, &points);
    assert!((model.w_axis.y - 1.5).abs() < 1e-5, "{}", model.w_axis.y);
    // Tilted 45°, the lowest vertex touches the ground; a box corner would leave it raised.
    let tilted = rock().rotate_degrees([0.0, 0.0, 1.0], 45.0).on_ground();
    let model = placed_model(&tilted, &points);
    let lowest = points
        .iter()
        .map(|&point| model.transform_point3(point).y)
        .fold(f32::INFINITY, f32::min);
    assert!(lowest.abs() < 1e-5, "{lowest}");
    // Without the request, or without points, the origin stays where it was put.
    assert_eq!(
        placed_model(&rock().at([0.0, 0.5, 0.0]), &points).w_axis.y,
        0.5
    );
    assert_eq!(placed_model(&lying, &[]).w_axis.y, 0.5);
}

#[test]
fn a_turn_that_names_no_rotation_is_refused_by_name() {
    for (axis, degrees) in [
        ([0.0; 3], 90.0),
        ([f32::NAN, 1.0, 0.0], 90.0),
        ([0.0, f32::INFINITY, 0.0], 90.0),
        ([0.0, 1.0, 0.0], f32::NAN),
    ] {
        let placement = rock()
            .at([1.0, 2.0, 3.0])
            .rotate_degrees(axis, degrees)
            .scale(2.0);
        let error = placement.check(4).unwrap_err();
        assert!(matches!(error.fault, PlacementFault::NoTurn(..)), "{error}");
        assert_eq!(error.index, 4);
        assert_eq!(error.mesh, "meshes/rock");
    }
    // A bad yaw from a game's input is refused the same way, not unwound.
    let yawed = rock().yaw_degrees(f32::INFINITY);
    assert!(matches!(
        yawed.check(0).unwrap_err().fault,
        PlacementFault::NoTurn(..)
    ));
}

#[test]
fn finite_axes_turn_however_long_or_short() {
    let turned = rock().rotate_degrees([0.0, 0.0, 1.0], 90.0).transform;
    for axis in [
        [0.0, 0.0, 1e-30],
        [0.0, 0.0, 3e38],
        [0.0, 0.0, f32::from_bits(1)],
    ] {
        let placement = rock().rotate_degrees(axis, 90.0);
        assert!(placement.check(0).is_ok(), "{axis:?}");
        assert_eq!(placement.transform, turned, "{axis:?}");
    }
}

#[test]
fn detail_scale_and_strength_validate_independently() {
    let rock = || MeshPlacement::new("rock", "stone").detail_normal("strata");
    let muted = rock().detail_relief(2.0, 0.0);
    assert!(muted.check(0).is_ok());
    assert!(!muted.shades_detail(), "zero strength samples no normal");
    assert!(rock().detail_relief(4.0, 0.5).shades_detail());
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::from_bits(1)] {
        assert!(matches!(
            rock().detail_relief(bad, 1.0).check(0),
            Err(PlacementError {
                fault: PlacementFault::DetailRepeat(_),
                ..
            })
        ));
    }
    for bad in [-1.0, f32::NAN, f32::INFINITY] {
        assert!(matches!(
            rock().detail_relief(2.0, bad).check(0),
            Err(PlacementError {
                fault: PlacementFault::DetailStrength(_),
                ..
            })
        ));
    }
}

fn levels_config(
    draw_path: crate::CookedDrawPath,
    meshes: Vec<MeshPlacement>,
    lods: Vec<crate::MeshLod>,
) -> crate::CookedConfig {
    let mut config = crate::CookedConfig::new(std::path::PathBuf::from("store"), meshes);
    config.draw_path = draw_path;
    config.mesh_lods = lods;
    config
}

fn surface(levels: Vec<(usize, f32)>) -> crate::MeshLod {
    crate::MeshLod {
        levels,
        min: [-1.0; 3],
        max: [1.0; 3],
        pixel_error: 1.0,
    }
}

fn levels_fault(config: crate::CookedConfig) -> Option<PlacementFault> {
    crate::CookedAssets::new(config)
        .err()
        .map(|error| error.fault)
}

#[test]
fn single_level_lod_surfaces_validate_on_every_indexed_path_and_bad_levels_still_fail() {
    use crate::CookedDrawPath::{Auto, Direct, Indirect, MeshStages};
    let meshes = || vec![rock(), rock(), rock()];
    for path in [Auto, Indirect, Direct] {
        let single = vec![surface(vec![(0, 0.0)]), surface(vec![(1, 0.0), (2, 2.0)])];
        assert_eq!(
            levels_fault(levels_config(path, meshes(), single)),
            None,
            "{path:?}"
        );
        let bad = [
            vec![surface(Vec::new())],
            vec![surface(vec![(0, 0.5)])],
            vec![surface(vec![(0, 0.0), (1, 2.0), (2, 2.0)])],
            vec![surface(vec![(0, 0.0), (1, 3.0), (2, 2.0)])],
            vec![surface(vec![(0, 0.0), (1, f32::INFINITY)])],
            vec![surface(vec![(0, 0.0)]), surface(vec![(0, 0.0)])],
            vec![surface(vec![(0, 0.0), (0, 1.0)])],
            vec![surface(vec![(3, 0.0)])],
        ];
        for lods in bad {
            assert_eq!(
                levels_fault(levels_config(path, meshes(), lods.clone())),
                Some(PlacementFault::InvalidLevels),
                "{path:?} {lods:?}"
            );
        }
        let plants = crate::FoliageBatch {
            wind_mask: "textures/mask".into(),
            wind: [0.0; 2],
            cutout: true,
            instances: vec![crate::FoliageInstance {
                id: 1,
                root: [0.0; 3],
                scale: 1.0,
                yaw_degrees: 0.0,
            }],
        };
        assert_eq!(
            levels_fault(levels_config(
                path,
                vec![rock().foliage(plants)],
                vec![surface(vec![(0, 0.0)])],
            )),
            Some(PlacementFault::InvalidLevels)
        );
    }
    assert_eq!(
        levels_fault(levels_config(
            MeshStages,
            meshes(),
            vec![surface(vec![(0, 0.0)])]
        )),
        Some(PlacementFault::InvalidLevels)
    );
}

struct InMemoryFetch {
    head: thrum_asset::ProductBytes,
    manifest_url: String,
    manifest: thrum_asset::ProductBytes,
}

impl thrum_asset::Fetch for InMemoryFetch {
    fn get(
        &self,
        url: &str,
    ) -> impl Future<Output = Result<thrum_asset::FetchReply, thrum_asset::AssetError>> + use<>
    {
        let body = if url.ends_with("/head") {
            Some(self.head.clone())
        } else if url == self.manifest_url {
            Some(self.manifest.clone())
        } else {
            None
        };
        std::future::ready(Ok(match body {
            Some(body) => thrum_asset::FetchReply { status: 200, body },
            None => thrum_asset::FetchReply {
                status: 404,
                body: thrum_asset::ProductBytes::copy_from(&[]),
            },
        }))
    }
}

fn in_memory_remote_feed() -> crate::RemoteFeed {
    use thrum_asset::layout::{
        CONTAINER_FORMAT, ContainerHeader, MANIFEST_MAGIC, ManifestMeta, ManifestRecord,
        SECTION_ALIGN, Section, manifest_tag,
    };
    use thrum_asset::{ContentHash, DevClient, Head, ProductBytes};

    let meta = ManifestMeta {
        generation: 1,
        entry_count: 0,
        reserved: [0; 13],
    };
    let sections: [([u8; 4], usize, &[u8]); 3] = [
        (
            manifest_tag::META,
            size_of::<ManifestMeta>(),
            bytemuck::bytes_of(&meta),
        ),
        (manifest_tag::ENTRIES, size_of::<ManifestRecord>(), &[]),
        (manifest_tag::STRINGS, 1, &[]),
    ];
    let table_end = size_of::<ContainerHeader>() + sections.len() * size_of::<Section>();
    let mut manifest_bytes = vec![0; table_end];
    let mut table = Vec::with_capacity(sections.len());
    for (tag, element_size, payload) in sections {
        manifest_bytes.resize(manifest_bytes.len().next_multiple_of(SECTION_ALIGN), 0);
        table.push(Section {
            tag,
            element_size: u32::try_from(element_size).expect("section element size"),
            offset: manifest_bytes.len() as u64,
            count: (payload.len() / element_size) as u64,
            reserved: 0,
        });
        manifest_bytes.extend_from_slice(payload);
    }
    let header = ContainerHeader {
        magic: MANIFEST_MAGIC,
        format: CONTAINER_FORMAT,
        section_count: 3,
        total_len: manifest_bytes.len() as u64,
        reserved: [0; 5],
    };
    manifest_bytes[..size_of::<ContainerHeader>()].copy_from_slice(bytemuck::bytes_of(&header));
    manifest_bytes[size_of::<ContainerHeader>()..table_end]
        .copy_from_slice(bytemuck::cast_slice(&table));

    let manifest_hash = ContentHash::of(&manifest_bytes);
    let head = Head {
        epoch: 1,
        generation: 1,
        manifest: manifest_hash,
    };

    let base = "https://in-memory.test";
    let fetch = InMemoryFetch {
        head: ProductBytes::copy_from(&head.encode()),
        manifest_url: format!("{base}/cas/{}", manifest_hash.to_hex()),
        manifest: ProductBytes::copy_from(&manifest_bytes),
    };
    let mut client = DevClient::new(fetch, base).expect("in-memory client");
    let generation = pollster::block_on(client.poll())
        .expect("in-memory poll")
        .expect("in-memory generation");
    crate::RemoteFeed::new(generation)
}

fn sample_batch(cutout: bool, id: u64) -> crate::FoliageBatch {
    crate::FoliageBatch {
        wind_mask: "textures/wind_mask".into(),
        wind: [1.5, 0.0],
        cutout,
        instances: vec![crate::FoliageInstance {
            id,
            root: [2.0, 0.0, -1.0],
            scale: 1.0,
            yaw_degrees: 15.0,
        }],
    }
}

fn sample_stump_band() -> crate::FoliageDetailBand {
    crate::FoliageDetailBand {
        min_proj_px: 12.0,
        max_proj_px: 64.0,
        hysteresis_px: 4.0,
        crown_height_m: 1.5,
        crown_pivot_y_m: 0.75,
    }
}

fn both_sources() -> [(&'static str, crate::CookedSource); 2] {
    [
        (
            "mapped",
            crate::CookedSource::Store(std::path::PathBuf::from("nonexistent-store")),
        ),
        (
            "fetched",
            crate::CookedSource::Remote(in_memory_remote_feed()),
        ),
    ]
}

#[test]
fn foliage_detail_binding_refuses_batch_modes_strengths_and_setter_orders() {
    let shared_detail = "textures/shared_strata";
    let batch_only_detail = "textures/batch_only_normal";
    let rigid = || {
        MeshPlacement::new("meshes/cliff", "textures/cliff_albedo")
            .detail_normal(shared_detail)
            .detail_relief(1.5, 0.8)
    };

    let cases = [
        ("meshes/stone", false, false, 10_u64),
        ("meshes/stump_reduced", false, true, 11_u64),
        ("meshes/fern", true, false, 12_u64),
    ];

    for (source_label, source) in both_sources() {
        for (mesh, cutout, banded, id) in cases {
            let expected_mode = if cutout { "cutout" } else { "solid" };
            for detail_name in [shared_detail, batch_only_detail] {
                for strength in [0.75_f32, 0.0_f32] {
                    for detail_first in [true, false] {
                        let base = MeshPlacement::new(mesh, "textures/albedo");
                        let batch = sample_batch(cutout, id);
                        let offending = if detail_first {
                            let placed = base
                                .detail_normal(detail_name)
                                .detail_relief(1.0, strength)
                                .foliage(batch);
                            if banded {
                                placed.foliage_detail(sample_stump_band())
                            } else {
                                placed
                            }
                        } else {
                            let placed = base.foliage(batch);
                            let placed = if banded {
                                placed.foliage_detail(sample_stump_band())
                            } else {
                                placed
                            };
                            placed
                                .detail_normal(detail_name)
                                .detail_relief(1.0, strength)
                        };

                        let config =
                            crate::CookedConfig::new(source.clone(), vec![rigid(), offending]);
                        let error = crate::CookedAssets::new(config).err().unwrap_or_else(|| {
                            panic!(
                                "expected refusal for {source_label} {mesh} cutout={cutout} \
                                 banded={banded} detail={detail_name} strength={strength} \
                                 detail_first={detail_first}"
                            )
                        });
                        assert_eq!(error.index, 1);
                        assert_eq!(error.mesh, mesh);
                        assert_eq!(
                            error.fault,
                            PlacementFault::FoliageDetailNormal {
                                cutout,
                                texture: detail_name.into(),
                            }
                        );
                        let message = error.to_string();
                        assert!(message.contains("mesh placement 1"), "{message}");
                        assert!(message.contains(mesh), "{message}");
                        assert!(message.contains(expected_mode), "{message}");
                        assert!(message.contains("FoliageBatch"), "{message}");
                        assert!(message.contains("detail_normal"), "{message}");
                        assert!(message.contains(detail_name), "{message}");
                        assert!(
                            message.contains("remove the detail_normal binding"),
                            "{message}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn foliage_detail_binding_removed_succeeds_and_retains_rigid_detail() {
    let shared_detail = "textures/shared_strata";
    for (source_label, source) in both_sources() {
        let meshes = vec![
            MeshPlacement::new("meshes/cliff", "textures/cliff_albedo")
                .detail_normal(shared_detail)
                .detail_relief(1.5, 0.8),
            MeshPlacement::new("meshes/stone", "textures/stone_albedo")
                .foliage(sample_batch(false, 20)),
            MeshPlacement::new("meshes/stump_reduced", "textures/bark_albedo")
                .foliage(sample_batch(false, 21))
                .foliage_detail(sample_stump_band()),
            MeshPlacement::new("meshes/fern", "textures/fern_albedo")
                .foliage(sample_batch(true, 22)),
        ];
        let assets = crate::CookedAssets::new(crate::CookedConfig::new(source, meshes))
            .unwrap_or_else(|error| {
                panic!(
                    "mixed set without batch detail_normal must succeed on {source_label}: {error}"
                )
            });
        assert_eq!(
            assets.config.meshes[0].detail_normal.as_deref(),
            Some(shared_detail)
        );
        assert!(assets.config.meshes[0].shades_detail());
        for batch_placement in &assets.config.meshes[1..] {
            assert_eq!(batch_placement.detail_normal, None);
            assert!(batch_placement.foliage.is_some());
        }
        assert!(
            assets
                .config
                .leased
                .iter()
                .all(|lease| lease.name != shared_detail),
            "detail_normal is never leased for a batch"
        );
    }
}

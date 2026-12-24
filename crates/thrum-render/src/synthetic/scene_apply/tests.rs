use glam::{EulerRot, Mat3, Quat, Vec3};

use super::SyntheticScene;
use crate::abi::{Basis, InstanceRecord};
use crate::extract::{RenderExtractor, RenderRow, SourceTick};

fn tick(tick: u64) -> SourceTick {
    SourceTick {
        epoch: 1,
        tick,
        timeline: 0,
    }
}

fn turned(yaw: f32, scale: [f32; 3]) -> Basis {
    (Mat3::from_rotation_y(yaw) * Mat3::from_diagonal(Vec3::from_array(scale))).to_cols_array_2d()
}

fn presented(row: &InstanceRecord, alpha: f32) -> Mat3 {
    Mat3::from_cols_array_2d(
        &row.presented(alpha)
            .map(|[x, y, z, _]| [x, y, z])
            .first_chunk::<3>()
            .copied()
            .expect("three columns"),
    )
}

#[test]
fn a_row_takes_a_rotation_and_a_scale() {
    let scale = [2.0, 0.5, 3.0];
    let rotation = Quat::from_rotation_y(0.7) * 4.0;
    let row = RenderRow::new(0, 1, 1, [0.0; 3], 0).with_turn(rotation.to_array(), scale);
    let basis = Mat3::from_cols_array_2d(&row.basis.expect("a basis"));
    assert!(basis.abs_diff_eq(Mat3::from_cols_array_2d(&turned(0.7, scale)), 1e-6));
}

#[test]
fn a_blend_meets_both_ends_and_turns_at_a_steady_speed_between_them() {
    let still = [1.0; 3];
    let mut row = InstanceRecord::identity(0, 0);
    // A plain turn, a half turn, and a tumble that also grows unevenly.
    let tumble = |roll: f32, scale: Vec3| {
        (Mat3::from_quat(Quat::from_euler(EulerRot::XYZ, roll, 0.4, 0.0))
            * Mat3::from_diagonal(scale))
        .to_cols_array_2d()
    };
    for (from, to) in [
        (turned(0.2, still), turned(1.4, still)),
        (turned(0.0, still), turned(std::f32::consts::PI, still)),
        (
            tumble(0.0, Vec3::new(1.0, 2.0, 0.5)),
            tumble(1.1, Vec3::new(3.0, 1.0, 0.7)),
        ),
    ] {
        row.blend_basis(from, to);
        assert!(row.basis_blends());
        assert!(presented(&row, 0.0).abs_diff_eq(Mat3::from_cols_array_2d(&from), 2e-6));
        assert_eq!(presented(&row, 1.0), Mat3::from_cols_array_2d(&to));
        let sizes = [0.0, 0.25, 0.5, 0.75, 1.0].map(|alpha| presented(&row, alpha).determinant());
        assert!(
            sizes
                .iter()
                .all(|&size| size > 0.9 * sizes[0].min(sizes[4])),
            "{sizes:?}"
        );
    }
    row.blend_basis(turned(0.2, still), turned(1.4, still));
    for alpha in [0.1, 0.5, 0.8] {
        let expected = Mat3::from_rotation_y(0.2 + 1.2 * alpha);
        assert!(presented(&row, alpha).abs_diff_eq(expected, 1e-6));
    }
}

#[test]
fn a_mirror_or_a_flat_basis_is_set_without_a_blend() {
    let mut row = InstanceRecord::identity(0, 0);
    let mirrored = turned(0.3, [-1.0, 1.0, 1.0]);
    row.blend_basis(turned(0.0, [1.0; 3]), mirrored);
    assert!(!row.basis_blends());
    assert_eq!(presented(&row, 0.5), Mat3::from_cols_array_2d(&mirrored));
    row.blend_basis([[0.0; 3]; 3], turned(0.3, [1.0; 3]));
    assert!(!row.basis_blends());
    // Mirrored at both ends, it turns like anything else.
    row.blend_basis(turned(0.0, [-1.0, 1.0, 1.0]), mirrored);
    assert!(row.basis_blends());
    let expected = Mat3::from_cols_array_2d(&turned(0.15, [-1.0, 1.0, 1.0]));
    assert!(presented(&row, 0.5).abs_diff_eq(expected, 1e-6));
}

/// Forty rows where, each tick, some turn, move, jump, change mesh or
/// material, go and come back.
fn row(slot: u32, at: u64) -> Option<RenderRow> {
    let on = |every: u64| (at + u64::from(slot) * 7).is_multiple_of(every);
    let steps = (at + u64::from(slot)) / 3;
    let gone = (at / 4 + u64::from(slot)).is_multiple_of(9);
    let row = RenderRow::new(
        slot,
        1 + at / 36,
        u128::from(slot),
        [f64::from(slot) + steps as f64 * 0.25, 0.0, 0.0],
        (at / 5 + u64::from(slot)) % 2,
    )
    .with_basis(turned(
        steps as f32 * 0.2,
        [1.0, 1.0 + 0.1 * (steps % 3) as f32, 1.0],
    ))
    .with_mesh(u32::from(on(6)))
    .with_cut(on(11));
    (!gone).then_some(row)
}

fn scene() -> SyntheticScene {
    let mut scene = SyntheticScene::grid(40).expect("forty slots");
    let triangle = crate::synthetic::SyntheticMesh {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    scene.meshes = Some(std::sync::Arc::new(crate::synthetic::SyntheticMeshes {
        meshes: vec![triangle.clone(), triangle],
        slots: vec![crate::synthetic::SyntheticMeshChoice::Mesh(0); 40],
        updates: None,
    }));
    scene
}

#[test]
fn patched_rows_reach_the_scene_a_full_extraction_makes() {
    let (mut patched, mut full) = (scene(), scene());
    let (mut sparse, mut dense) = (RenderExtractor::new(40, 40), RenderExtractor::new(40, 40));
    let (mut touched, mut all) = (Vec::new(), Vec::new());
    let mut visited = 0;
    for at in 1..60 {
        let report = sparse.extract_adaptive(
            tick(at),
            Some(tick(at - 1)),
            [0.0; 3],
            |sink| {
                for row in (0..40).filter_map(|slot| row(slot, at)) {
                    assert!(sink.push_row(row));
                }
            },
            |sink| {
                for slot in 0..40 {
                    match (row(slot, at - 1), row(slot, at)) {
                        (old, Some(new)) if old != Some(new) => assert!(sink.set_row(new)),
                        (Some(_), None) => sink.remove(slot),
                        _ => {}
                    }
                }
            },
        );
        let expected = dense.extract(tick(at), [0.0; 3], |sink| {
            for row in (0..40).filter_map(|slot| row(slot, at)) {
                assert!(sink.push_row(row));
            }
        });
        assert_eq!(report, expected, "tick {at}");
        full.apply_render_columns(dense.frame(), &mut all);
        // The host may drop a frame it extracted. The next one still lands whole.
        if at % 13 == 0 {
            continue;
        }
        patched.apply_render_columns(sparse.frame(), &mut touched);
        visited += touched.len();
        assert_eq!(patched.instances, full.instances, "tick {at}");
        assert!(touched.windows(2).all(|pair| pair[0] < pair[1]));
    }
    assert!(visited > 200, "the rows did change");
}

#[test]
fn a_settled_row_is_not_visited_again() {
    let mut scene = scene();
    let mut extractor = RenderExtractor::new(40, 40);
    let mut changed = Vec::new();
    let mut seen = Vec::new();
    for at in 1..6 {
        extractor.extract_adaptive(
            tick(at),
            Some(tick(at - 1)),
            [0.0; 3],
            |sink| {
                for slot in 0..40 {
                    let row = RenderRow::new(slot, 1, slot.into(), [0.0; 3], 0);
                    sink.push_row(row.with_basis(turned(0.0, [1.0; 3])));
                }
            },
            |sink| {
                if at == 3 {
                    let row = RenderRow::new(7, 1, 7, [0.0; 3], 0);
                    sink.set_row(row.with_basis(turned(0.5, [1.0; 3])));
                }
            },
        );
        let base = scene.applied;
        let listed = base.and_then(|base| extractor.frame().changed_since(base));
        seen.push(listed.map(<[u32]>::len));
        scene.apply_render_columns(extractor.frame(), &mut changed);
        assert_eq!(scene.instances[7].basis_blends(), at == 3);
    }
    // All at first, all once more as their history begins, then only row 7:
    // the tick it turns and the tick it settles.
    assert_eq!(seen, [None, Some(40), Some(1), Some(1), Some(0)]);
}

#[test]
fn a_row_the_scene_cannot_draw_hides_what_stood_in_its_slot() {
    let mut scene = scene();
    let mut extractor = RenderExtractor::new(40, 40);
    let mut changed = Vec::new();
    let good = RenderRow::new(3, 1, 3, [1.0, 0.0, 0.0], 0);
    let nowhere = [[f32::NAN; 3]; 3];
    let bad = [
        RenderRow::new(3, 2, 4, [1.0, 0.0, 0.0], 2),
        good.with_mesh(2),
        good.with_basis(nowhere),
    ];
    for (at, bad) in (0..).zip(bad) {
        for (step, row, drawn) in [(1, good, true), (2, bad, false), (3, bad, false)] {
            extractor.extract(tick(at * 3 + step), [0.0; 3], |sink| {
                sink.push_row(row);
            });
            let report = scene.apply_render_columns(extractor.frame(), &mut changed);
            assert_eq!(report.dropped_invalid, usize::from(!drawn));
            assert_eq!(scene.instances[3].is_active(), drawn);
            assert_eq!(changed.contains(&3), step != 3, "one upload hides it");
        }
    }
}

#[test]
fn a_picture_row_covers_its_slot_and_gives_it_back() {
    let mut scene = scene();
    let mut extractor = RenderExtractor::new(40, 40);
    let mut changed = Vec::new();
    extractor.extract(tick(1), [100.0, 0.0, 0.0], |sink| {
        sink.push_row(RenderRow::new(3, 1, 3, [101.0, 0.0, 0.0], 0));
    });
    scene.apply_render_columns(extractor.frame(), &mut changed);
    let ticked = scene.instances[3];
    // Left out of one picture, it is back in the next.
    changed.clear();
    let refused = scene.apply_picture_rows(extractor.frame(), &mut changed, |rows| {
        rows.hide(3);
        rows.hide(40);
    });
    assert_eq!((refused, changed.as_slice()), (0, [3].as_slice()));
    assert!(!scene.instances[3].is_active());
    scene.apply_picture_rows(extractor.frame(), &mut changed, |_| {});
    assert_eq!(scene.instances[3], ticked);
    changed.clear();
    // In front of the ticked row, in an empty slot, and somewhere impossible.
    let refused = scene.apply_picture_rows(extractor.frame(), &mut changed, |rows| {
        let held = turned(0.7, [0.1; 3]);
        assert!(rows.place(RenderRow::new(9, 1, 9, [102.0, 1.0, 0.0], 1).with_basis(held)));
        assert!(rows.place(RenderRow::new(3, 1, 3, [103.0, 0.0, 0.0], 0)));
        assert!(!rows.place(RenderRow::new(40, 1, 9, [0.0; 3], 0)));
        assert!(!rows.place(RenderRow::new(5, 1, 9, [100.0, 0.0, 0.0], 0).with_mesh(2)));
    });
    assert_eq!((refused, changed.as_slice()), (2, [3, 9].as_slice()));
    let held = &scene.instances[9];
    assert!(held.is_active() && !held.basis_blends());
    assert_eq!(held.current[3][..3], [2.0, 1.0, 0.0]);
    assert_eq!(
        held.previous[3], held.current[3],
        "nothing waits for a tick"
    );
    // The next picture leaves both alone.
    changed.clear();
    scene.apply_picture_rows(extractor.frame(), &mut changed, |_| {});
    assert_eq!(changed, [3, 9]);
    assert_eq!(scene.instances[3], ticked);
    assert!(!scene.instances[9].is_active());
}

#[test]
fn a_row_blends_from_the_pose_it_brings_whole_or_patched() {
    let row = |at: u16| {
        let [from, to] = [at - 1, at].map(|at| turned(f32::from(at) * 0.3, [1.0; 3]));
        let at = f64::from(at);
        RenderRow::new(7, 1, 7, [at, 0.0, 0.0], 0)
            .with_basis(to)
            .with_previous([at - 1.0, 0.0, 0.0], Some(from))
    };
    let mut scene = scene();
    let mut changed = Vec::new();
    // Each extraction covers one, two or three ticks, of which only the last is drawn.
    for patches in [false, true] {
        let mut extractor = RenderExtractor::new(40, 40);
        let mut last = 0;
        for at in [1_u16, 2, 4, 7] {
            extractor.extract_adaptive(
                tick(at.into()),
                (patches && last > 0).then(|| tick(last.into())),
                [0.0; 3],
                |sink| {
                    sink.push_row(row(at));
                },
                |sink| assert!(sink.set_row(row(at))),
            );
            last = at;
            scene.apply_render_columns(extractor.frame(), &mut changed);
            let drawn = &scene.instances[7];
            assert_eq!(drawn.current[3][0], f32::from(at), "patches {patches}");
            assert_eq!(
                drawn.previous[3][0],
                f32::from(at) - 1.0,
                "patches {patches}"
            );
            assert!(drawn.basis_blends());
        }
    }
    // A cut takes no pose from before it.
    let mut extractor = RenderExtractor::new(40, 40);
    extractor.extract(tick(1), [0.0; 3], |sink| {
        sink.push_row(row(9).with_cut(true));
    });
    scene.apply_render_columns(extractor.frame(), &mut changed);
    assert_eq!(
        scene.instances[7].previous[3][0].to_bits(),
        9.0_f32.to_bits()
    );
}

#[test]
fn a_row_squeezed_towards_the_eye_keeps_its_normals_and_casts_nothing_until_it_goes_back() {
    let mut scene = scene();
    let mut extractor = RenderExtractor::new(40, 40);
    let mut changed = Vec::new();
    let whole = turned(0.7, [0.1, 0.1, 0.6]);
    extractor.extract(tick(1), [0.0; 3], |sink| {
        sink.push_row(RenderRow::new(3, 1, 3, [0.0; 3], 0).with_basis(whole));
    });
    scene.apply_render_columns(extractor.frame(), &mut changed);
    let ticked = scene.instances[3];
    assert!(ticked.casts_shadow());
    let squeezed = (Mat3::from_diagonal(Vec3::new(0.3, 0.3, 0.2))
        * Mat3::from_cols_array_2d(&whole))
    .to_cols_array_2d();
    for _ in 0..2 {
        scene.apply_picture_rows(extractor.frame(), &mut changed, |rows| {
            let row = RenderRow::new(3, 1, 3, [0.0; 3], 0).with_basis(squeezed);
            assert!(rows.place(row.with_normals(whole).without_shadow()));
        });
        let held = &scene.instances[3];
        assert_eq!(held.current[0][..3], squeezed[0]);
        assert_eq!(
            held.normal.map(|n| [n[0], n[1], n[2]]),
            ticked.normal.map(|n| [n[0], n[1], n[2]])
        );
        assert!(!held.casts_shadow());
    }
    scene.apply_picture_rows(extractor.frame(), &mut changed, |_| {});
    assert_eq!(scene.instances[3], ticked);
}

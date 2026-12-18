use std::sync::Arc;

use super::reader::{crosses, height_on};
use super::*;

/// Two surfaces side by side along x, each with a fine and a coarse level and a coarse stitch
/// toward the other: placements 0–2 for the west page, 3–5 for the east.
fn pair() -> (Vec<MeshLod>, Vec<GroundLayout>) {
    let surface = |page: u32, first: usize, neighbour: usize, toward: usize| {
        let mut edges = [1; 4];
        edges[toward] = 0;
        let mut neighbours = [None; 4];
        neighbours[toward] = Some(neighbour);
        (
            MeshLod {
                levels: vec![(first, 0.0), (first + 1, 0.5)],
                min: [page as f32 * 4.0, 0.0, 0.0],
                max: [page as f32 * 4.0 + 4.0, 1.0, 4.0],
                pixel_error: 1.0,
            },
            GroundLayout {
                page: page + 10,
                neighbours,
                stitches: vec![Stitch {
                    level: 1,
                    edges,
                    placement: first + 2,
                }],
            },
        )
    };
    [surface(0, 0, 1, side::EAST), surface(1, 3, 0, side::WEST)]
        .into_iter()
        .unzip()
}

#[test]
fn a_coarse_page_restitches_when_its_neighbour_refines_and_keeps_its_level() {
    let (lods, layout) = pair();
    assert!(valid_layout(&lods, &layout));
    let generations = [7, 7];
    let coarse =
        GroundSelection::from_levels(&lods, &layout, 1, &generations, &[(1, true), (1, true)]);
    let refined =
        GroundSelection::from_levels(&lods, &layout, 1, &generations, &[(0, true), (1, true)]);
    assert_eq!(coarse.drawn_placements().collect::<Vec<_>>(), [1, 4]);
    assert_eq!(refined.drawn_placements().collect::<Vec<_>>(), [0, 5]);
    let east = refined.page(11).expect("east page");
    assert_eq!((east.key.level, east.key.stitch), (1, 1));
    let changed: Vec<_> = refined.changed(&coarse).map(|key| key.page).collect();
    assert_eq!(
        changed,
        [10, 11],
        "the restitched neighbour is a changed key"
    );
    assert_eq!(refined.changed(&refined).count(), 0);
}

#[test]
fn a_held_selection_is_reused_without_allocating_a_new_one() {
    let (lods, layout) = pair();
    let mut selector = GroundSelector::default();
    let first =
        Arc::clone(selector.select_levels(&lods, &layout, 1, &[1, 1], &[(1, true), (1, false)]));
    let again =
        Arc::clone(selector.select_levels(&lods, &layout, 1, &[1, 1], &[(1, true), (1, false)]));
    assert!(Arc::ptr_eq(&first, &again));
    let moved =
        Arc::clone(selector.select_levels(&lods, &layout, 1, &[1, 2], &[(1, true), (1, false)]));
    assert!(!Arc::ptr_eq(&first, &moved));
    assert_eq!(
        moved
            .changed(&first)
            .map(|key| key.page)
            .collect::<Vec<_>>(),
        [11]
    );
}

#[test]
fn a_discarded_frame_does_not_advance_the_accepted_selection() {
    let (lods, layout) = pair();
    let coarse = Arc::new(GroundSelection::from_levels(
        &lods,
        &layout,
        1,
        &[1, 1],
        &[(1, true); 2],
    ));
    let fine = Arc::new(GroundSelection::from_levels(
        &lods,
        &layout,
        1,
        &[1, 1],
        &[(0, true); 2],
    ));
    let mut history = GroundHistory::default();
    history.record(Arc::clone(&coarse));
    history.submitted();
    history.record(Arc::clone(&fine));
    history.discarded();
    assert!(Arc::ptr_eq(history.accepted().expect("accepted"), &coarse));
    assert!(history.continues(&coarse.pages()[0].key));
    assert!(!history.continues(&fine.pages()[0].key));
}

#[test]
fn layouts_with_bad_neighbours_or_repeated_pages_are_refused() {
    let (lods, mut layout) = pair();
    layout[1].page = layout[0].page;
    assert!(!valid_layout(&lods, &layout));
    let (lods, mut layout) = pair();
    layout[0].neighbours[side::EAST] = Some(0);
    assert!(!valid_layout(&lods, &layout));
    let (lods, mut layout) = pair();
    layout[0].stitches[0].edges = [2, 1, 1, 1];
    assert!(!valid_layout(&lods, &layout));
    let (lods, layout) = pair();
    assert!(!valid_layout(&lods, &layout[..1]));
    assert!(
        valid_layout(&lods, &[]),
        "no layout: each surface is its own page"
    );
}

#[test]
fn closed_faces_cover_their_edges_and_footprints_test_both_axes() {
    let face = [[0.0, 0.0, 0.0], [0.0, 1.0, 1.0], [1.0, 2.0, 1.0]];
    assert_eq!(height_on(face, 0.0, 0.5), Some(0.5));
    assert_eq!(height_on(face, 1.0, 1.0), Some(2.0));
    assert_eq!(height_on(face, 0.6, 0.5), None);
    let square = |x: f32, z: f32, r: f32| {
        [
            [x - r, z - r],
            [x + r, z - r],
            [x + r, z + r],
            [x - r, z + r],
        ]
    };
    assert!(crosses(face, &square(0.0, 0.5, 0.01)));
    assert!(!crosses(face, &square(0.8, 0.2, 0.1)));
    assert!(crosses(face, &square(0.5, 0.5, 0.0)));
}

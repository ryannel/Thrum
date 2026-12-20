//! WP12.1 (1): a stack of ten unit boxes and a pyramid ten wide stand for ten seconds,
//! no box more than 0.01 units from where it was set.
use super::{Run, largest_shift, n, pyramid, stack};

fn stands(mut run: Run) {
    let boxes: Vec<u128> = run.ids().filter(|&id| id >= 10).collect();
    let mut worst = n(0.0);
    for _ in 0..run.plan.ticks {
        run.tick();
        worst = worst.max(largest_shift(&run, boxes.iter().copied()));
    }
    assert!(
        worst <= n(0.01),
        "a box moved {worst:?} from where it was set"
    );
    assert!(
        boxes.iter().all(|&id| run.body(id).is_asleep()),
        "the boxes sleep once they stand"
    );
}

#[test]
fn a_stack_of_ten_unit_boxes_stands_for_ten_seconds() {
    stands(Run::new(stack()));
}

#[test]
fn a_pyramid_ten_boxes_wide_stands_for_ten_seconds() {
    stands(Run::new(pyramid()));
}

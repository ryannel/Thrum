//! The relief of a sea of cloud: round heads that press against each other with creases between, as a
//! picture of heights that repeats without a seam.

/// How many texels the picture has each way.
pub(super) const SIZE: u32 = 256;
/// Its sizes down to one texel.
pub(super) const LEVELS: u32 = SIZE.ilog2() + 1;

/// A number from 0 to 1 for a corner of a grid, the same on every device.
fn chance(x: u32, y: u32, salt: u32) -> f32 {
    let mut mixed = x
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(y.wrapping_mul(0x85eb_ca77))
        .wrapping_add(salt.wrapping_mul(0xc2b2_ae3d));
    for _ in 0..2 {
        mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    }
    #[expect(clippy::cast_precision_loss, reason = "sixteen bits fit a float")]
    let part = (mixed >> 16) as f32;
    part / 65_535.0
}

/// How near a place is to the middle of the nearest of so many heads each way, from 0 to 1.
fn heads(at: [f32; 2], count: u32, salt: u32) -> f32 {
    let mut near = f32::INFINITY;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        clippy::cast_possible_wrap,
        reason = "a grid of a few cells"
    )]
    for row in -1..=1 {
        for column in -1..=1 {
            let scaled = at.map(|axis| axis * count as f32);
            let cell = [
                scaled[0].floor() as i32 + column,
                scaled[1].floor() as i32 + row,
            ];
            let [x, y] = cell.map(|axis| axis.rem_euclid(count as i32) as u32);
            let middle = [
                cell[0] as f32 + chance(x, y, salt),
                cell[1] as f32 + chance(x, y, salt + 1),
            ];
            let away = (scaled[0] - middle[0]).hypot(scaled[1] - middle[1]);
            // Some heads are smaller than others.
            near = near.min(away * (0.8 + 0.5 * chance(x, y, salt + 2)));
        }
    }
    let round = (1.0 - near * near).max(0.0);
    round.sqrt()
}

/// The heights, and then those of each half size, as the bytes of one picture after another.
pub(super) fn picture() -> Vec<u8> {
    let mut level: Vec<f32> = (0..SIZE * SIZE)
        .map(|texel| {
            #[expect(clippy::cast_precision_loss, reason = "a place in a small picture")]
            let at = [texel % SIZE, texel / SIZE].map(|axis| (axis as f32 + 0.5) / SIZE as f32);
            let parts = [(5, 0.5), (11, 0.28), (23, 0.15), (47, 0.07)];
            let (mut sum, mut salt) = (0.0, 0);
            for (count, share) in parts {
                sum += share * heads(at, count, salt);
                salt += 8;
            }
            sum
        })
        .collect();
    let (low, high) = level.iter().fold((1.0_f32, 0.0_f32), |(low, high), &v| {
        (low.min(v), high.max(v))
    });
    for value in &mut level {
        *value = (*value - low) / (high - low).max(1e-3);
    }
    let mut bytes = Vec::with_capacity((SIZE * SIZE * 4 / 3) as usize + 1);
    let mut wide = SIZE as usize;
    loop {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a part of one in eight bits"
        )]
        bytes.extend(level.iter().map(|value| (value * 255.0).round() as u8));
        if wide == 1 {
            return bytes;
        }
        let half = wide / 2;
        level = (0..half * half)
            .map(|texel| {
                let first = 2 * (texel / half) * wide + 2 * (texel % half);
                let four = [first, first + 1, first + wide, first + wide + 1];
                four.map(|at| level[at]).iter().sum::<f32>() / 4.0
            })
            .collect();
        wide = half;
    }
}

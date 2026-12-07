use super::{SIDES, profile_mips};
use thrum_cloud_model::{HEAPED_PLUME_PROFILES, HEAPED_PLUME_SIDE};

#[test]
fn occupied_profile_bricks_include_interpolation_at_both_sides_of_a_face() {
    let packed = profile_mips();
    let masks = &packed.words[packed.occupancy as usize..];
    let mip_sizes = SIDES.map(|side| side.pow(3));
    let profile_bytes: usize = mip_sizes.iter().sum();
    let base_bytes = HEAPED_PLUME_SIDE.pow(3);
    assert_eq!(masks.len(), (HEAPED_PLUME_PROFILES.len() / base_bytes) * 2);
    for (profile, _) in HEAPED_PLUME_PROFILES.chunks_exact(base_bytes).enumerate() {
        for (mip, &side) in SIDES.iter().enumerate() {
            let first = profile * profile_bytes + mip_sizes[..mip].iter().sum::<usize>();
            let word = masks[2 * profile + mip / 2];
            let intervals = side - 1;
            for brick in 0..64 {
                let [x, z, y] = [brick % 4, brick / 4 % 4, brick / 16]
                    .map(|axis| axis * intervals / 4..=((axis + 1) * intervals).div_ceil(4));
                let occupied = y.into_iter().any(|j| {
                    z.clone().any(|k| {
                        x.clone().any(|i| {
                            let address = first + (j * side + k) * side + i;
                            let byte = (packed.words[address / 16][address / 4 % 4]
                                >> (8 * (address % 4)))
                                & 255;
                            byte != 0
                        })
                    })
                });
                let bit = (word[2 * (mip % 2) + brick / 32] >> (brick % 32)) & 1 != 0;
                assert_eq!(bit, occupied, "profile {profile} mip {mip} brick {brick}");
            }
        }
    }
}

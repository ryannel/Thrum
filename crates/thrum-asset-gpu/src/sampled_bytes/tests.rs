//! COOKED-DRAW WP7.1: the production sampled-texture count against mip totals derived by hand.
use super::{distinct_bytes, mip_chain_bytes};
use wgpu::{AstcBlock, AstcChannel, Extent3d, TextureDimension as Dim, TextureFormat as Format};

const MIB: u64 = 1 << 20;

/// One binding: an identity and the texture it names.
#[derive(Clone, Copy)]
struct Texture {
    id: u32,
    format: Format,
    size: [u32; 3],
    dimension: Dim,
    mips: u32,
}

impl Texture {
    fn bytes(&self) -> u64 {
        let [width, height, depth_or_layers] = self.size;
        mip_chain_bytes(
            self.format,
            Extent3d {
                width,
                height,
                depth_or_array_layers: depth_or_layers,
            },
            self.dimension,
            self.mips,
        )
    }
}

fn total(bindings: &[Texture]) -> u64 {
    distinct_bytes(bindings.iter().map(|texture| texture.id), |id| {
        bindings
            .iter()
            .find(|texture| texture.id == *id)
            .expect("bound")
            .bytes()
    })
}

fn chain(id: u32, format: Format, size: [u32; 3], dimension: Dim, mips: u32) -> Texture {
    Texture {
        id,
        format,
        size,
        dimension,
        mips,
    }
}

const ASTC_6X6: Format = Format::Astc {
    block: AstcBlock::B6x6,
    channel: AstcChannel::UnormSrgb,
};

#[test]
fn mip_totals_match_hand_sums_with_partial_blocks_layers_and_volume_depth() {
    // RGBA8 4×4 chain: 16 + 4 + 1 texels of 4 bytes.
    assert_eq!(
        chain(0, Format::Rgba8UnormSrgb, [4, 4, 1], Dim::D2, 3).bytes(),
        84
    );
    // RGBA8 5×3 chain: 5×3, 2×1, 1×1 texels.
    assert_eq!(
        chain(0, Format::Rgba8Unorm, [5, 3, 1], Dim::D2, 3).bytes(),
        (15 + 2 + 1) * 4
    );
    // BC7 4×4: the 2×2 and 1×1 levels each occupy a whole 16-byte block.
    assert_eq!(
        chain(0, Format::Bc7RgbaUnormSrgb, [4, 4, 1], Dim::D2, 3).bytes(),
        48
    );
    // BC1 (8-byte blocks) 10×6: 3×2, 2×1 (5×3), 1×1 (2×1), 1×1 blocks.
    assert_eq!(
        chain(0, Format::Bc1RgbaUnormSrgb, [10, 6, 1], Dim::D2, 4).bytes(),
        (6 + 2 + 1 + 1) * 8
    );
    // ASTC 6×6 (16-byte blocks) 13×7: 3×2 blocks, then one block each at 6×3, 3×1 and 1×1.
    assert_eq!(
        chain(0, ASTC_6X6, [13, 7, 1], Dim::D2, 4).bytes(),
        (6 + 1 + 1 + 1) * 16
    );
    // ASTC 4×4 64×64 full chain: 256, 64, 16, 4, then three levels of one block.
    assert_eq!(
        chain(
            0,
            Format::Astc {
                block: AstcBlock::B4x4,
                channel: AstcChannel::Unorm,
            },
            [64, 64, 1],
            Dim::D2,
            7
        )
        .bytes(),
        (256 + 64 + 16 + 4 + 1 + 1 + 1) * 16
    );
    // Array layers stay constant across levels: 3 layers of an 8×8 RGBA8 chain.
    assert_eq!(
        chain(0, Format::Rgba8Unorm, [8, 8, 3], Dim::D2, 4).bytes(),
        3 * (64 + 16 + 4 + 1) * 4
    );
    // BC7 array: 2 layers of 8×8, 4 + 1 + 1 + 1 blocks each.
    assert_eq!(
        chain(0, Format::Bc7RgbaUnorm, [8, 8, 2], Dim::D2, 4).bytes(),
        2 * 7 * 16
    );
    // A volume's depth shrinks with its levels: 8×8×4, 4×4×2, 2×2×1, 1×1×1 R8 texels.
    assert_eq!(
        chain(0, Format::R8Unorm, [8, 8, 4], Dim::D3, 4).bytes(),
        256 + 32 + 4 + 1
    );
    // Non-cubic volume: 6×4×10 RGBA8, 3×2×5, 1×1×2, 1×1×1.
    assert_eq!(
        chain(0, Format::Rgba8Unorm, [6, 4, 10], Dim::D3, 4).bytes(),
        (240 + 30 + 2 + 1) * 4
    );
}

#[test]
fn an_identity_counts_once_across_roles_and_an_equal_sized_copy_counts_again() {
    let base = chain(1, Format::Rgba8UnormSrgb, [4, 4, 1], Dim::D2, 3);
    let mask = chain(2, Format::Bc7RgbaUnorm, [4, 4, 1], Dim::D2, 3);
    // The same texture as a placement colour, a wind mask lease and a second batch's colour.
    let repeated = [base, mask, base, base, mask];
    assert_eq!(total(&repeated), 84 + 48);
    // An independent allocation of equal size costs its full size.
    let copy = Texture { id: 3, ..base };
    let mut with_copy = repeated.to_vec();
    with_copy.push(copy);
    assert_eq!(total(&with_copy), 84 + 48 + 84);
    // Order does not change the sum.
    with_copy.reverse();
    assert_eq!(total(&with_copy), 84 + 48 + 84);
    // No bindings: nothing.
    assert_eq!(total(&[]), 0);
}

/// Generated textures whose distinct total is exactly `limit`: full-chain BC7 and ASTC colours,
/// an RGBA8 array and a volume, filled to the byte with single-level RGBA8 layers.
fn exactly(limit: u64) -> Vec<Texture> {
    let mut bindings = vec![
        chain(10, Format::Bc7RgbaUnormSrgb, [1024, 1024, 1], Dim::D2, 11),
        chain(
            11,
            Format::Astc {
                block: AstcBlock::B4x4,
                channel: AstcChannel::UnormSrgb,
            },
            [512, 512, 1],
            Dim::D2,
            10,
        ),
        chain(12, Format::Rgba8Unorm, [256, 256, 4], Dim::D2, 9),
        chain(13, Format::Rgba8Unorm, [32, 32, 32], Dim::D3, 6),
    ];
    // The colours again in other roles.
    bindings.extend([bindings[0], bindings[1]]);
    let mut remaining = limit - total(&bindings);
    assert_eq!(remaining % 4, 0, "the filler is whole RGBA8 texels");
    let mut id = 100;
    while remaining > 0 {
        // Rows of at most 1024 texels of a 1024-wide single-level layer.
        let texels = (remaining / 4).min(1024 * 1024);
        let (width, height) = if texels >= 1024 {
            (1024, u32::try_from(texels / 1024).expect("rows"))
        } else {
            (u32::try_from(texels).expect("texels"), 1)
        };
        let filler = chain(id, Format::Rgba8Unorm, [width, height, 1], Dim::D2, 1);
        remaining -= filler.bytes();
        bindings.push(filler);
        id += 1;
    }
    bindings
}

#[test]
fn generated_totals_compare_at_and_just_above_each_game_texture_limit() {
    // The game's inputs: Chrome's 72 MiB allowance per resident generation, with the 48 and
    // 64 MiB studies as comparison cases. The engine holds no limit of its own.
    for limit in [48 * MIB, 64 * MIB, 72 * MIB] {
        let at = exactly(limit);
        assert_eq!(total(&at), limit, "{limit}");
        assert!(total(&at) <= limit);
        // Binding an already counted texture again keeps the total within the limit.
        let mut aliased = at.clone();
        aliased.push(at[0]);
        assert_eq!(total(&aliased), limit);
        // The smallest distinct addition, one 4×4 BC7 block, crosses it.
        let mut above = at;
        above.push(chain(9_999, Format::Bc7RgbaUnorm, [4, 4, 1], Dim::D2, 1));
        assert_eq!(total(&above), limit + 16);
        assert!(total(&above) > limit);
    }
}

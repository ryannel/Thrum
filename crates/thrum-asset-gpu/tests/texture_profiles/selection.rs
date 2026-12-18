//! WP24.1 on Metal: the opened device's features give one ordered choice before any fetch,
//! and the bytes fetched for each name are the bytes the loader binds, on a mixed manifest.

use super::support::{
    BASE, DETAIL, Fixture, LEAF, MESH, choice, config, fetched, gate, host, open, poll, remote,
};
use thrum_asset::{Profile, ProfileChoice};
use wgpu::Features as F;

use Profile::{AppleAstc as Astc, DesktopBc as Bc, Portable};

const ASTC: F = F::TEXTURE_COMPRESSION_ASTC;
const BC: F = F::TEXTURE_COMPRESSION_BC;

/// A case's name, compression option, removed features, preference and expected texture order.
type Offer<'a> = (&'a str, bool, F, Option<&'a [Profile]>, &'a [Profile]);

pub(super) fn texture_profiles_selection_binds_the_fetched_variant_for_every_offer() {
    let Some(gpu) = gate("texture_profiles_selection_binds_the_fetched_variant_for_every_offer")
    else {
        return;
    };
    let mut fixture = Fixture::new("texture-profiles-selection");
    // Mixed winners: the leaf has no ASTC variant and the detail has no BC variant.
    let mixed = fixture.publish_without(&[(LEAF, Some(Astc)), (DETAIL, Some(Bc))]);
    let cases: [Offer<'_>; 7] = [
        ("option off", false, F::empty(), None, &[Portable]),
        ("neither", true, ASTC | BC, None, &[Portable]),
        ("ASTC only", true, BC, None, &[Astc, Portable]),
        ("BC only", true, ASTC, None, &[Bc, Portable]),
        ("both", true, F::empty(), None, &[Astc, Bc, Portable]),
        (
            "both, BC first",
            true,
            F::empty(),
            Some(&[Bc, Bc, Astc]),
            &[Bc, Astc, Portable],
        ),
        (
            "ASTC only, BC first",
            true,
            BC,
            Some(&[Bc, Astc]),
            &[Astc, Portable],
        ),
    ];
    let every_variant: Vec<_> = [MESH, BASE, DETAIL, LEAF]
        .into_iter()
        .flat_map(|name| Profile::ALL.map(|profile| fixture.hash(mixed, name, &[profile])))
        .flatten()
        .collect();
    for (generation, (case, compressed, removed, preference, expected)) in (1..).zip(cases) {
        let opened = open(&gpu, generation, compressed, removed);
        // The ready point: ordered profiles from the enabled device, before any fetch.
        let chosen = choice(&opened, preference);
        assert_eq!(chosen.generation(), generation);
        assert_eq!(chosen.textures(), expected, "{case}");
        let mut client = fixture.client();
        assert!(client.choose(&chosen));
        let generation_fetched = poll(&mut client);
        assert_eq!(generation_fetched.head(), mixed);
        assert_eq!(generation_fetched.choice(), Some(&chosen));
        let winners: Vec<_> = [
            (MESH, &[Portable][..]),
            (BASE, expected),
            (DETAIL, expected),
            (LEAF, expected),
        ]
        .into_iter()
        .map(|(name, profiles)| {
            let entry = generation_fetched
                .manifest()
                .resolve(name, profiles)
                .expect("a variant");
            (name, entry.product, entry.profile)
        })
        .collect();
        assert_eq!(
            fetched(&generation_fetched, &every_variant),
            winners.iter().map(|(_, hash, _)| *hash).collect(),
            "{case}: exactly one fetched variant per name"
        );

        let (_, source) = remote(generation_fetched);
        let mut running = host(&opened, config(source, preference), None);
        running.until_drawn(generation, mixed.generation);
        let stats = running.stats();
        assert_eq!(stats.profile_choice.as_ref(), Some(&chosen), "{case}");
        let [_, base, detail, leaf] = winners.as_slice() else {
            unreachable!()
        };
        let drawn = &stats.drawn_placements[0];
        assert_eq!(drawn.mesh, winners[0].1);
        assert_eq!(drawn.base_colour, base.1, "{case}: base colour");
        assert_eq!(
            drawn.detail_normal,
            Some((detail.1, detail.2)),
            "{case}: detail"
        );
        assert_eq!(
            stats.swaps.last().and_then(|swap| swap.texture_profile),
            Some(base.2)
        );
        drop(stats);
        let lent = running.lease.offered().expect("lease");
        let product = &lent.products[0];
        assert_eq!(
            (product.hash, product.profile),
            (leaf.1, leaf.2),
            "{case}: lease"
        );
        assert_eq!(product.device_generation, generation);
        assert_eq!(
            product.texture.format(),
            format(leaf.2),
            "{case}: resident format"
        );
        assert!(
            opened
                .device
                .features()
                .contains(product.texture.format().required_features())
        );
        println!(
            "{case}: enabled {:?}; textures {:?}; base {:?}, detail {:?}, leaf {:?}",
            opened.device.features() & (ASTC | BC),
            chosen.textures(),
            base.2,
            detail.2,
            leaf.2
        );
        let _: &ProfileChoice = &chosen;
    }
}

fn format(profile: Profile) -> wgpu::TextureFormat {
    match profile {
        Portable => wgpu::TextureFormat::Rgba8UnormSrgb,
        Bc => wgpu::TextureFormat::Bc7RgbaUnormSrgb,
        Astc => wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B4x4,
            channel: wgpu::AstcChannel::UnormSrgb,
        },
    }
}

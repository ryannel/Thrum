//! WP24.2 on Metal: at a fixed `HEAD`, a replaced device fetches and binds its own variants.
//! A late response, an abandoned candidate and a lost device never publish old bytes.

use super::support::{
    BASE, DETAIL, Fixture, LEAF, ROW, Running, UPLOAD_BUDGET, choice, config, gate, host, open,
    poll, remote, rows,
};
use std::sync::{Arc, Mutex};
use thrum_asset::{Profile, ProfileChoice, RemoteGeneration};
use thrum_asset_gpu::{
    AnimationSample, CookedConfig, CookedSource, MeshPlacement, RemoteFeed, SkinnedPlacement,
};
use thrum_test_support::Opened;
use wgpu::Features as F;

use Profile::{AppleAstc as Astc, DesktopBc as Bc, Portable};

const ASTC: F = F::TEXTURE_COMPRESSION_ASTC;
const BC: F = F::TEXTURE_COMPRESSION_BC;

/// What the replaced device redraws. Rows and skins keep the drawn fetch as the new device's
/// restore, so they take a different path through replacement than a lone placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scene {
    Placement,
    Row,
    Skin,
}

impl Scene {
    /// The scene's host on `opened`, fed by `source`.
    fn host(self, opened: &Opened, source: CookedSource) -> Running {
        let row = (self == Self::Row).then(|| rows(opened, &source));
        let mut cooked: CookedConfig = config(source, None);
        if self == Self::Skin {
            let rest = Arc::new(Mutex::new(AnimationSample::default()));
            cooked.skinned = vec![
                SkinnedPlacement::new(
                    MeshPlacement::new("strip/skin", BASE).at([1.2, 0.0, 0.0]),
                    "strip/skeleton",
                    "strip/clip",
                )
                .driven_by(move |_| *rest.lock().expect("pose")),
            ];
        }
        host(opened, cooked, row)
    }

    /// A client for this scene; a row checks opacity on its portable companion.
    fn client(self, fixture: &Fixture) -> thrum_asset::DevClient<super::support::Served> {
        let mut client = fixture.client();
        if self == Self::Row {
            client.retain_portable_texture(ROW);
        }
        client
    }
}

struct Drawn {
    head: thrum_asset::Head,
    scene: Scene,
}

/// The resident format each profile's texture products use.
fn format(profile: Profile) -> wgpu::TextureFormat {
    match profile {
        Astc => wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B4x4,
            channel: wgpu::AstcChannel::UnormSrgb,
        },
        Bc => wgpu::TextureFormat::Bc7RgbaUnormSrgb,
        Portable => wgpu::TextureFormat::Rgba8UnormSrgb,
    }
}

impl Drawn {
    /// The drawn placement, lease and swap all use `profile`'s products, on `device`.
    fn assert(&self, fixture: &Fixture, running: &Running, device: u64, profile: Profile) {
        let hash = |name| {
            fixture
                .hash(self.head, name, &[profile])
                .expect("cooked variant")
        };
        let stats = running.stats();
        assert_eq!(stats.drawn_device_generation, Some(device));
        assert_eq!(stats.drawn, Some(self.head.generation));
        assert_eq!(stats.drawn_placements[0].base_colour, hash(BASE));
        assert_eq!(
            stats.drawn_placements[0].detail_normal,
            Some((hash(DETAIL), profile))
        );
        assert!(
            stats.max_frame_copy_bytes <= UPLOAD_BUDGET,
            "upload cap held"
        );
        let swap = stats.swaps.last().expect("swap");
        assert_eq!(swap.texture_profile, Some(profile));
        let placements = if self.scene == Scene::Skin { 2 } else { 1 };
        assert_eq!(stats.drawn_placements.len(), placements);
        assert!(
            stats
                .drawn_placements
                .iter()
                .all(|placed| placed.base_colour == hash(BASE)),
            "every placement, skinned too, samples this device's variant"
        );
        assert_eq!(swap.base_colour_formats, vec![format(profile); placements]);
        let row = (self.scene == Scene::Row).then(|| (hash(ROW), format(profile)));
        assert_eq!(
            swap.row_base_colours,
            row.map(Some).into_iter().collect::<Vec<_>>(),
            "the row samples this device's variant"
        );
        drop(stats);
        let lent = running.lease.offered().expect("restaged lease");
        assert_eq!(lent.generation, self.head.generation);
        let leaf = &lent.products[0];
        assert_eq!((leaf.hash, leaf.profile), (hash(LEAF), profile));
        assert_eq!(leaf.device_generation, device);
    }
}

/// Replace the drawing device with `next` and destroy the old one. The returned lease must stay
/// empty until a complete set for the new device is resident.
fn replace(running: &mut Running, old: &Opened, next: &Opened) {
    let inputs = running.host.device_prepare_inputs().expect("inputs");
    let mut candidate = pollster::block_on(inputs.prepare(&next.capabilities, &next.queue, None))
        .expect("candidate");
    old.device.destroy();
    running
        .host
        .publish_device(&mut candidate)
        .expect("publish device");
    assert!(
        running.lease.offered().is_none(),
        "no old lease survives loss"
    );
}

/// Draw `frames` frames on the new device while its feed holds bytes for another device
/// generation: nothing publishes and the lease stays empty.
fn assert_refused(running: &mut Running, refused: Option<u64>, frames: usize) {
    for _ in 0..frames {
        running.frames(1);
        assert!(running.lease.offered().is_none(), "lease stays empty");
        assert_eq!(running.stats().drawn, None, "nothing old publishes");
    }
    let stats = running.stats();
    assert_eq!(stats.refused_choices.last(), Some(&refused));
    assert!(stats.errors.is_empty(), "{:?}", stats.errors);
}

/// Fetch for a device's choice at the unchanged `HEAD`.
fn fetch_for(
    client: &mut thrum_asset::DevClient<super::support::Served>,
    chosen: &ProfileChoice,
) -> RemoteGeneration {
    assert!(client.choose(chosen));
    let generation = poll(client);
    assert_eq!(generation.choice(), Some(chosen));
    generation
}

/// Draw until restaged, checking any offered lease belongs to the new device's whole set.
fn restage(running: &mut Running, device: u64, generation: u64, fresh: u64) -> u32 {
    let swaps = running.stats().swaps.len();
    let mut frames = 0;
    thrum_test_support::wait::until("complete restaging", super::support::LIMIT, || {
        running.frames(1);
        frames += 1;
        let stats = running.stats();
        let swapped = stats.swaps.len() > swaps;
        drop(stats);
        // A lease is offered only once its copies were submitted, and only for this device.
        if let Some(lent) = running.lease.offered() {
            assert_eq!(lent.generation, generation);
            assert_eq!(lent.products.len(), 1);
            assert!(lent.products.iter().all(|p| p.device_generation == device));
        }
        swapped.then_some(())
    });
    let stats = running.stats();
    assert_eq!(stats.drawn_device_generation, Some(device));
    assert_eq!(stats.drawn, Some(generation));
    let swap = stats.swaps.last().expect("swap");
    assert_eq!(
        swap.uploaded_bytes, fresh,
        "every product restaged, exactly as a fresh start uploads it"
    );
    assert!(
        stats.max_frame_copy_bytes <= UPLOAD_BUDGET,
        "{fresh} bytes restaged under the {UPLOAD_BUDGET}-byte cap; largest frame {}",
        stats.max_frame_copy_bytes
    );
    eprintln!(
        "device {device}: restaged {fresh} bytes in {} upload frames, largest {} bytes, {frames} drawn",
        swap.upload_frames, stats.max_frame_copy_bytes
    );
    frames
}

/// Bytes a fresh host uploads for this device's choice, from nothing.
fn fresh_upload(
    gpu: &thrum_test_support::Gpu,
    fixture: &Fixture,
    scene: Scene,
    compressed: bool,
    removed: F,
) -> u64 {
    let opened = open(gpu, 1, compressed, removed);
    let mut client = scene.client(fixture);
    let (_, source) = remote(fetch_for(&mut client, &choice(&opened, None)));
    let mut running = scene.host(&opened, source);
    running.until_drawn(1, fixture.original.generation);
    let stats = running.stats();
    assert_eq!(stats.swaps.len(), 1);
    stats.swaps[0].uploaded_bytes
}

pub(super) fn texture_profiles_recovery_replaces_variants_at_a_fixed_head(scene: Scene) {
    let Some(gpu) = gate("texture_profiles_recovery_replaces_variants_at_a_fixed_head") else {
        return;
    };
    let fixture = Fixture::new("texture-profiles-recovery");
    let head = fixture.original;
    let mut fixture = fixture;
    let mut drawn = Drawn { head, scene };
    let mut client = scene.client(&fixture);

    // Generation 1 samples ASTC.
    let astc_device = open(&gpu, 1, true, BC);
    let astc = choice(&astc_device, None);
    assert_eq!(astc.textures(), [Astc, Portable]);
    let (feed, source) = remote(fetch_for(&mut client, &astc));
    let mut running = scene.host(&astc_device, source);
    running.until_drawn(1, head.generation);
    drawn.assert(&fixture, &running, 1, Astc);
    // A response for generation 1 that is still in flight when its device is replaced.
    let late = fetch_for(&mut client, &astc);

    // Generation 2 samples BC. Until its own fetch arrives, the old bytes never publish.
    let bc_device = open(&gpu, 2, true, ASTC);
    replace(&mut running, &astc_device, &bc_device);
    assert_refused(&mut running, Some(1), 4);
    let bc = choice(&bc_device, None);
    assert_eq!(bc.textures(), [Bc, Portable]);
    assert!(feed.try_publish(fetch_for(&mut client, &bc)));
    assert!(
        !feed.try_publish(late),
        "the late generation 1 response is refused"
    );
    restage(
        &mut running,
        2,
        head.generation,
        fresh_upload(&gpu, &fixture, scene, true, ASTC),
    );
    drawn.assert(&fixture, &running, 2, Bc);

    // Generation 3 is prepared and abandoned: its bytes reach the feed but never draw.
    let abandoned = open(&gpu, 3, false, F::empty());
    let inputs = running.host.device_prepare_inputs().expect("inputs");
    let candidate =
        pollster::block_on(inputs.prepare(&abandoned.capabilities, &abandoned.queue, None))
            .expect("abandoned candidate");
    assert!(feed.try_publish(fetch_for(&mut client, &choice(&abandoned, None))));
    drop(candidate);
    running.frames(4);
    assert_eq!(running.stats().refused_choices.last(), Some(&Some(3)));
    drawn.assert(&fixture, &running, 2, Bc);

    // Generations 4 and 5 are portable, with equal lists; each fetches for itself.
    let portable_fresh = fresh_upload(&gpu, &fixture, scene, false, F::empty());
    let mut previous = (2, bc_device);
    // A lone placement reads the feed, whose newest fetch was for the previous fetching device.
    // A row or skin first restores the drawn set, whose fetch was for the drawing device.
    let restores = scene != Scene::Placement;
    for device in [4, 5] {
        let portable_device = open(&gpu, device, false, F::empty());
        replace(&mut running, &previous.1, &portable_device);
        let stale = if restores { previous.0 } else { device - 1 };
        assert_refused(&mut running, Some(stale), 4);
        let portable = choice(&portable_device, None);
        assert_eq!(portable.textures(), [Portable]);
        publish(&feed, fetch_for(&mut client, &portable));
        restage(&mut running, device, head.generation, portable_fresh);
        drawn.assert(&fixture, &running, device, Portable);
        previous = (device, portable_device);
    }

    // Generation 6 opens after an edit lands: its client fetches the new publication, so a row
    // or skin gives up restoring the old one and the new publication draws on the new device.
    let sixth = open(&gpu, 6, false, F::empty());
    replace(&mut running, &previous.1, &sixth);
    assert_refused(&mut running, Some(5), 4);
    let moved = fixture.republish();
    let portable = choice(&sixth, None);
    let generation = fetch_for(&mut client, &portable);
    assert_eq!(
        generation.head(),
        moved,
        "the client re-resolved the new HEAD"
    );
    publish(&feed, generation);
    restage(&mut running, 6, moved.generation, portable_fresh);
    drawn.head = moved;
    drawn.assert(&fixture, &running, 6, Portable);

    let stats = running.stats();
    assert!(stats.errors.is_empty(), "{:?}", stats.errors);
    assert_eq!(
        stats.refused_choices,
        if restores {
            [Some(1), Some(3), Some(2), Some(4), Some(5)]
        } else {
            [Some(1), Some(3), Some(3), Some(4), Some(5)]
        },
        "only active generations supplied choices"
    );
}

fn publish(feed: &RemoteFeed, generation: RemoteGeneration) {
    assert!(feed.try_publish(generation));
}

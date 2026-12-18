//! WP24.2 on Metal: at a fixed `HEAD`, a replaced device fetches and binds its own variants.
//! A late response, an abandoned candidate and a lost device never publish old bytes.

use super::support::{
    BASE, DETAIL, Fixture, LEAF, Running, UPLOAD_BUDGET, choice, config, gate, host, open, poll,
    remote,
};
use thrum_asset::{Profile, ProfileChoice, RemoteGeneration};
use thrum_asset_gpu::RemoteFeed;
use thrum_test_support::Opened;
use wgpu::Features as F;

use Profile::{AppleAstc as Astc, DesktopBc as Bc, Portable};

const ASTC: F = F::TEXTURE_COMPRESSION_ASTC;
const BC: F = F::TEXTURE_COMPRESSION_BC;

struct Drawn<'a> {
    fixture: &'a Fixture,
    head: thrum_asset::Head,
}

impl Drawn<'_> {
    /// The drawn placement, lease and swap all use `profile`'s products, on `device`.
    fn assert(&self, running: &Running, device: u64, profile: Profile) {
        let hash = |name| {
            self.fixture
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
    compressed: bool,
    removed: F,
) -> u64 {
    let opened = open(gpu, 1, compressed, removed);
    let mut client = fixture.client();
    let (_, source) = remote(fetch_for(&mut client, &choice(&opened, None)));
    let mut running = host(&opened, config(source, None), None);
    running.until_drawn(1, fixture.original.generation);
    let stats = running.stats();
    assert_eq!(stats.swaps.len(), 1);
    stats.swaps[0].uploaded_bytes
}

pub(super) fn texture_profiles_recovery_replaces_variants_at_a_fixed_head() {
    let Some(gpu) = gate("texture_profiles_recovery_replaces_variants_at_a_fixed_head") else {
        return;
    };
    let fixture = Fixture::new("texture-profiles-recovery");
    let head = fixture.original;
    let drawn = Drawn {
        fixture: &fixture,
        head,
    };
    let mut client = fixture.client();

    // Generation 1 samples ASTC.
    let astc_device = open(&gpu, 1, true, BC);
    let astc = choice(&astc_device, None);
    assert_eq!(astc.textures(), [Astc, Portable]);
    let (feed, source) = remote(fetch_for(&mut client, &astc));
    let mut running = host(&astc_device, config(source, None), None);
    running.until_drawn(1, head.generation);
    drawn.assert(&running, 1, Astc);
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
        fresh_upload(&gpu, &fixture, true, ASTC),
    );
    drawn.assert(&running, 2, Bc);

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
    drawn.assert(&running, 2, Bc);

    // Generations 4 and 5 are portable, with equal lists; each fetches for itself.
    let portable_fresh = fresh_upload(&gpu, &fixture, false, F::empty());
    let mut previous = bc_device;
    for device in [4, 5] {
        let portable_device = open(&gpu, device, false, F::empty());
        replace(&mut running, &previous, &portable_device);
        assert_refused(&mut running, Some(device - 1), 4);
        let portable = choice(&portable_device, None);
        assert_eq!(portable.textures(), [Portable]);
        publish(&feed, fetch_for(&mut client, &portable));
        restage(&mut running, device, head.generation, portable_fresh);
        drawn.assert(&running, device, Portable);
        previous = portable_device;
    }
    let stats = running.stats();
    assert!(stats.errors.is_empty(), "{:?}", stats.errors);
    assert_eq!(
        stats.refused_choices,
        [Some(1), Some(3), Some(3), Some(4)],
        "only active generations supplied choices"
    );
}

fn publish(feed: &RemoteFeed, generation: RemoteGeneration) {
    assert!(feed.try_publish(generation));
}

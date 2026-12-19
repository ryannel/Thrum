//! A shared placement detail product and atomic publication changes on Metal.

use std::{fs, path::PathBuf, sync::Mutex, time::Duration};

use super::{
    drawn_publication::{FixtureFetch, configured_host},
    static_scene::{Source, World},
};
use thrum_asset::{
    AssetStore, DevClient, Head, Ktx2, Ktx2Format, ProductBytes, Profile,
    ktx2::{HEADER_LEN, LEVEL_INDEX_LEN},
};
use thrum_asset_gpu::{
    CookedConfig, CookedDrawPath, CookedSource, CookedStats, Drawn, MeshPlacement,
    PlacementProducts, RemoteFeed, await_drawn,
};
use thrum_cook::{Cas, CookConfig, Cooker, Durability, Quality, demo};
use thrum_render::runtime::FrameHost;
use thrum_test_support::{Opened, Restriction, Scratch, wait};

const BASE: &str = "textures/base";
const DETAIL: &str = "textures/detail";
const ROCK: &str = "meshes/rock";
const UPLOAD_BUDGET: u64 = 4096;
const WAIT: Duration = Duration::from_secs(5);

struct Fixture {
    _scratch: Scratch,
    source: PathBuf,
    store: AssetStore,
    original: Head,
}

impl Fixture {
    fn new() -> Self {
        let scratch = Scratch::new("placement-detail");
        let source = scratch.join("source");
        fs::create_dir_all(source.join("meshes")).expect("mesh directory");
        fs::create_dir_all(source.join("textures")).expect("texture directory");
        demo::write_grid_gltf(&source.join("meshes"), "rock", 1, 0.0).expect("mesh");
        demo::write_checker_png(&source.join("textures/base.png"), 8, [220, 49, 25])
            .expect("base colour");
        demo::write_checker_png(
            &source.join("textures/detail.linear.png"),
            8,
            [148, 112, 253],
        )
        .expect("linear detail");
        let store = AssetStore::new(scratch.join("store"));
        let mut cooker = open_cooker(&source, &store);
        let original = cook(&mut cooker, &store);
        Self {
            _scratch: scratch,
            source,
            store,
            original,
        }
    }

    fn replacements(&self) -> (Cas, [Head; 5]) {
        let mut cooker = open_cooker(&self.source, &self.store);
        let linear = self.source.join("textures/detail.linear.png");
        let srgb = self.source.join("textures/detail.png");
        fs::remove_file(&linear).expect("remove detail");
        demo::write_checker_png(&self.source.join("textures/base.png"), 8, [27, 105, 228])
            .expect("a different base colour");
        let missing = cook(&mut cooker, &self.store);

        demo::write_checker_png(&srgb, 8, [106, 130, 253]).expect("sRGB detail");
        let srgb_head = cook(&mut cooker, &self.store);
        fs::rename(srgb, &linear).expect("restore the linear name");
        let full = cook(&mut cooker, &self.store);

        demo::write_grid_gltf(&self.source.join("meshes"), "rock", 2, 0.2).expect("edited mesh");
        demo::write_checker_png(&linear, 8, [91, 131, 247]).expect("new detail");
        let coupled = cook(&mut cooker, &self.store);
        demo::write_checker_png(&linear, 8, [119, 160, 250]).expect("detail-only edit");
        let detail_only = cook(&mut cooker, &self.store);
        drop(cooker);

        let cas = Cas::open(self.store.root(), Durability::Process).expect("store");
        let base_only = base_level_only(&cas, full);
        cas.publish(&self.original)
            .expect("start from the original publication");
        (cas, [missing, srgb_head, base_only, coupled, detail_only])
    }
}

fn open_cooker(source: &std::path::Path, store: &AssetStore) -> Cooker {
    Cooker::open(CookConfig {
        source: source.to_path_buf(),
        store: store.root().to_path_buf(),
        profiles: vec![Profile::Portable, Profile::AppleAstc],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker")
}

fn cook(cooker: &mut Cooker, store: &AssetStore) -> Head {
    assert_eq!(cooker.cook_all().expect("cook fixture").failed, []);
    store
        .read_head()
        .expect("read HEAD")
        .expect("published HEAD")
}

/// Publish a structurally valid but incomplete portable product. Copy the original 8x8
/// level and descriptor, and use only one level record. No smaller mip is present in the file.
fn base_level_only(cas: &Cas, head: Head) -> Head {
    let store = cas.store();
    let manifest = store.load_manifest(&head).expect("manifest");
    let entry = manifest
        .resolve(DETAIL, &[Profile::Portable])
        .expect("full detail");
    let full = store.map(&entry.product).expect("full bytes");
    let texture = Ktx2::open(full.clone()).expect("full KTX2");
    let base = texture.levels()[0];
    assert_eq!((base.width, base.height, texture.levels().len()), (8, 8, 4));

    let index_end = HEADER_LEN + LEVEL_INDEX_LEN;
    let dfd_offset = u32::from_le_bytes(full[48..52].try_into().expect("DFD offset")) as usize;
    let dfd_len = u32::from_le_bytes(full[52..56].try_into().expect("DFD size")) as usize;
    let dfd = &full[dfd_offset..dfd_offset + dfd_len];
    let base_offset = (index_end + dfd_len).next_multiple_of(4);
    let mut bytes = full[..index_end].to_vec();
    bytes[40..44].copy_from_slice(&1_u32.to_le_bytes());
    bytes[48..52].copy_from_slice(&u32::try_from(index_end).expect("DFD offset").to_le_bytes());
    bytes[HEADER_LEN..HEADER_LEN + 8].copy_from_slice(&(base_offset as u64).to_le_bytes());
    bytes.extend_from_slice(dfd);
    bytes.resize(base_offset, 0);
    bytes.extend_from_slice(texture.level_data(&base));
    let short = Ktx2::open(ProductBytes::copy_from(&bytes)).expect("base-only KTX2 is valid");
    assert_eq!(short.format(), Ktx2Format::Rgba8Unorm);
    assert_eq!(short.levels().len(), 1);
    assert_eq!((short.levels()[0].width, short.levels()[0].height), (8, 8));

    let hash = cas.put(&bytes).expect("write base-only product");
    let mut manifest = store.map(&head.manifest).expect("manifest bytes").to_vec();
    let offsets: Vec<_> = manifest
        .windows(entry.product.as_bytes().len())
        .enumerate()
        .filter_map(|(offset, window)| (window == entry.product.as_bytes()).then_some(offset))
        .collect();
    let &[offset] = offsets.as_slice() else {
        panic!("one detail record to replace, found {offsets:?}");
    };
    manifest[offset..offset + 32].copy_from_slice(hash.as_bytes());
    manifest[offset + 32..offset + 40].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
    let head = Head {
        manifest: cas.put(&manifest).expect("write base-only manifest"),
        ..head
    };
    assert_eq!(
        store
            .load_manifest(&head)
            .expect("valid candidate manifest")
            .resolve(DETAIL, &[Profile::Portable])
            .expect("candidate detail")
            .product,
        hash
    );
    head
}

fn open(test: &str, profile: thrum_test_support::Profile) -> Option<Opened> {
    thrum_test_support::open(
        test,
        Some(wgpu::Backend::Metal),
        profile,
        &Restriction::default(),
    )
}

fn config(source: impl Into<CookedSource>, profile: Profile, detail: bool) -> CookedConfig {
    // Separate placements request the same hash.
    let placements = [-0.8, 0.8]
        .into_iter()
        .map(|x| {
            let placed = MeshPlacement::new(ROCK, BASE).at([x, 0.0, 0.0]).on_ground();
            if detail {
                placed.detail_normal(DETAIL)
            } else {
                placed
            }
        })
        .collect();
    let mut config = CookedConfig::new(source, placements);
    config.draw_path = CookedDrawPath::Direct;
    config.texture_preference = Some(vec![profile]);
    config.upload_budget = UPLOAD_BUDGET;
    config
}

fn expected(store: &AssetStore, head: Head, profile: Profile) -> (PlacementProducts, Ktx2) {
    let manifest = store.load_manifest(&head).expect("manifest");
    let resolve = |name, profile| manifest.resolve(name, &[profile]).expect("product").product;
    let hash = resolve(DETAIL, profile);
    let texture = Ktx2::open(store.map(&hash).expect("detail bytes")).expect("detail KTX2");
    (
        PlacementProducts {
            mesh: resolve(ROCK, Profile::Portable),
            base_colour: resolve(BASE, profile),
            detail_normal: Some((hash, profile)),
            occlusion_texture: None,
        },
        texture,
    )
}

fn detail_cost(texture: &Ktx2) -> (u64, u64) {
    let format = texture.format();
    texture
        .levels()
        .iter()
        .fold((0, 0), |(bytes, staged), mip| {
            let rows = u64::from(mip.rows_per_image(format));
            (
                bytes + mip.len,
                staged + rows * u64::from(mip.bytes_per_row(format).next_multiple_of(256)),
            )
        })
}

fn assert_drawn(stats: &CookedStats, head: Head, expected: PlacementProducts, resident: u64) {
    assert_eq!(
        (stats.drawn, stats.drawn_manifest_hash),
        (Some(head.generation), Some(head.manifest))
    );
    assert_eq!(stats.drawn_placements, [expected; 2]);
    assert_eq!(stats.resident_detail_bytes, resident);
    assert_eq!(
        stats.indexed_direct_draws, 2,
        "both placements were submitted"
    );
    assert!(stats.max_frame_copy_bytes <= UPLOAD_BUDGET);
}

#[test]
fn apple_and_portable_share_one_detail_image_and_absence_costs_no_detail_upload() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    for (profile, format, device_profile) in [
        (
            Profile::AppleAstc,
            Ktx2Format::Astc4x4Unorm,
            thrum_test_support::Profile::Native,
        ),
        (
            Profile::Portable,
            Ktx2Format::Rgba8Unorm,
            thrum_test_support::Profile::Portable,
        ),
    ] {
        let Some(device) = open("placement detail profiles", device_profile) else {
            return;
        };
        let (expected, texture) = expected(store, fixture.original, profile);
        assert_eq!(texture.format(), format);
        assert_eq!(texture.levels().len(), 4);
        let last = texture.levels().last().expect("1x1 mip");
        assert_eq!((last.width, last.height), (1, 1));
        let (resident, staged) = detail_cost(&texture);
        let mut uploads = Vec::new();
        for detail in [false, true] {
            let (mut host, stats) =
                configured_host(&device, config(store.root().to_path_buf(), profile, detail));
            await_drawn(
                &mut host,
                &stats,
                Drawn::Generation(fixture.original.generation),
            )
            .expect("preload");
            let stats = stats.lock().expect("stats");
            let products = if detail {
                expected
            } else {
                PlacementProducts {
                    detail_normal: None,
                    ..expected
                }
            };
            assert_drawn(
                &stats,
                fixture.original,
                products,
                if detail { resident } else { 0 },
            );
            uploads.push(stats.swaps[0].uploaded_bytes);
        }
        assert_eq!(
            uploads[1] - uploads[0],
            staged,
            "one upload for the shared product"
        );
        println!(
            "{profile:?}: {resident} detail bytes, {staged} padded copy bytes, no detail bytes on the default binding\n{}",
            product_report(fixture.original, expected)
        );
    }
}

fn refused(
    host: &mut FrameHost<World, Source>,
    stats: &Mutex<CookedStats>,
    head: Head,
    reason: &str,
) {
    let expected = format!("generation {}: ", head.generation);
    wait::until(reason, WAIT, || {
        thrum_asset_gpu::draw_endpoint(host).expect("submit a waiting frame");
        stats
            .lock()
            .expect("stats")
            .errors
            .iter()
            .any(|error| error.starts_with(&expected) && error.contains(reason))
            .then_some(())
    });
}

fn discard_then_submit(
    host: &mut FrameHost<World, Source>,
    stats: &Mutex<CookedStats>,
    old: (Head, PlacementProducts, u64),
    new: (Head, PlacementProducts, u64),
) {
    let mut clock = Duration::ZERO;
    let mut discarded = false;
    wait::until("retry the discarded placement switch", WAIT, || {
        clock += Duration::from_millis(16);
        let advanced = host.advance(clock).expect("advance");
        if !advanced.can_acquire_serial() {
            return None;
        }
        let frame = advanced.encode_scene().expect("encode");
        assert!(frame.can_acquire_surface());
        let switch = {
            let stats = stats.lock().expect("stats");
            assert_drawn(&stats, old.0, old.1, old.2);
            stats.recorded_last_copy == Some(new.0.generation)
        };
        if switch && !discarded {
            frame.skip();
            assert_drawn(&stats.lock().expect("stats"), old.0, old.1, old.2);
            discarded = true;
            return None;
        }
        assert!(frame.submit(None).expect("submit").submitted);
        let (head, expected, bytes) = if switch { new } else { old };
        assert_drawn(&stats.lock().expect("stats"), head, expected, bytes);
        switch.then_some(())
    });
    assert!(discarded);
}

fn replacement(fetched: bool) -> Option<String> {
    let device = open(
        "placement detail replacement",
        thrum_test_support::Profile::Portable,
    )?;
    let fixture = Fixture::new();
    let (cas, [missing, srgb, base_only, coupled, detail_only]) = fixture.replacements();
    let store = &fixture.store;
    let mut client =
        DevClient::new(FixtureFetch(store.clone()), "https://fixture.test").expect("client");
    let feed = fetched.then(|| {
        RemoteFeed::new(
            pollster::block_on(client.poll())
                .expect("verified fetch")
                .expect("initial fetched publication"),
        )
    });
    let source: CookedSource = feed.as_ref().map_or_else(
        || store.root().to_path_buf().into(),
        |feed| CookedSource::Remote(feed.clone()),
    );
    let (mut host, stats) = configured_host(&device, config(source, Profile::Portable, true));
    await_drawn(
        &mut host,
        &stats,
        Drawn::Generation(fixture.original.generation),
    )
    .expect("first draw");
    let (old, texture) = expected(store, fixture.original, Profile::Portable);
    let old_resident = detail_cost(&texture).0;
    let old_pixels = host.capture_pixels().expect("original submitted pixels");
    assert_drawn(
        &stats.lock().expect("stats"),
        fixture.original,
        old,
        old_resident,
    );

    let mut publish = |head| {
        cas.publish(&head).expect("next HEAD");
        if let Some(feed) = &feed {
            let generation = pollster::block_on(client.poll())
                .expect("verified fetch")
                .expect("new fetched publication");
            assert_eq!(generation.head(), head);
            feed.publish(generation);
        }
    };
    for (head, reason) in [
        (
            missing,
            "detail normal textures/detail: unavailable; tried portable",
        ),
        (srgb, "detail requires a linear RGB 2D texture"),
        (base_only, "detail requires a complete mip chain"),
    ] {
        let candidate_base = store
            .load_manifest(&head)
            .expect("candidate manifest")
            .resolve(BASE, &[Profile::Portable])
            .expect("candidate base colour")
            .product;
        assert_ne!(candidate_base, old.base_colour);
        publish(head);
        refused(&mut host, &stats, head, reason);
        assert_eq!(
            host.capture_pixels().expect("post-refusal pixels"),
            old_pixels
        );
        let stats = stats.lock().expect("stats");
        assert_drawn(&stats, fixture.original, old, old_resident);
        assert_eq!(stats.swaps.len(), 1);
        assert_eq!(
            stats.last_frame_copy_bytes, 0,
            "no candidate bytes reached staging"
        );
    }

    let (new, texture) = expected(store, coupled, Profile::Portable);
    let new_resident = detail_cost(&texture).0;
    assert_ne!(new.mesh, old.mesh);
    assert_ne!(new.base_colour, old.base_colour);
    assert_ne!(new.detail_normal, old.detail_normal);
    publish(coupled);
    discard_then_submit(
        &mut host,
        &stats,
        (fixture.original, old, old_resident),
        (coupled, new, new_resident),
    );
    assert_ne!(
        host.capture_pixels().expect("corrected submitted pixels"),
        old_pixels
    );

    let (edited, texture) = expected(store, detail_only, Profile::Portable);
    assert_eq!(
        (edited.mesh, edited.base_colour),
        (new.mesh, new.base_colour)
    );
    assert_ne!(edited.detail_normal, new.detail_normal);
    publish(detail_only);
    await_drawn(&mut host, &stats, Drawn::Generation(detail_only.generation))
        .expect("draw the detail-only edit");
    let stats = stats.lock().expect("stats");
    let (resident, staged) = detail_cost(&texture);
    assert_drawn(&stats, detail_only, edited, resident);
    assert_eq!(
        stats.swaps.last().expect("detail-only swap").uploaded_bytes,
        staged
    );
    Some(format!(
        "Refused missing, sRGB and base-level-only detail without changing pixels. Discarded and retried the coupled switch. Detail-only edit spent {staged} copy bytes.\n{}\n{}\n{}",
        product_report(fixture.original, old),
        product_report(coupled, new),
        product_report(detail_only, edited),
    ))
}

fn product_report(head: Head, products: PlacementProducts) -> String {
    let (detail, profile) = products.detail_normal.expect("requested detail");
    format!(
        "generation {} manifest {} mesh {} base {} detail {} ({})",
        head.generation,
        head.manifest,
        products.mesh,
        products.base_colour,
        detail,
        profile.name()
    )
}

/// Mapped and fetched sources in one device case.
#[test]
fn mapped_and_fetched_replacements_refuse_incomplete_detail_and_switch_atomically() {
    if let Some(report) = replacement(false) {
        println!("Mapped: {report}");
    }
    if let Some(report) = replacement(true) {
        println!("Fetched: {report}");
    }
}

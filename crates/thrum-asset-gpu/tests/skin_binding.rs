use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use thrum_asset::{
    AssetStore, ContentHash, Head, Profile,
    layout::{ContainerHeader, ManifestMeta, ManifestRecord, Section, manifest_tag},
};
use thrum_asset_gpu::{
    AnimationSample, CookedMaterial, CookedStats, Drawn, await_drawn, draw_endpoint,
};
use thrum_cook::{Cas, Durability};
use thrum_test_support::{Scratch, wait};

use super::skin_fixture as fixture;

#[test]
fn skin_binding_rejects_reordered_clip_and_out_of_range_skin_then_recovers_original() {
    let Some(gpu) = fixture::open("skin binding resident retention") else {
        return;
    };
    let scratch = Scratch::new("skin-binding");
    let source = fixture::source();
    let (store, good) = fixture::cook(&scratch, &source);
    let rest = Arc::new(Mutex::new(AnimationSample {
        blend: 0.0,
        ..Default::default()
    }));
    let flex = Arc::new(Mutex::new(AnimationSample {
        clip_seconds: 0.5,
        ..Default::default()
    }));
    let placements = [
        ([-0.40, 0.31, 0.0], Arc::clone(&rest)),
        ([0.22, -0.31, 0.0], Arc::clone(&flex)),
    ];
    let (mut host, stats) = fixture::host(&gpu, store.root().to_path_buf(), &placements, true);
    await_drawn(&mut host, &stats, Drawn::Generation(good.generation)).expect("original draw");
    let baseline = host.capture_pixels().expect("two distinct poses");
    assert_pose_pixels(&baseline);
    {
        let stats = stats.lock().expect("stats");
        assert_eq!(
            stats.indexed_direct_draws, 1,
            "static neighbour draws on its own path"
        );
        assert_eq!((stats.animation.instances, stats.animation.joints), (2, 24));
    }
    let reordered = Scratch::new("reordered-clip");
    // Only sibling identities change order. Parentage, inverse binds, poses and lengths are equal.
    let reordered_source = source
        .replace("fixed-0", "fixed-temp")
        .replace("fixed-1\"", "fixed-0\"")
        .replace("fixed-temp", "fixed-1");
    let (alternate, alternate_head) = fixture::cook(&reordered, &reordered_source);
    let clip = product(&alternate, alternate_head, "strip/clip");
    publish_replacement(&store, good, 2, "strip/clip", &clip);
    refused(
        &mut host,
        &stats,
        good,
        1,
        "clip skeleton binding",
        &baseline,
    );

    let mut skin = product(&store, good, "strip/skin");
    let vertices = section(&skin, *b"VERT");
    skin[vertices + 32..vertices + 36].copy_from_slice(&12_u32.to_le_bytes());
    publish_replacement(&store, good, 3, "strip/skin", &skin);
    refused(
        &mut host,
        &stats,
        good,
        2,
        "skin influence outside the selected palette",
        &baseline,
    );

    let (_device, queue, caps) = gpu
        .gpu
        .fresh_adapter()
        .device_with_hardware(
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
            2,
            &[],
        )
        .expect("replacement device");
    let inputs = host.device_prepare_inputs().expect("retained inputs");
    let profile = thrum_render::present::SurfaceProfile {
        format: wgpu::TextureFormat::Bgra8Unorm,
        extent: fixture::EXTENT,
    };
    let mut candidate = pollster::block_on(inputs.prepare(&caps, &queue, Some(profile)))
        .expect("replacement preparation");
    host.publish_device(&mut candidate).expect("replace");
    wait::until("recovered first good draw", Duration::from_secs(3), || {
        draw_endpoint(&mut host).expect("replacement draws");
        let stats = stats.lock().expect("stats");
        (stats.drawn_device_generation == Some(2) && stats.drawn == Some(good.generation))
            .then_some(())
    });
    let restored = host.capture_pixels().expect("restored distinct poses");
    assert_pose_pixels(&restored);
    assert_eq!(
        stats.lock().expect("stats").drawn_device_generation,
        Some(2)
    );
}

fn assert_pose_pixels(image: &[u8]) {
    let point = |p: glam::Vec3| {
        let projected = fixture::pixel(p);
        pixel(image, projected)
    };
    let rest = point(glam::Vec3::new(0.10, 0.51, 0.0));
    let flex = point(glam::Vec3::new(0.632, 0.102, 0.0));
    let missing = point(glam::Vec3::new(0.72, -0.11, 0.0));
    assert_ne!(
        rest, missing,
        "the first instance retains the straight limb"
    );
    assert_ne!(flex, missing, "the second instance draws its bent limb");
}

#[test]
fn rigid_relief_draws_with_independently_posed_skins() {
    let Some(gpu) = fixture::open("rigid relief beside animated skins") else {
        return;
    };
    let scratch = Scratch::new("mixed-rigid-and-skin");
    fixture::cook(&scratch, &fixture::source());
    thrum_cook::demo::write_checker_png(
        &scratch.join("assets/normal.linear.png"),
        1,
        [42, 153, 216],
    )
    .expect("linear normal");
    let (store, good) = fixture::cook_current(&scratch);
    let poses = [
        (
            [-0.40, 0.31, 0.0],
            Arc::new(Mutex::new(AnimationSample {
                blend: 0.0,
                ..Default::default()
            })),
        ),
        (
            [0.22, -0.31, 0.0],
            Arc::new(Mutex::new(AnimationSample {
                clip_seconds: 0.5,
                ..Default::default()
            })),
        ),
    ];
    let capture = |strength| {
        let floor = fixture::ground()
            .scale(0.3)
            .at([-0.45, -0.65, 0.0])
            .material(CookedMaterial {
                base_colour: [0.06, 0.05, 0.04, 1.0],
                roughness: 1.0,
                metalness: 0.0,
            })
            .detail_normal("normal")
            .detail_relief(1.0, strength);
        let (mut host, stats) = fixture::host_with_mesh(
            &gpu,
            store.root().to_path_buf(),
            &poses,
            Some(floor),
            None,
            true,
        );
        await_drawn(&mut host, &stats, Drawn::Generation(good.generation)).expect("mixed draw");
        let image = host.capture_pixels().expect("submitted mixed draw");
        assert_pose_pixels(&image);
        let stats = stats.lock().expect("stats");
        assert_eq!(stats.indexed_direct_draws, 1);
        assert_eq!((stats.animation.instances, stats.animation.joints), (2, 24));
        image
    };
    let neutral = capture(0.0);
    let detailed = capture(1.0);
    let floor = fixture::pixel(glam::Vec3::new(-0.45, -0.65, 0.0));
    assert_ne!(pixel(&neutral, floor), pixel(&detailed, floor));
    for point in [
        glam::Vec3::new(0.10, 0.51, 0.0),
        glam::Vec3::new(0.632, 0.102, 0.0),
    ] {
        let projected = fixture::pixel(point);
        assert_eq!(pixel(&neutral, projected), pixel(&detailed, projected));
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "assertion points project inside the fixture extent"
)]
fn pixel(image: &[u8], p: glam::Vec2) -> [u8; 3] {
    let offset = 4 * (p.y as usize * fixture::EXTENT[0] as usize + p.x as usize);
    image[offset..offset + 3].try_into().expect("texel")
}

#[test]
fn skin_detail_is_bound_and_refused_updates_keep_the_drawn_generation() {
    let Some(gpu) = fixture::open("skin detail normal publication") else {
        return;
    };
    let scratch = Scratch::new("skin-detail");
    fixture::cook(&scratch, &fixture::source());
    let linear = scratch.join("assets/normal.linear.png");
    thrum_cook::demo::write_checker_png(&linear, 4, [42, 153, 216]).expect("linear normal");
    let (store, good) = fixture::cook_current(&scratch);
    let poses = [
        (
            [-0.40, 0.31, 0.0],
            Arc::new(Mutex::new(AnimationSample {
                blend: 0.0,
                ..Default::default()
            })),
        ),
        (
            [0.22, -0.31, 0.0],
            Arc::new(Mutex::new(AnimationSample {
                clip_seconds: 0.5,
                ..Default::default()
            })),
        ),
    ];
    let (mut host, stats) = fixture::host_detail(
        &gpu,
        store.root().to_path_buf(),
        &poses,
        false,
        Some("normal"),
        false,
    );
    await_drawn(&mut host, &stats, Drawn::Generation(good.generation)).expect("valid detail draw");
    let baseline = host.capture_pixels().expect("draw with first normal");
    let detail = |head: Head| {
        let manifest = store.load_manifest(&head).expect("cooked manifest");
        let entry = manifest
            .resolve("normal", &[Profile::Portable])
            .expect("normal product");
        (entry.product, entry.profile)
    };
    let bound = |head: Head| {
        let stats = stats.lock().expect("stats");
        assert_eq!(stats.drawn_placements.len(), 2);
        assert!(
            stats
                .drawn_placements
                .iter()
                .all(|draw| draw.detail_normal == Some(detail(head)))
        );
        assert!(stats.resident_detail_bytes > 0);
    };
    bound(good);

    fs::remove_file(&linear).expect("remove requested normal");
    let (_, missing) = fixture::cook_current(&scratch);
    assert_ne!(good, missing, "missing normal was published");
    refused(
        &mut host,
        &stats,
        good,
        1,
        "detail normal normal",
        &baseline,
    );

    let srgb = scratch.join("assets/normal.png");
    thrum_cook::demo::write_checker_png(&srgb, 4, [219, 118, 216]).expect("sRGB impostor");
    let (_, invalid) = fixture::cook_current(&scratch);
    assert_ne!(missing, invalid, "invalid normal was published");
    refused(
        &mut host,
        &stats,
        good,
        2,
        "detail requires a linear RGB",
        &baseline,
    );

    fs::rename(srgb, linear).expect("restore as linear with different normal");
    let (_, replacement) = fixture::cook_current(&scratch);
    await_drawn(&mut host, &stats, Drawn::Generation(replacement.generation))
        .expect("new valid detail");
    assert_ne!(detail(good), detail(replacement));
    bound(replacement);
}

#[test]
fn skin_admits_reachable_off_camera_shadow_and_skips_laterally_disjoint_casters() {
    let Some(gpu) = fixture::open("animated shadow receiver selection") else {
        return;
    };
    let scratch = Scratch::new("skin-shadow");
    let (store, good) = fixture::cook(&scratch, &fixture::source());
    let driver = Arc::new(Mutex::new(AnimationSample {
        translation: [0.0, 12.0, 9.0],
        ..Default::default()
    }));
    let (mut host, stats) = fixture::host_detail(
        &gpu,
        store.root().to_path_buf(),
        &[([0.0; 3], Arc::clone(&driver))],
        false,
        None,
        true,
    );
    await_drawn(&mut host, &stats, Drawn::Generation(good.generation)).expect("load");
    #[cfg(feature = "draw-probe")]
    let mut shadow_depth = Vec::new();
    for (x, time, casts, expected) in [
        (0.0, 0.35, true, true),
        (15.0, 0.5, true, false),
        (-15.0, 0.65, true, false),
        (5000.0, 0.7, true, false),
        (0.0, 0.8, true, true),
        (0.0, 0.9, false, false),
    ] {
        {
            let mut sample = driver.lock().expect("driver");
            sample.translation[0] = x;
            sample.clip_seconds = time;
            sample.casts_shadows = casts;
        }
        #[cfg(not(feature = "draw-probe"))]
        draw_endpoint(&mut host).expect("submit caster probe");
        #[cfg(feature = "draw-probe")]
        wait::until("submit caster probe", Duration::from_secs(2), || {
            let frame = host.advance(Duration::from_secs(3)).expect("advance");
            if !frame.can_acquire_serial() {
                return None;
            }
            let frame = frame.encode_scene().expect("encode");
            if !frame.can_acquire_surface() {
                return None;
            }
            frame.submit(None).expect("submit").submitted.then_some(())
        });
        let stats = stats.lock().expect("stats");
        assert_eq!(
            (
                stats.animation.main_instances,
                stats.animation.secondary_instances
            ),
            (0, 0)
        );
        assert_eq!(
            stats.animation.sampled_joints,
            if expected { 12 } else { 0 },
            "caster x={x}, sample={time}"
        );
        assert_eq!(stats.animation.palette_bytes > 0, expected);
        drop(stats);
        #[cfg(feature = "draw-probe")]
        if expected || !casts {
            let map = host
                .submitted_shadow_witness()
                .expect("cascade depth image");
            shadow_depth.push(thrum_test_support::readback::texture(
                &gpu.device,
                &gpu.queue,
                map,
                thrum_test_support::readback::Mip::layer(0, 0),
                ..,
            ));
        }
    }
    #[cfg(feature = "draw-probe")]
    {
        let [reach, bend, unshadowed] = shadow_depth.as_slice() else {
            panic!("two off-camera caster poses and a no-shadow control");
        };
        assert!(
            unshadowed.iter().all(|&byte| byte == 0),
            "the no-caster map stays clear"
        );
        assert!(
            reach != unshadowed && bend != unshadowed,
            "the caster writes shadow depth"
        );
        assert!(reach != bend, "bending changes submitted caster depth");
    }
}

fn refused(
    host: &mut fixture::Host,
    stats: &Mutex<CookedStats>,
    good: Head,
    count: u64,
    reason: &str,
    baseline: &[u8],
) {
    wait::until("skin admission refusal", Duration::from_secs(2), || {
        draw_endpoint(host).expect("keep rendering");
        let stats = stats.lock().expect("stats");
        assert_eq!(
            (stats.drawn, stats.drawn_manifest_hash),
            (Some(good.generation), Some(good.manifest))
        );
        (stats.failures >= count).then(|| {
            assert!(
                stats.errors.last().expect("refusal").contains(reason),
                "{:?}",
                stats.errors
            );
        })
    });
    let pixels = host.capture_pixels().expect("retained draw");
    assert_pose_pixels(&pixels);
    assert_eq!(
        pixels, baseline,
        "refusal leaves the old geometry and poses drawing"
    );
}

fn section(bytes: &[u8], tag: [u8; 4]) -> usize {
    let header_size = size_of::<ContainerHeader>();
    let header: ContainerHeader = bytemuck::pod_read_unaligned(&bytes[..header_size]);
    bytes[header_size..]
        .as_chunks::<{ size_of::<Section>() }>()
        .0
        .iter()
        .take(header.section_count as usize)
        .map(|bytes| bytemuck::pod_read_unaligned::<Section>(bytes))
        .find(|section| section.tag == tag)
        .map(|section| usize::try_from(section.offset).expect("size"))
        .expect("fixture section")
}

fn product(store: &AssetStore, head: Head, name: &str) -> Vec<u8> {
    let manifest = thrum_asset::Manifest::parse(store.map(&head.manifest).expect("manifest bytes"))
        .expect("manifest");
    let entry = manifest.resolve(name, &[Profile::Portable]).expect("entry");
    store.map(&entry.product).expect("product").to_vec()
}

fn publish_replacement(store: &AssetStore, good: Head, generation: u64, name: &str, bytes: &[u8]) {
    let cas = Cas::open(store.root().to_path_buf(), Durability::Process).expect("CAS");
    let product = cas.put(bytes).expect("replacement product");
    let mut manifest = store.map(&good.manifest).expect("manifest bytes").to_vec();
    let meta = section(&manifest, manifest_tag::META);
    let mut info: ManifestMeta =
        bytemuck::pod_read_unaligned(&manifest[meta..meta + size_of::<ManifestMeta>()]);
    info.generation = generation;
    manifest[meta..meta + size_of::<ManifestMeta>()].copy_from_slice(bytemuck::bytes_of(&info));
    let start = section(&manifest, manifest_tag::ENTRIES);
    let key = ContentHash::of(name.as_bytes()).prefix_u64();
    let mut found = false;
    for record in manifest[start..]
        .as_chunks_mut::<{ size_of::<ManifestRecord>() }>()
        .0
        .iter_mut()
        .take(info.entry_count as usize)
    {
        let mut entry: ManifestRecord = bytemuck::pod_read_unaligned(record);
        if entry.name_key == key {
            entry.product = *product.as_bytes();
            entry.byte_len = bytes.len() as u64;
            record.copy_from_slice(bytemuck::bytes_of(&entry));
            found = true;
        }
    }
    assert!(found, "fixture binding replaced");
    let hash = cas.put(&manifest).expect("new manifest");
    cas.publish(&Head {
        generation,
        manifest: hash,
        ..good
    })
    .expect("publish candidate");
}

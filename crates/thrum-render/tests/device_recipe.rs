//! Device request profiles and restrictions on Apple's Metal adapter.

#[test]
fn native_portable_and_restricted_devices_on_metal() {
    use thrum_render::capabilities::{
        DeviceCapabilities, DeviceProfile, DeviceRecipe, DeviceRestriction,
        FIRST_DEVICE_GENERATION, HardwareLaunchError,
    };

    let Some(gpu) = thrum_test_support::gpu(
        "native_portable_and_restricted_devices_on_metal",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    pollster::block_on(async {
        // Exercise the shell entry point after the gate has admitted the target backend.
        let instance = &gpu.instance;
        let native = DeviceRecipe::default().open(instance, None).await.unwrap();
        let content = DeviceCapabilities::requested_content_features(&native.adapter);
        assert_eq!(native.capabilities.adapter().backend, wgpu::Backend::Metal);
        assert!(native.capabilities.features().contains(content));
        assert!(
            native
                .capabilities
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC)
        );
        assert_eq!(native.capabilities.limits(), &native.adapter.limits());
        assert_eq!(native.capabilities.generation(), FIRST_DEVICE_GENERATION);
        assert_eq!(native.watch.generation, FIRST_DEVICE_GENERATION);
        eprintln!(
            "{} native content {content:?}; limits {:?}",
            native.capabilities.adapter().name,
            native.capabilities.limits()
        );

        let portable = DeviceRecipe {
            profile: DeviceProfile::Portable,
            ..Default::default()
        };
        let browser_request = portable.open(instance, None).await.unwrap();
        assert_eq!(
            browser_request.capabilities.limits(),
            &wgpu::Limits::default()
        );
        assert_eq!(
            browser_request.capabilities.features(),
            DeviceCapabilities::requested_timing_features(&browser_request.adapter)
        );

        let limits = wgpu::Limits {
            max_storage_buffers_per_shader_stage: 7,
            ..Default::default()
        };
        let restricted = DeviceRecipe {
            restriction: Some(&DeviceRestriction {
                limits: Some(limits.clone()),
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            }),
            ..portable
        }
        .open(instance, None)
        .await
        .unwrap();
        assert_eq!(restricted.capabilities.limits(), &limits);
        assert!(restricted.capabilities.features().is_empty());

        for restriction in [
            DeviceRestriction {
                features: Some(wgpu::Features::TEXTURE_COMPRESSION_ASTC),
                ..Default::default()
            },
            DeviceRestriction {
                limits: Some(wgpu::Limits {
                    max_storage_buffers_per_shader_stage: wgpu::Limits::default()
                        .max_storage_buffers_per_shader_stage
                        + 1,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ] {
            let result = DeviceRecipe {
                restriction: Some(&restriction),
                ..portable
            }
            .open(instance, None)
            .await;
            assert!(matches!(
                result,
                Err(HardwareLaunchError::InvalidRestriction)
            ));
        }
    });
}

/// WP24: a portable request opts into the adapter's 2D compression, and optional compression
/// alone never prevents opening.
#[test]
fn texture_compression_option_on_metal_and_one_clean_retry() {
    use std::cell::RefCell;
    use thrum_render::capabilities::{
        DeviceProfile, DeviceRecipe, DeviceRestriction, HardwareLaunchError,
        PORTABLE_TEXTURE_COMPRESSION,
    };
    use wgpu::Features as F;

    let Some(gpu) = thrum_test_support::gpu(
        "texture_compression_option_on_metal_and_one_clean_retry",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    let offered = gpu.adapter.features();
    assert!(
        offered.contains(PORTABLE_TEXTURE_COMPRESSION),
        "this Mac offers ASTC and BC: {offered:?}"
    );
    let open = |recipe: &DeviceRecipe<'_>,
                adjust: &dyn Fn(&mut wgpu::DeviceDescriptor<'static>)| {
        let mut admitted = Some(gpu.adapter.clone());
        pollster::block_on(recipe.open_from(
            async || {
                match admitted.take() {
                    Some(adapter) => Ok(adapter),
                    None => {
                        gpu.instance
                            .request_adapter(&wgpu::RequestAdapterOptions::default())
                            .await
                    }
                }
            },
            |_| {},
            adjust,
        ))
    };
    let timing = offered & (F::TIMESTAMP_QUERY | F::MAPPABLE_PRIMARY_BUFFERS);
    for (compressed_textures, restriction, expected) in [
        (false, DeviceRestriction::default(), timing),
        (
            true,
            DeviceRestriction::default(),
            timing | PORTABLE_TEXTURE_COMPRESSION,
        ),
        (
            true,
            DeviceRestriction {
                remove_features: F::TEXTURE_COMPRESSION_ASTC,
                ..Default::default()
            },
            timing | F::TEXTURE_COMPRESSION_BC,
        ),
        (
            true,
            DeviceRestriction {
                features: Some(F::TEXTURE_COMPRESSION_ASTC),
                ..Default::default()
            },
            F::TEXTURE_COMPRESSION_ASTC,
        ),
    ] {
        let opened = open(
            &DeviceRecipe {
                profile: DeviceProfile::Portable,
                compressed_textures,
                restriction: Some(&restriction),
                ..Default::default()
            },
            &|_| {},
        )
        .expect("portable device");
        assert_eq!(opened.capabilities.features(), expected);
        assert_eq!(opened.device.features(), expected);
        assert_eq!(opened.capabilities.limits(), &wgpu::Limits::default());
    }

    // Two flags this adapter cannot grant, one for each attempt, so the reported failure names
    // the attempt it came from.
    let mut unsupported = (F::all() - offered)
        .iter_names()
        .filter(|(name, _)| !name.starts_with("EXPERIMENTAL"))
        .map(|(_, flag)| flag);
    let (first, second) = (
        unsupported.next().expect("an unsupported flag"),
        unsupported.next().expect("a second unsupported flag"),
    );
    let attempts = RefCell::new(Vec::new());
    let fail_compressed = |descriptor: &mut wgpu::DeviceDescriptor<'static>| {
        let compressed = descriptor
            .required_features
            .intersects(PORTABLE_TEXTURE_COMPRESSION);
        attempts.borrow_mut().push(descriptor.required_features);
        if compressed {
            descriptor.required_features |= first;
        }
    };
    let portable = DeviceRecipe {
        profile: DeviceProfile::Portable,
        compressed_textures: true,
        ..Default::default()
    };
    let opened = open(&portable, &fail_compressed).expect("clean portable retry");
    assert_eq!(
        opened.capabilities.features(),
        timing,
        "nothing attempted is advertised"
    );
    assert_eq!(
        attempts.take(),
        [timing | PORTABLE_TEXTURE_COMPRESSION, timing],
        "one compressed attempt, then one clean one"
    );

    let fail_both = |descriptor: &mut wgpu::DeviceDescriptor<'static>| {
        let compressed = descriptor
            .required_features
            .intersects(PORTABLE_TEXTURE_COMPRESSION);
        descriptor.required_features |= if compressed { first } else { second };
    };
    let error = open(&portable, &fail_both)
        .err()
        .expect("both attempts fail");
    let HardwareLaunchError::Device { source, .. } = &error else {
        panic!("device failure expected: {error}");
    };
    let message = format!("{source:?}");
    assert!(
        message.contains(&format!("{first:?}")) && !message.contains(&format!("{second:?}")),
        "the original failure is reported: {message}"
    );

    // Without the option no clean retry is made.
    let plain = DeviceRecipe {
        profile: DeviceProfile::Portable,
        ..Default::default()
    };
    let count = RefCell::new(0);
    let refused = open(&plain, &|descriptor| {
        *count.borrow_mut() += 1;
        descriptor.required_features |= first;
    });
    assert!(refused.is_err());
    assert_eq!(count.take(), 1);
}

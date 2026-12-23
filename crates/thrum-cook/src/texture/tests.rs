use super::*;
use std::error::Error;

#[test]
fn image_import_failure_keeps_the_real_decoder_error() {
    let Err(error) = prepare_texture(b"not an image", false, false) else {
        panic!("invalid encoded image");
    };
    assert!(matches!(error, CookError::ImageImport(_)));
    let source = error.source().expect("decoder source");
    assert!(matches!(
        source.downcast_ref::<image::ImageError>(),
        Some(image::ImageError::Unsupported(_))
    ));
}

#[test]
fn astc_adapter_keeps_the_upstream_code_that_does_not_implement_error() {
    let Err(code) = astcenc_rs::ConfigBuilder::new()
        .with_block_size(astcenc_rs::Extents::new(3, 3))
        .build()
    else {
        panic!("unsupported ASTC block size");
    };
    let error = CookError::TextureEncode(crate::TextureEncodeError::Astc(code));
    let source = error
        .source()
        .expect("typed encoder source")
        .downcast_ref::<crate::TextureEncodeError>()
        .expect("encoder adapter");
    assert_eq!(
        *source,
        crate::TextureEncodeError::Astc(astcenc_rs::Error::BadBlockSize)
    );
}

#[test]
fn cutout_mips_keep_half_alpha_coverage_when_possible() {
    let bytes = |alphas: &[u8]| alphas.iter().flat_map(|&alpha| [0, 0, 0, alpha]).collect();
    let mut mips = [
        (4, 2, bytes(&[255, 0, 255, 0, 255, 0, 255, 0])),
        (2, 1, bytes(&[140, 110])),
        (1, 1, bytes(&[110])),
    ];
    preserve_cutout_coverage(&mut mips, 128);
    assert_eq!(
        mips[1]
            .2
            .iter()
            .skip(3)
            .step_by(4)
            .filter(|&&alpha| alpha >= 128)
            .count(),
        1
    );
    assert_eq!(mips[0].2[3], 255);
    assert_eq!(mips[0].2[7], 0);
}

/// Relief of every direction survives each ASTC quality, and mips record the tilt they lose.
#[test]
fn a_normal_map_keeps_its_directions_in_every_astc_quality() {
    use astcenc_rs::{ConfigBuilder, Context, Extents, Image, Swizzle};
    const SIDE: u32 = 64;
    let dome = image::RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let at = |texel: u32| (texel as f32 + 0.5) / 32.0 - 1.0;
        let (right, down) = (at(x), at(y));
        let height = (1.0 - right * right - down * down).max(0.4).sqrt();
        image::Rgba(crate::demo::normal_texel(right / height, -down / height))
    });
    let mips = normal_mips(&dome).levels;
    let (_, _, texels) = &mips[0];
    for preset in [astcenc_rs::PRESET_FAST, astcenc_rs::PRESET_THOROUGH] {
        let blocks = compress_astc(SIDE, SIDE, texels, true, preset).expect("encode");
        let mut decoder = ConfigBuilder::new()
            .with_profile(astcenc_rs::Profile::LdrRgba)
            .with_block_size(Extents::new(4, 4))
            .with_preset(preset)
            .build()
            .and_then(|config| Context::with_threads(1, config))
            .expect("decoder");
        let decoded: Image<Vec<Vec<u8>>> = decoder
            .decompress(&blocks, Extents::new(SIDE, SIDE), Swizzle::rgba())
            .expect("decode");
        let worst = decoded.data[0]
            .iter()
            .zip(texels)
            .map(|(decoded, texel)| decoded.abs_diff(*texel))
            .max();
        assert!(worst <= Some(16), "{preset:?} is off by {worst:?}");
    }

    let lost = |level: usize| 255 - mips[level].2[3];
    assert_eq!(lost(0), 0, "the author's own texels lose nothing");
    assert!(
        lost(mips.len() - 1) > 100,
        "a whole dome in one texel is rough"
    );
}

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

use thrum_link::picture::{base64, png};

#[test]
fn a_submitted_picture_keeps_its_pixels_including_transparent_rgb() {
    let rgba = [0, 2, 4, 0, 4, 7, 0, 255, 0, 2, 4, 0, 83, 54, 7, 32];
    let encoded = png(&rgba, [2, 2]).unwrap();
    let image = image::load_from_memory(&encoded).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (2, 2));
    assert_eq!(image.into_raw(), rgba);
    let sea = [27, 55, 79, 255].repeat(960 * 540);
    assert!(png(&sea, [960, 540]).unwrap().len() < 64 * 1024);
    assert!(png(&rgba, [3, 2]).is_err());
}

#[test]
fn an_opaque_picture_is_sent_without_its_alpha() {
    let rgba: Vec<u8> = (0..64 * 48_u32)
        .flat_map(|at| [(at % 251) as u8, (at / 7 % 256) as u8, 9, 255])
        .collect();
    let encoded = png(&rgba, [64, 48]).unwrap();
    let image = image::load_from_memory(&encoded).unwrap();
    assert_eq!(image.color(), image::ColorType::Rgb8);
    assert_eq!(image.to_rgba8().into_raw(), rgba);
}

#[test]
fn base64_keeps_the_standard_alphabet_and_padding() {
    for (bytes, encoded) in [
        (b"".as_slice(), ""),
        (b"f".as_slice(), "Zg=="),
        (b"fo".as_slice(), "Zm8="),
        (b"foo".as_slice(), "Zm9v"),
        (b"foobar".as_slice(), "Zm9vYmFy"),
        (&[0xfb, 0xff, 0xff], "+///"),
    ] {
        assert_eq!(base64(bytes), encoded);
    }
}

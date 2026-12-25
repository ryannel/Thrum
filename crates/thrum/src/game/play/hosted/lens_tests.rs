//! What a lens does to a submitted picture, held against the rays of the camera behind it.
#[cfg(target_os = "macos")]
mod metal;

#[cfg(target_os = "macos")]
#[test]
fn a_ray_through_a_bent_picture_lands_on_what_it_covers() -> metal::Outcome {
    metal::bent_and_darkened()
}

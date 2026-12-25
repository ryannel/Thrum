//! A tool asks for pixels of real pictures, over its link, and is told what the game put there.
#[cfg(target_os = "macos")]
mod metal;

#[cfg(target_os = "macos")]
#[test]
fn a_pixel_names_what_drew_it_in_2d() -> metal::Outcome {
    metal::flat()
}

#[cfg(target_os = "macos")]
#[test]
fn a_pixel_names_what_drew_it_in_3d() -> metal::Outcome {
    metal::solid()
}

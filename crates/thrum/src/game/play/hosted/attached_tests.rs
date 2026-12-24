//! A thing attached to another is drawn on it, turned and moved with it, and a picture's work
//! follows what moved.
#[cfg(target_os = "macos")]
mod metal;

#[cfg(target_os = "macos")]
#[test]
#[ignore = "device: reads submitted Metal pixels of attached shapes"]
fn parts_on_metal() -> metal::Outcome {
    metal::parts()
}

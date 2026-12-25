//! Measurements are over exactly the two image attachments returned by T2.
use crate::Result;
use crate::fs;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Write as _},
    path::{Path, PathBuf},
};

fn bytes(picture: &Value) -> Result<Vec<u8>> {
    Ok(STANDARD.decode(picture["png"].as_str().ok_or("missing submitted PNG")?)?)
}

fn rgba(picture: &mut Value) -> Result<image::RgbaImage> {
    let bytes = bytes(picture)?;
    picture["sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.into_rgba8();
    if picture["extent"] != json!([image.width(), image.height()]) {
        return Err("T2 PNG and declared extent disagree".into());
    }
    Ok(image)
}

pub(super) fn pair(mut before: Value, mut after: Value) -> Result<Value> {
    if !matches!((before["submission"].as_u64(), after["submission"].as_u64()),(Some(a),Some(b)) if a<b)
    {
        return Err("T2 pair is missing ordered submission IDs".into());
    }
    if before["device_generation"].as_u64().is_none()
        || before["device_generation"] != after["device_generation"]
    {
        return Err("trace pair changed device or lacks a device generation".into());
    }
    let a = rgba(&mut before)?;
    let b = rgba(&mut after)?;
    if a.dimensions() != b.dimensions() {
        return Err("trace pair changed viewport".into());
    }
    let mut count = 0_u32;
    let mut max_delta = 0;
    let mut min = [a.width(), a.height()];
    let mut max = [0, 0];
    for ((x, y, p), q) in a.enumerate_pixels().zip(b.pixels()) {
        if p == q {
            continue;
        }
        count += 1;
        for (lhs, rhs) in p.0.into_iter().zip(q.0) {
            max_delta = max_delta.max(lhs.abs_diff(rhs));
        }
        min[0] = min[0].min(x);
        min[1] = min[1].min(y);
        max[0] = max[0].max(x);
        max[1] = max[1].max(y);
    }
    let bounds = (count > 0).then_some([min[0], min[1], max[0], max[1]]);
    let mut result = json!({
        "changed_pixels":count,
        "changed_fraction":f64::from(count)/(f64::from(a.width())*f64::from(a.height())),
        "max_channel_delta":max_delta,"bounds":bounds,
    });
    result["before"] = before;
    result["after"] = after;
    Ok(result)
}

// A second probe of the same tick may have different pixels. Preserve the
// paths returned for the first probe and reuse identical submissions.
fn save(directory: &Path, frame: &Value) -> Result<PathBuf> {
    let data = bytes(frame)?;
    let tick = frame["newer_tick"].as_u64().ok_or("missing frame tick")?;
    let hash = frame["sha256"].as_str().ok_or("missing PNG fingerprint")?;
    for name in [
        format!("tick-{tick}.png"),
        format!("tick-{tick}-{hash}.png"),
    ] {
        let path = directory.join(name);
        match fs::open_as(&path, fs::File::options().write(true).create_new(true)) {
            Ok(mut file) => {
                if let Err(why) = file.write_all(&data) {
                    drop(file);
                    let _removed = fs::remove_file(&path);
                    return Err(why.into());
                }
                return Ok(path);
            }
            Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {
                if fs::symlink_metadata(&path)
                    .is_ok_and(|m| m.is_file() && m.len() == data.len() as u64)
                    && fs::read(&path)? == data
                {
                    return Ok(path);
                }
            }
            Err(why) => return Err(why.into()),
        }
    }
    Err(format!("both picture names for tick {tick} are occupied").into())
}

pub(super) fn write(pixels: &mut Value, directory: &Path) -> Result<()> {
    fs::create_dir_all(directory)?;
    for side in ["before", "after"] {
        let picture = &mut pixels[side];
        let path = save(directory, picture)?;
        picture
            .as_object_mut()
            .ok_or("invalid T2 metadata")?
            .remove("png");
        picture["path"] = json!(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn frame(id: u64, changed: bool) -> Value {
        let mut pixels = RgbaImage::from_pixel(5, 4, Rgba([80, 90, 100, 255]));
        if changed {
            pixels.put_pixel(1, 2, Rgba([60, 90, 100, 255]));
            pixels.put_pixel(3, 1, Rgba([80, 90, 100, 128]));
        }
        let mut encoded = io::Cursor::new(Vec::new());
        pixels
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        json!({"newer_tick":id+1,"submission":id,"extent":[5,4],"device_generation":4,"png":STANDARD.encode(encoded.into_inner())})
    }

    #[test]
    fn submitted_pairs_measure_alpha_and_preserve_other_probes() -> Result<()> {
        let a = frame(18, false);
        let b = frame(19, true);
        let change = pair(a.clone(), b.clone())?;
        assert_eq!(change["bounds"], json!([1, 1, 3, 2]));
        assert_eq!(change["max_channel_delta"], 127);
        assert_eq!(change["changed_pixels"], 2);
        let mut still = pair(a.clone(), frame(19, false))?;
        assert!(still["bounds"].is_null());
        assert_eq!(still["changed_pixels"], 0);
        assert!(pair(b.clone(), a.clone()).is_err());
        for key in ["device_generation", "submission", "extent"] {
            let mut missing = a.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(pair(missing, b.clone()).is_err(), "{key}");
        }
        let mut replaced = b.clone();
        replaced["device_generation"] = json!(5);
        assert!(pair(a, replaced).is_err());
        let directory =
            std::env::temp_dir().join(format!("thrum-trace-pair-{}", std::process::id()));
        fs::create_dir(&directory)?;
        write(&mut still, &directory)?;
        let mut first = change.clone();
        let mut again = change;
        write(&mut first, &directory)?;
        write(&mut again, &directory)?;
        assert_eq!(first["before"]["path"], still["before"]["path"]);
        assert_ne!(first["after"]["path"], still["after"]["path"]);
        assert_eq!(first, again);
        assert_eq!(
            fs::read(first["after"]["path"].as_str().unwrap())?,
            bytes(&b)?
        );
        assert_eq!(fs::read_dir(&directory)?.count(), 3);
        fs::remove_dir_all(directory)?;
        Ok(())
    }
}

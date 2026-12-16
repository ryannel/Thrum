//! Measurements are over exactly the two image attachments returned by T2.
use crate::Result;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn bytes(picture: &Value) -> Result<Vec<u8>> {
    Ok(STANDARD.decode(picture["png"].as_str().ok_or("missing submitted PNG")?)?)
}

fn rgba(picture: &Value) -> Result<image::RgbaImage> {
    let bytes = bytes(picture)?;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.into_rgba8();
    if picture["extent"] != json!([image.width(), image.height()]) {
        return Err("T2 PNG and declared extent disagree".into());
    }
    Ok(image)
}

pub(super) fn pair(before: Value, after: Value) -> Result<Value> {
    let a = rgba(&before)?;
    let b = rgba(&after)?;
    if a.dimensions() != b.dimensions() || before["device_generation"] != after["device_generation"]
    {
        return Err("trace pair changed device or viewport".into());
    }
    if before["submission"].as_u64() >= after["submission"].as_u64() {
        return Err("T2 pair is missing ordered submission IDs".into());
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

pub(super) fn write(pixels: &mut Value, directory: &Path) -> Result<()> {
    fs::create_dir_all(directory)?;
    for side in ["before", "after"] {
        let picture = &mut pixels[side];
        let path = directory.join(format!("tick-{}.png", picture["newer_tick"]));
        fs::write(&path, bytes(picture)?)?;
        picture
            .as_object_mut()
            .ok_or("invalid T2 metadata")?
            .remove("png");
        picture["path"] = json!(path);
    }
    Ok(())
}

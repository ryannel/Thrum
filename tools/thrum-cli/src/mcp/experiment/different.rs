//! Say what differs between two samples of one tick: the part of the picture, and the fields of
//! the world.
use super::{Result, Value, json};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::RgbImage;
use std::collections::BTreeMap;

/// A colour channel that moved less than this looks the same. Settling pictures differ by a little
/// though nothing changed.
const SEEN: u8 = 8;
/// The picture is compared in squares of this many pixels, so that a lone speck widens no box.
const SQUARE: u32 = 16;
/// How many pixels of a square must have changed for it to count.
const MANY: u32 = 6;
/// The rows of changed fields that one sample lists.
const ROWS: usize = 12;

pub(super) fn image(png: &str) -> Result<RgbImage> {
    let bytes = STANDARD.decode(png)?;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?;
    Ok(image.into_rgb8())
}

/// The share of pixels that changed, and the box `[x, y, width, height]` they lie in.
pub(super) fn pictures(before: &RgbImage, after: &RgbImage) -> Value {
    if before.dimensions() != after.dimensions() {
        return json!({"changed": 1, "box": [0, 0, after.width(), after.height()]});
    }
    let (width, height) = after.dimensions();
    let across = width.div_ceil(SQUARE);
    let mut squares = vec![0_u32; (across * height.div_ceil(SQUARE)) as usize];
    for ((x, y, a), b) in after.enumerate_pixels().zip(before.pixels()) {
        if a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > SEEN) {
            squares[(y / SQUARE * across + x / SQUARE) as usize] += 1;
        }
    }
    let mut changed = 0;
    let mut bounds: Option<[u32; 4]> = None;
    for (at, count) in (0..).zip(squares).filter(|&(_, count)| count >= MANY) {
        changed += count;
        let (x, y) = (at % across, at / across);
        let [left, top, right, bottom] = bounds.unwrap_or([x, y, x, y]);
        bounds = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
    }
    let Some([left, top, right, bottom]) = bounds else {
        return json!({"changed": 0});
    };
    let share = f64::from(changed) / (f64::from(width) * f64::from(height));
    let (left, top) = (left * SQUARE, top * SQUARE);
    json!({
        // Four places tell a pebble from nothing.
        "changed": (share * 1e4).ceil() / 1e4,
        "box": [left, top, ((right + 1) * SQUARE).min(width) - left, ((bottom + 1) * SQUARE).min(height) - top],
    })
}

/// The part of `picture` that `around` holds.
pub(super) fn cut(picture: &RgbImage, around: &Value) -> Result<Option<String>> {
    let Ok([x, y, width, height]) = serde_json::from_value::<[u32; 4]>(around.clone()) else {
        return Ok(None);
    };
    let part = image::imageops::crop_imm(picture, x, y, width, height).to_image();
    Ok(Some(encoded(&part)?))
}

fn encoded(picture: &RgbImage) -> Result<String> {
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(STANDARD.encode(png.into_inner()))
}

/// The same picture at half its width and height. What a model pays for a picture is its area.
pub(in crate::mcp) fn small(png: &str) -> Result<String> {
    let whole = image(png)?;
    let [width, height] = [whole.width(), whole.height()].map(|side| (side / 2).max(1));
    encoded(&image::imageops::thumbnail(&whole, width, height))
}

/// Every leaf of a value by its path, such as `Walker.speed` or `Place.at.0`.
fn leaves(path: &str, value: &Value, out: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(fields) => fields
            .iter()
            .for_each(|(name, value)| leaves(&format!("{path}.{name}"), value, out)),
        // A short list is a vector, whose numbers read best together.
        Value::Array(items) if items.len() > 4 => (0..)
            .zip(items)
            .for_each(|(at, value): (usize, _)| leaves(&format!("{path}.{at}"), value, out)),
        _ => drop(out.insert(path.to_owned(), value.clone())),
    }
}

fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn fields(values: &Value) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for (name, value) in values.as_object().into_iter().flatten() {
        leaves(short(name), value, &mut out);
    }
    out
}

fn kind(row: &Value) -> &str {
    row["prefab"].as_str().map_or("entity", short)
}

/// What changed in the world, one row for each field. Entities of one prefab whose same field
/// changed share a row, which names one of them.
pub(super) fn worlds(before: &Value, after: &Value) -> Value {
    if before["digest"] == after["digest"] {
        return json!([]);
    }
    let mut rows = Vec::new();
    let then = fields(&before["resources"]);
    for (what, now) in fields(&after["resources"]) {
        let was = then.get(&what).unwrap_or(&Value::Null);
        if *was != now {
            rows.push(json!({"what": what, "before": was, "after": now}));
        }
    }
    let empty = serde_json::Map::new();
    let list = |world: &'_ Value| world["entities"].as_object().unwrap_or(&empty).clone();
    let (then, now) = (list(before), list(after));
    let mut shared: BTreeMap<String, (usize, Value)> = BTreeMap::new();
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (id, row) in &now {
        let Some(old) = then.get(id) else {
            *counts.entry((kind(row), "came")).or_default() += 1;
            continue;
        };
        let was = fields(&old["components"]);
        for (path, value) in fields(&row["components"]) {
            let old = was.get(&path).unwrap_or(&Value::Null);
            if *old != value {
                let what = format!("{} {path}", kind(row));
                let first = || json!({"what": what, "entity": id, "before": old, "after": value});
                shared.entry(what.clone()).or_insert_with(|| (0, first())).0 += 1;
            }
        }
    }
    for (_, row) in then.iter().filter(|(id, _)| !now.contains_key(*id)) {
        *counts.entry((kind(row), "went")).or_default() += 1;
    }
    rows.extend(
        counts
            .into_iter()
            .map(|((kind, how), count)| json!({"what": kind, how: count})),
    );
    rows.extend(shared.into_values().map(|(count, mut row)| {
        if count > 1 {
            row["entities"] = count.into();
        }
        row
    }));
    if rows.is_empty() {
        rows.push(json!({"what": "the level, or values that no field shows"}));
    }
    let more = rows.len().saturating_sub(ROWS);
    if more > 0 {
        rows.truncate(ROWS);
        rows.push(json!({"more": more}));
    }
    rows.into()
}

#[cfg(test)]
mod tests {
    use super::{RgbImage, SQUARE, cut, pictures, worlds};
    use serde_json::json;

    #[test]
    fn a_change_is_boxed_and_its_part_of_the_earlier_picture_is_cut_out() {
        let before = RgbImage::from_pixel(100, 60, image::Rgb([90, 90, 90]));
        let mut after = before.clone();
        // A speck, and a shade nobody sees.
        after.put_pixel(2, 2, image::Rgb([255, 0, 0]));
        after.put_pixel(50, 5, image::Rgb([94, 90, 90]));
        assert_eq!(pictures(&before, &after), json!({"changed": 0}));
        for x in 40..60 {
            for y in 50..60 {
                after.put_pixel(x, y, image::Rgb([200, 90, 90]));
            }
        }
        let told = pictures(&before, &after);
        // The last row of squares is cut short by the picture's edge.
        assert_eq!(told["box"], json!([32, 48, 32, 12]), "{told}");
        assert_eq!(told["changed"], 0.0334);
        let part = cut(&before, &told["box"]).unwrap().unwrap();
        assert_eq!(super::image(&part).unwrap().dimensions(), (2 * SQUARE, 12));
        assert!(cut(&before, &json!(null)).unwrap().is_none());
    }

    #[test]
    fn changed_fields_are_named_once_for_all_entities_of_a_prefab() {
        let world = |digest: &str, speed: f32, at: [i32; 2], ids: &[&str]| {
            let row = json!({"prefab": "game::gull", "components": {"game::Place": {"at": at}}});
            let entities: serde_json::Map<_, _> = ids
                .iter()
                .map(|id| ((*id).to_owned(), row.clone()))
                .collect();
            json!({"digest": digest, "resources": {"game::Wind": {"speed": speed}},
                "entities": entities})
        };
        let a = world("a", 1.5, [1, 2], &["1", "2", "3"]);
        assert_eq!(worlds(&a, &a), json!([]));
        assert_eq!(
            worlds(&a, &world("b", 2.5, [1, 4], &["1", "2", "4"])),
            json!([
                {"what": "Wind.speed", "before": 1.5, "after": 2.5},
                {"what": "gull", "came": 1},
                {"what": "gull", "went": 1},
                {"what": "gull Place.at", "entity": "1", "entities": 2,
                    "before": [1, 2], "after": [1, 4]},
            ])
        );
    }
}

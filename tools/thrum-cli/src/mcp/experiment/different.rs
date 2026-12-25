//! Say what differs between two samples of one tick: the part of the picture, and the fields of
//! the world.
use super::{Result, Value, json};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::RgbImage;
use std::collections::{BTreeMap, BTreeSet};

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

/// A value that only one side has is told whole up to this many bytes, and by its parts past them.
const WHOLE: usize = 200;

/// A name without its modules.
fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// What each of these types is called in an answer: its name without its modules, or with them when
/// another has the same.
fn called<'a>(names: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, &'a str> {
    let names: BTreeSet<_> = names.collect();
    let mut shared: BTreeMap<_, usize> = BTreeMap::new();
    for name in &names {
        *shared.entry(short(name)).or_default() += 1;
    }
    let call = |name| {
        (
            name,
            if shared[short(name)] > 1 {
                name
            } else {
                short(name)
            },
        )
    };
    names.into_iter().map(call).collect()
}

/// A field, how it was and how it is. A side that lacks it has nothing.
type Row<'a> = (String, [Option<&'a Value>; 2]);

/// Every field that differs, by its path, such as `Walker.speed` or `Place.at`.
fn fields<'a>(path: &str, sides: [Option<&'a Value>; 2], out: &mut Vec<Row<'a>>) {
    if sides[0] == sides[1] {
        return;
    }
    let whole = |value: &Value| value.to_string().len() <= WHOLE;
    if let [Some(one), None] | [None, Some(one)] = sides
        && whole(one)
    {
        return out.push((path.to_owned(), sides));
    }
    let known = sides.iter().flatten();
    if known.clone().all(|side| side.is_object()) {
        let maps = sides.map(|side| side.and_then(Value::as_object));
        let names: BTreeSet<_> = maps.iter().flatten().flat_map(|map| map.keys()).collect();
        for name in names {
            let sides = maps.map(|map| map.and_then(|map| map.get(name)));
            fields(&format!("{path}.{name}"), sides, out);
        }
        return;
    }
    let lists = sides.map(|side| side.and_then(Value::as_array));
    let long = lists.iter().flatten().map(|list| list.len()).max();
    // A short list is a vector, whose numbers read best together.
    if let Some(long) = long.filter(|&long| long > 4)
        && known.clone().all(|side| side.is_array())
    {
        for at in 0..long {
            let sides = lists.map(|list| list.and_then(|list| list.get(at)));
            fields(&format!("{path}.{at}"), sides, out);
        }
        return;
    }
    out.push((path.to_owned(), sides));
}

/// The row that tells one difference. The side that lacks the field is left out.
fn told(what: &str, [before, after]: [Option<&Value>; 2]) -> Value {
    let mut row = json!({"what": what});
    if let Some(before) = before {
        row["before"] = before.clone();
    }
    if let Some(after) = after {
        row["after"] = after.clone();
    }
    row
}

/// How many entities the list of this world leaves out.
fn unread(world: &Value) -> u64 {
    world["unread"].as_u64().unwrap_or(0)
}

/// The last entity that both lists would hold: past the first list that was cut short, one may be
/// missing from a list and not from the world.
fn compared_to<'a>(worlds: [&'a Value; 2]) -> Option<&'a str> {
    let cut = worlds.into_iter().filter(|world| unread(world) > 0);
    let last = |world: &'a Value| world["entities"].as_object()?.keys().max();
    cut.filter_map(last).map(String::as_str).min()
}

/// What changed in the world, one row for each field. Entities of one prefab whose same field
/// changed share a row, which names one of them.
pub(super) fn worlds(before: &Value, after: &Value) -> Value {
    if before["digest"] == after["digest"] {
        return json!([]);
    }
    let worlds = [before, after];
    let last = compared_to(worlds);
    let entities = worlds.map(|world| {
        let all = world["entities"].as_object().into_iter().flatten();
        let compared = all.filter(|(id, _)| last.is_none_or(|last| id.as_str() <= last));
        compared.collect::<BTreeMap<_, _>>()
    });
    let names = |all: Option<&'_ Value>| -> Vec<String> {
        let all = all.and_then(Value::as_object);
        all.into_iter()
            .flat_map(|all| all.keys().cloned())
            .collect()
    };
    let rows_of = || entities.iter().flat_map(|side| side.values());
    let prefabs = called(rows_of().filter_map(|row| row["prefab"].as_str()));
    let resources: Vec<_> = worlds
        .iter()
        .flat_map(|world| names(world.get("resources")))
        .collect();
    let resources = called(resources.iter().map(String::as_str));
    let components: BTreeSet<_> = rows_of()
        .flat_map(|row| names(row.get("components")))
        .collect();
    let components = called(components.iter().map(String::as_str));

    let mut differ = Vec::new();
    for (name, called) in resources {
        fields(
            called,
            worlds.map(|world| world["resources"].get(name)),
            &mut differ,
        );
    }
    let mut rows: Vec<_> = differ
        .drain(..)
        .map(|(what, sides)| told(&what, sides))
        .collect();

    let kind = |row: &Value| {
        row["prefab"]
            .as_str()
            .map_or("entity", |name| prefabs[name])
    };
    // By the path and by which side has it, so that one entity's loss is not told as another's gain.
    let mut shared: BTreeMap<(String, [bool; 2]), (usize, Value)> = BTreeMap::new();
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let [then, now] = &entities;
    for (id, row) in now {
        let Some(old) = then.get(id) else {
            *counts.entry((kind(row), "came")).or_default() += 1;
            continue;
        };
        for (name, called) in &components {
            let sides = [old, row].map(|row| row["components"].get(name));
            fields(called, sides, &mut differ);
        }
        for (path, sides) in differ.drain(..) {
            let what = format!("{} {path}", kind(row));
            let has = sides.map(|side| side.is_some());
            let first = || {
                let mut first = told(&what, sides);
                first["entity"] = id.as_str().into();
                (0, first)
            };
            shared.entry((what.clone(), has)).or_insert_with(first).0 += 1;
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
    let more = rows.len().saturating_sub(ROWS);
    if more > 0 {
        rows.truncate(ROWS);
        rows.push(json!({"more": more}));
    }
    let left = worlds.iter().zip(&entities).map(|(world, compared)| {
        let listed = world["entities"]
            .as_object()
            .map_or(0, serde_json::Map::len);
        unread(world) + (listed - compared.len()) as u64
    });
    let left = left.max().unwrap_or(0);
    if left > 0 {
        rows.push(json!({"what": "entities", "not_compared": left}));
    } else if rows.is_empty() {
        rows.push(json!({"what": "the level, or values that no field shows"}));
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

    /// A world with one entity, which has these components.
    fn hero(digest: &str, components: &serde_json::Value) -> serde_json::Value {
        json!({"digest": digest, "resources": {}, "unread": 0,
            "entities": {"1": {"prefab": "game::hero", "components": components}}})
    }

    #[test]
    fn what_was_removed_is_told_with_how_it_was() {
        let row =
            |a: serde_json::Value, b: serde_json::Value| worlds(&hero("a", &a), &hero("b", &b));
        assert_eq!(
            row(json!({"game::Poisoned": {"left": 3}}), json!({})),
            json!([{"what": "hero Poisoned", "entity": "1", "before": {"left": 3}}])
        );
        assert_eq!(
            row(json!({}), json!({"game::Asleep": {}})),
            json!([{"what": "hero Asleep", "entity": "1", "after": {}}])
        );
        let bag = |items: &[u32]| json!({"game::Bag": {"items": items}});
        assert_eq!(
            row(bag(&[1, 2, 3, 4, 5, 6]), bag(&[1, 2, 3, 4, 5])),
            json!([{"what": "hero Bag.items.5", "entity": "1", "before": 6}])
        );
        assert_eq!(
            row(bag(&[1, 2, 3, 4, 5]), bag(&[1, 2, 3, 4])),
            json!([{"what": "hero Bag.items.4", "entity": "1", "before": 5}])
        );
        assert_eq!(
            row(bag(&[1, 2]), bag(&[1])),
            json!([{"what": "hero Bag.items", "entity": "1", "before": [1, 2], "after": [1]}])
        );
        assert_eq!(
            row(
                json!({"game::Keys": {"red": 1, "blue": 2}}),
                json!({"game::Keys": {"red": 1}})
            ),
            json!([{"what": "hero Keys.blue", "entity": "1", "before": 2}])
        );
        // One too long to read whole is told by its parts.
        let long = "x".repeat(super::WHOLE);
        assert_eq!(
            row(json!({"game::Diary": {"page": 7, "text": long}}), json!({})),
            json!([
                {"what": "hero Diary.page", "entity": "1", "before": 7},
                {"what": "hero Diary.text", "entity": "1", "before": long},
            ])
        );
    }

    #[test]
    fn two_types_of_one_name_are_told_apart() {
        let world = |digest: &str, a: u32| {
            json!({"digest": digest, "entities": {}, "unread": 0, "resources": {
                "game::a::Config": {"v": a}, "game::b::Config": {"v": 1}, "game::Wind": a}})
        };
        assert_eq!(
            worlds(&world("a", 5), &world("b", 9)),
            json!([
                {"what": "Wind", "before": 5, "after": 9},
                {"what": "game::a::Config.v", "before": 5, "after": 9},
            ])
        );
    }

    #[test]
    fn a_list_that_was_cut_short_makes_nobody_come_or_go() {
        // Four of these are read at a time.
        let world = |digest: &str, ids: &[u32]| {
            let row = json!({"prefab": null, "components": {}});
            let read = ids.iter().take(4);
            let entities: serde_json::Map<_, _> =
                read.map(|id| (format!("{id:032x}"), row.clone())).collect();
            json!({"digest": digest, "resources": {}, "entities": entities,
                "unread": ids.len().saturating_sub(4)})
        };
        let all = world("a", &[1, 2, 3, 4, 5, 6]);
        let went = json!({"what": "entity", "went": 1});
        assert_eq!(
            worlds(&all, &world("b", &[1, 2, 4, 5, 6])),
            json!([went, {"what": "entities", "not_compared": 2}])
        );
        // The last two are gone and the list is whole again.
        assert_eq!(
            worlds(&all, &world("b", &[1, 2, 3, 4])),
            json!([{"what": "entities", "not_compared": 2}])
        );
        assert_eq!(
            worlds(&world("a", &[1, 2, 3, 4]), &world("b", &[1, 2, 3, 4, 9])),
            json!([{"what": "entities", "not_compared": 1}])
        );
    }
}

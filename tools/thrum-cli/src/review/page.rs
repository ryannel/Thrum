//! What the tools page's Review tab reads from the project's take store.

use std::path::Path;

use serde_json::{Value, json};
use thrum_asset::ContentHash;
use thrum_review::{MarkerPoint, Take, TakeId, TakeStore};

use super::commands::{captures_to_json, compare_every_frame, mark};

/// Answer a GET for a path under `/review/`, as a media type and body. `None` is not found.
///
/// - `/review/takes` lists the takes, newest first.
/// - `/review/take/<id>` gives one take's frames, each with its marker, and where each one sits on
///   the take's timeline.
/// - `/review/compare/<id>/<id>` says for each frame of the first take whether the second pairs
///   with it.
/// - `/review/sequence/<id>.zip` gives a take's pictures and manifest as one file.
/// - `/review/picture/<hash>` gives a frame's PNG.
/// - `/review/mark/<id>/<frame>/<x>,<y>` gives the marker of a point in a frame.
pub(crate) fn get(project_dir: &Path, path: &str) -> Option<(&'static str, Vec<u8>)> {
    let mut parts = path.strip_prefix("/review/")?.split('/');
    let (what, id) = (parts.next()?, parts.next());
    let answer = match (what, id) {
        ("takes", None) => list(project_dir),
        ("take", Some(id)) => frames(project_dir, id),
        ("compare", Some(before)) => compare(project_dir, before, parts.next()?),
        ("sequence", Some(name)) => {
            let store = TakeStore::open_project(project_dir).ok()?;
            let take = store
                .open_take(TakeId::from_hex(name.strip_suffix(".zip")?)?)
                .ok()?;
            return Some(("application/zip", store.sequence_archive(&take).ok()?));
        }
        ("picture", Some(hash)) => {
            let store = TakeStore::open_project(project_dir).ok()?;
            let png = store.read_picture(ContentHash::from_hex(hash)?).ok()??;
            return Some(("image/png", png));
        }
        ("mark", Some(id)) => {
            let frame = parts.next()?.parse().ok()?;
            let point: MarkerPoint = parts.next()?.parse().ok()?;
            mark(project_dir, Some(id), None, Some(frame), Some(point)).map_err(|e| e.to_string())
        }
        _ => return None,
    };
    let body = answer.unwrap_or_else(|error| json!({ "error": error }));
    Some(("application/json", body.to_string().into_bytes()))
}

fn list(project_dir: &Path) -> Result<Value, String> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let mut takes = store.list_takes().map_err(|e| e.to_string())?;
    takes.reverse();
    Ok(json!({ "takes": takes }))
}

fn frames(project_dir: &Path, id: &str) -> Result<Value, String> {
    let take = open(project_dir, id)?;
    let sequence = take.manifest.sequence;
    Ok(json!({
        "id": take.id,
        "label": take.label,
        "start_tick": take.start_state.tick,
        "sequence": sequence,
        "timeline": sequence.timeline(take.start_state.tick, &take.captures),
        "readings": take.readings,
        "captures": captures_to_json(&take),
    }))
}

fn compare(project_dir: &Path, before: &str, after: &str) -> Result<Value, String> {
    let (before, after) = (open(project_dir, before)?, open(project_dir, after)?);
    Ok(json!({ "frames": compare_every_frame(&before, &after) }))
}

fn open(project_dir: &Path, id: &str) -> Result<Take, String> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let id = TakeId::from_hex(id).ok_or("invalid take identity")?;
    store.open_take(id).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_reads_only_the_review_paths_and_says_why_a_take_is_not_there() {
        let folder = std::env::temp_dir().join(format!("thrum-review-page-{}", std::process::id()));
        crate::fs::create_dir_all(&folder).expect("create project folder");
        let read = |path: &str| {
            get(&folder, path).map(|(mime, body)| {
                assert_eq!(mime, "application/json");
                serde_json::from_slice::<Value>(&body).expect("JSON")
            })
        };
        assert_eq!(read("/review/takes"), Some(json!({"takes": []})));
        let id = "ab".repeat(32);
        for path in [
            format!("/review/take/{id}"),
            format!("/review/mark/{id}/0/0.5,0.5"),
            format!("/review/compare/{id}/{id}"),
        ] {
            let why = read(&path).expect("answer")["error"].to_string();
            assert!(why.contains(&id), "{why}");
        }
        for path in [
            "/",
            "/review/",
            "/review/other",
            "/review/picture/../../project-id",
            "/review/picture/project.json",
            "/review/mark/ab/0",
            "/review/compare/ab",
            "/review/sequence/ab.zip",
            "/review/sequence/ab",
            "/review/mark/ab/0/2,0",
        ] {
            assert!(get(&folder, path).is_none(), "{path}");
        }
        crate::fs::remove_dir_all(&folder).expect("remove project folder");
    }
}

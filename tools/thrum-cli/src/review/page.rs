//! What the tools page's Review tab reads from the project's take store.

use std::path::Path;

use serde_json::{Value, json};
use thrum_asset::ContentHash;
use thrum_review::{MarkerPoint, TakeId, TakeStore};

use super::commands::{captures_to_json, mark};

/// Answer a GET for a path under `/review/`, as a media type and body. `None` is not found.
///
/// - `/review/takes` lists the takes, newest first.
/// - `/review/take/<id>` gives one take's frames, each with its marker.
/// - `/review/picture/<hash>` gives a frame's PNG.
/// - `/review/mark/<id>/<frame>/<x>,<y>` gives the marker of a point in a frame.
pub(crate) fn get(project_dir: &Path, path: &str) -> Option<(&'static str, Vec<u8>)> {
    let mut parts = path.strip_prefix("/review/")?.split('/');
    let (what, id) = (parts.next()?, parts.next());
    let answer = match (what, id) {
        ("takes", None) => list(project_dir),
        ("take", Some(id)) => frames(project_dir, id),
        ("picture", Some(hash)) => {
            let store = TakeStore::open_project(project_dir).ok()?;
            let png = store.read_picture(ContentHash::from_hex(hash)?).ok()??;
            return Some(("image/png", png));
        }
        ("mark", Some(id)) => {
            let frame = parts.next()?.parse().ok()?;
            let point: MarkerPoint = parts.next()?.parse().ok()?;
            mark(project_dir, Some(id), None, Some(frame), Some(point))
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
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let id = TakeId::from_hex(id).ok_or("invalid take identity")?;
    let take = store.open_take(id).map_err(|e| e.to_string())?;
    Ok(json!({ "id": id, "captures": captures_to_json(&take) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_reads_only_the_review_paths_and_says_why_a_take_is_not_there() {
        let folder = std::env::temp_dir().join(format!("thrum-review-page-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("create project folder");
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
            "/review/mark/ab/0/2,0",
        ] {
            assert!(get(&folder, path).is_none(), "{path}");
        }
        std::fs::remove_dir_all(&folder).expect("remove project folder");
    }
}

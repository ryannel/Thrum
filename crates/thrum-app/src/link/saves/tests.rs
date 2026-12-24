//! What a request shows of the files saved since the one before it, and what it says of those it
//! cannot show.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

use serde_json::{Value, json};
use thrum_render::capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest};

use super::super::{
    Followed,
    tests::{Tools, linked, scene},
};
use crate::sky::{ContentStatus, Look, ReloadError};

struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("thrum-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// The frames a picture settled for and what it refused.
fn picture(tools: &mut Tools, published: u64) -> (u64, String) {
    let reply = tools.ask(json!({"request": "picture", "published": published}));
    let result = &reply["result"];
    assert!(result["png"].is_string(), "{reply}");
    let refused = &result["refused_saves"];
    (
        result["settled_frames"].as_u64().unwrap(),
        if refused.is_null() {
            String::new()
        } else {
            refused.to_string()
        },
    )
}

/// A look whose contact shading builds up over frames.
fn building_up() -> Look {
    Look {
        ambient_occlusion: AmbientOcclusionRequest::Radius {
            metres: 2.0,
            preferred: AmbientOcclusionMethod::ScreenSpace,
        },
        ..Look::reference()
    }
}

#[test]
fn a_picture_takes_saved_files_and_says_which_were_refused() {
    let folder = Folder::new("saved-files");
    let (parameters, material) = (folder.0.join("p.json"), folder.0.join("m.wgsl"));
    std::fs::write(&parameters, r#"{"sun.elevation": 40}"#).unwrap();
    std::fs::write(&material, "good").unwrap();
    let read = material.clone();
    let mut frames = 0;
    let game = scene(false).with_look(building_up()).following(
        material.clone(),
        // A material compiles for some frames before anything is known of it.
        move || {
            frames += 1;
            if frames % 4 != 0 {
                return Vec::new();
            }
            vec![match std::fs::read_to_string(&read).unwrap().as_str() {
                "good" => Ok("installed".into()),
                _ => Err(ReloadError::Refused(
                    "m.wgsl:1:1: expected global item".into(),
                )),
            }]
        },
    );
    let followed = Followed::new(parameters.clone());
    linked(
        "a_picture_takes_saved_files_and_says_which_were_refused",
        game,
        Some(followed),
        |mut tools| {
            let height = |tools: &mut Tools| -> Value {
                tools.ask(json!({"request": "settings"}))["result"]["controls"][0]["value"].clone()
            };
            picture(&mut tools, 0);
            assert_eq!(picture(&mut tools, 0), (0, String::new()));

            std::fs::write(&parameters, r#"{"sun.elevation": 10, "sun.colour": 3}"#).unwrap();
            let (settled, refused) = picture(&mut tools, 0);
            assert!(settled > 0, "a changed setting settles");
            assert!(
                refused.contains("p.json") && refused.contains("sun.colour"),
                "{refused}"
            );
            assert_eq!(height(&mut tools), 10.0);
            assert_eq!(picture(&mut tools, 0), (0, refused), "it stands");
            std::fs::write(&parameters, "{broken").unwrap();
            let (_, refused) = picture(&mut tools, 0);
            assert!(refused.contains("line 1"), "{refused}");
            assert_eq!(height(&mut tools), 10.0);
            std::fs::write(&parameters, r#"{"sun.elevation": 20}"#).unwrap();
            assert_eq!(picture(&mut tools, 0).1, "");
            assert_eq!(height(&mut tools), 20.0);

            std::fs::write(&material, "bad").unwrap();
            let said = tools.ask(json!({"request": "saves"}));
            assert_eq!(
                said["result"]["refused_saves"],
                json!(["m.wgsl:1:1: expected global item"])
            );
            assert!(picture(&mut tools, 0).1.contains("m.wgsl:1:1"));
            std::fs::write(&material, "good").unwrap();
            assert_eq!(picture(&mut tools, 0).1, "");
        },
    );
}

#[test]
fn a_picture_waits_for_the_published_assets_and_settles_them() {
    /// The generation the store holds, which the scene draws a few frames later.
    static HEAD: AtomicU64 = AtomicU64::new(4);
    const BROKEN: u64 = 6;
    let mut late = 0;
    let mut drawn = 4;
    let shown = Arc::new(AtomicU64::new(0));
    let refused = Arc::clone(&shown);
    let mut told = 0;
    let game = scene(false).with_look(building_up()).drawing_store(
        move || {
            let head = HEAD.load(Relaxed);
            late = if head == drawn { 0 } else { late + 1 };
            if late > 5 {
                shown.store(head, Relaxed);
                if head != BROKEN {
                    drawn = head;
                }
            }
            ContentStatus::Drawn(drawn)
        },
        move || {
            let tried = refused.load(Relaxed);
            if tried == BROKEN && told != tried {
                told = tried;
                return vec![(5, "generation 6: there is no wall".into())];
            }
            Vec::new()
        },
    );
    linked(
        "a_picture_waits_for_the_published_assets_and_settles_them",
        game,
        None,
        |mut tools| {
            let generation = |tools: &mut Tools| -> Value {
                tools.ask(json!({"request": "status"}))["result"]["content"]["generation"].clone()
            };
            picture(&mut tools, 4);
            assert_eq!(picture(&mut tools, 4), (0, String::new()));
            HEAD.store(5, Relaxed);
            let (settled, refused) = picture(&mut tools, 5);
            assert_eq!(generation(&mut tools), 5);
            assert!(settled > 0, "the new mesh settles");
            assert_eq!(refused, "");

            HEAD.store(BROKEN, Relaxed);
            let (_, refused) = picture(&mut tools, BROKEN);
            assert!(refused.contains("there is no wall"), "{refused}");
            assert_eq!(picture(&mut tools, BROKEN), (0, refused), "it stands");
            HEAD.store(7, Relaxed);
            assert_eq!(picture(&mut tools, 7).1, "");
            assert_eq!(generation(&mut tools), 7);
        },
    );
}

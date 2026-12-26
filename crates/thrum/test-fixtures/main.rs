//! The games of the integration tests that declare prefabs. A declaration holds for the whole program that it is
//! linked into, so each game is played as if the others were not here: `sdk-fixtures <game> [<case>]`. They are one
//! program because it is linked again after every edit of the engine.

extern crate thrum_engine as thrum;

use std::alloc::{GlobalAlloc, Layout, System};

use thrum::prelude::*;

mod body_prefabs;
mod disabled_ancestor_overlap;
mod family_directory;
mod level_bodies;
mod level_file;
mod missing_part;
mod newborn;
mod ownership_game;
mod placed_glyphs;
mod player_arrivals;
mod prefab_game;
mod prefab_overlap;
mod retired_parent;
mod spawn_under;
mod tuple_part_overlap;
mod undefined_prefab;
mod undefined_prefab_alone;

struct Watched;

fn asked_for(bytes: usize) {
    family_directory::observe(bytes);
    prefab_game::count_allocation();
}

#[expect(
    unsafe_code,
    reason = "the test allocator forwards unchanged requests to System"
)]
// SAFETY: Every request is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Watched {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        asked_for(layout.size());
        // SAFETY: The caller made this request through `GlobalAlloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, bytes: usize) -> *mut u8 {
        asked_for(bytes);
        // SAFETY: The pointer and layout go back to their allocator.
        unsafe { System.realloc(ptr, layout, bytes) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: The pointer and layout go back to their allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Watched = Watched;

/// What the test asks of its game.
fn case() -> Option<String> {
    std::env::args().nth(2)
}

fn main() -> Result {
    let game = std::env::args().nth(1).expect("the name of a game");
    let module = format!("{}::{game}", module_path!());
    thrum::__declarations_of(&module, || {
        match game.as_str() {
            "body_prefabs" => body_prefabs::play(),
            "disabled_ancestor_overlap" => disabled_ancestor_overlap::play(),
            "family_directory" => family_directory::play()?,
            "level_bodies" => level_bodies::play()?,
            "level_file" => level_file::play()?,
            "missing_part" => missing_part::play()?,
            "newborn" => newborn::play()?,
            "ownership_game" => ownership_game::play()?,
            "placed_glyphs" => placed_glyphs::play()?,
            "player_arrivals" => player_arrivals::play()?,
            "prefab_game" => prefab_game::play()?,
            "prefab_overlap" => prefab_overlap::play(),
            "retired_parent" => retired_parent::play()?,
            "spawn_under" => spawn_under::play()?,
            "tuple_part_overlap" => tuple_part_overlap::play(),
            "undefined_prefab" => undefined_prefab::play(),
            "undefined_prefab_alone" => undefined_prefab_alone::play(),
            other => panic!("no game is named {other}"),
        }
        Ok(())
    })
}

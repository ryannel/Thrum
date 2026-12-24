//! The navigation overlay: the one GPU pass that draws `thrum-nav`'s overlay geometry over the running
//! game, on the Mac and in Chrome.
//!
//! `thrum-nav` lists what to draw ([`thrum_nav::OverlayGeometry`]) with no GPU. This crate turns that into one
//! late scene pass, an [`AfterOpaqueKind::Render`](thrum_render::contribution::AfterOpaqueKind::Render) pass of
//! a [`SceneContribution`](thrum_render::contribution::SceneContribution), drawn after the opaque scene, sky and
//! stars and before temporal reconstruction and tone. It reads scene depth, so terrain and obstacles in front
//! hide it, and it writes only scene colour. In draw order it shows (the tile grid in a pass of its own, below):
//!
//! 1. the **tile grid** of tiles with no mesh, draped on the ground the scene drew: each queued or absent
//!    tile's square outlined in its state's colour with a faint wash, except a side it shares with a usable
//!    tile;
//! 2. the **polygons**, translucent and lifted a few centimetres, each with its own colour slot;
//! 3. every polygon edge inside a tile once as a thin dark **outline**;
//! 4. every polygon edge or portal along a tile boundary once as a **tile edge** in the usable tile colour,
//!    at mesh height, so a usable tile's outline follows its mesh and never lands on what stands on it;
//! 5. the **portals** inside tiles in a lighter colour over the outlines, so the mesh's boundary stays dark;
//! 6. the **paths**, each a bright ribbon with a marker at each corner;
//! 7. the **marks** ([`OverlayMark`]), lines and dots that the caller gives a colour each, such as the joints
//!    between bodies. They show through what stands in front of them, but fainter.
//!
//! Lines keep a minimum width in pixels, so they stay visible at a distance, and a path ribbon also keeps a
//! world width, so it reads at walking height.
//!
//! Two sibling passes run first. [`GRID_PASS`] draws the tile grid (item 1) on the scene's depth alone. Then
//! [`SOLIDS_PASS`] draws simple **solids** ([`OverlaySolid`]: oriented boxes and upright capsules, such as
//! obstacles and an agent). They are opaque, lit by a fixed overhead light and an ambient term, and write scene
//! depth, so they hide each other and the overlay behind them, and the grid's drape never lands on them.
//!
//! A game creates a [`NavOverlay`], keeps its [`OverlayFeed`] and adds the overlay to the scene, alone or in a
//! [`SceneContributions`](thrum_render::contribution::SceneContributions) list. Each frame it hands the feed
//! the newest geometry. The feed keeps five parts (mesh, tiles, path, solids and marks) apart and rebuilds the
//! vertex data of a part only when that part changed, on the caller's thread. The contribution copies a
//! changed part to the GPU in bounded staged copies, at most [`OverlayStyle::upload_budget`] bytes a frame,
//! into the side of a double buffer it is not drawing, and draws the new side from the frame that copies the
//! last of it. So what fits in one frame's copies is on the screen in the frame after the setter, and marks keep
//! up with what moves. A discarded frame commits nothing.
//!
//! ```no_run
//! use thrum_nav_overlay::{NavOverlay, OverlayLayers, OverlaySolid, OverlayStyle};
//! # fn frame(host: &mut dyn FnMut(Box<dyn thrum_render::contribution::SceneContribution>),
//! #     mesh: &thrum_nav::NavMesh, path: Option<&thrum_nav::NavPath>) {
//! let overlay = NavOverlay::new(OverlayStyle::default());
//! let feed = overlay.feed();
//! host(Box::new(overlay)); // or a member of `SceneContributions`
//! // Each frame, after the nav state ticks:
//! feed.set(&mesh.overlay([-4, -4], [4, 4], path));
//! # use thrum_core::profile::Number;
//! # let at = thrum_sim3d::Vector3::new(Number::literal(1.0), Number::ZERO, Number::literal(2.0));
//! // An agent's capsule, its foot at `at`; boxes go in the same list.
//! feed.set_solids(&[OverlaySolid::Capsule {
//!     base: at,
//!     height: Number::literal(1.8),
//!     radius: Number::literal(0.4),
//!     colour: [0.9, 0.2, 0.7, 1.0],
//! }]);
//! feed.set_layers(OverlayLayers { tiles: false, ..OverlayLayers::default() });
//! feed.set_visible(true);
//! # }
//! ```

mod batch;
mod feed;
mod gpu;
mod mark;
mod solid;
mod style;

pub use feed::{OverlayFeed, OverlayStats};
pub use gpu::{GRID_PASS, NavOverlay, PASS, SOLIDS_PASS};
pub use mark::OverlayMark;
pub use solid::OverlaySolid;
pub use style::{OverlayLayers, OverlayStyle};

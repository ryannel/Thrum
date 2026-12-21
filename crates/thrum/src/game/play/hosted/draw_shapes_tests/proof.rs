//! RENDER-2D WP16's proof game, written against `thrum`'s public API alone. Both the Metal
//! device test (`crates/thrum/src/game/play/hosted/draw_shapes_tests.rs`) and the Chrome
//! WebGPU record build this same file.
#![allow(dead_code, reason = "each build reads the parts it proves")]

use thrum::prelude::*;

use super::rules;

/// Reading (1) part A: 40x30 pixel aligned rectangle and 40x30 half-alpha white rectangle.
#[derive(Scene, Default)]
pub struct Rects;
/// Reading (1) part B: full-view half-alpha white rectangle over black.
#[derive(Scene, Default)]
pub struct RectFull;
/// Reading (2): horizontal and vertical 1-output-pixel lines at zoom 1.
#[derive(Scene, Default)]
pub struct LinesZoom1;
/// Reading (2): horizontal and vertical 1-output-pixel lines at zoom 0.5.
#[derive(Scene, Default)]
pub struct LinesZoomHalf;
/// Reading (2): horizontal and vertical 1-output-pixel lines at zoom 2.
#[derive(Scene, Default)]
pub struct LinesZoom2;
/// Readings (3), (5), (6), (7): 30-degree thick line, ring, 6-point polyline, and layering.
#[derive(Scene, Default)]
pub struct Geometry;
/// Reading (4): discs of 8, 64 and 400 output pixels across.
#[derive(Scene, Default)]
pub struct Discs;
/// Reading (8): lit, unlit and glowing rectangles in a dark lit scene.
#[derive(Scene, Default)]
pub struct LitShapes;
/// Sub-pixel edge regression: clipped short dash, 1.5px subpixel stroke, and dashed polyline corner.
#[derive(Scene, Default)]
pub struct SubpixelEdges;
/// Zoomed-out distance regression: sub-pixel world-width ring, polyline and rectangle.
#[derive(Scene, Default)]
pub struct DistanceZoomOut;

/// Default proof extent (density 2 / standard).
pub const EXTENT: [u32; 2] = [640, 480];
/// Output pixels per unit at `EXTENT` for `Camera2d::exactly(20.0, 15.0)`.
pub const DENSITY: f32 = 32.0;

/// Colour of the 40x30 aligned rectangle.
pub const RECT_COLOR: Color = Color::rgb(0.2, 0.5, 0.9);
/// Colour of the 30-degree line, ring, polyline and discs.
pub const INK: Color = Color::rgb(0.9, 0.6, 0.2);
/// Colour of the layer-1 shape covering layer 0 and covered by layer 2.
pub const LAYER1: Color = Color::rgb(0.0, 1.0, 0.0);
/// Lit scene background (linear grey).
pub const LIT_BG: [f32; 3] = [0.5, 0.5, 0.5];
/// Lit scene ambient colour.
pub const AMBIENT: Color = Color::rgb(0.1, 0.15, 0.25);
/// Lit / unlit rectangle colour.
pub const LIT_RECT: Color = Color::rgb(0.8, 0.6, 0.4);
/// Glow rectangle colour.
pub const GLOW_RECT: Color = Color::rgb(0.25, 0.25, 0.25);

/// 30-degree line endpoints in world units (length 6.0 units, angle 30 deg, width 8 px = 0.25 u).
pub const LINE30_A: [f32; 2] = [-7.0, -4.0];
pub const LINE30_B: [f32; 2] = [-1.803_847_5, -1.0];
pub const LINE30_WIDTH: f32 = 0.25;

/// Ring centre, radius and width in world units (radius 64 px, width 4 px).
pub const RING_AT: [f32; 2] = [5.0, -3.0];
pub const RING_RADIUS: f32 = 2.0;
pub const RING_WIDTH: f32 = 0.125;

/// Polyline of six points in world units, width 8 px = 0.25 u.
pub const POLYLINE: [[f32; 2]; 6] = [
    [-8.0, 4.0],
    [-6.0, 6.0],
    [-4.0, 3.0],
    [-2.0, 6.0],
    [0.0, 3.0],
    [2.0, 5.0],
];
pub const POLYLINE_WIDTH: f32 = 0.25;

/// Disc specifications: `(centre, radius_world, diameter_px)`.
pub const DISCS: [([f32; 2], f32, f32); 3] = [
    ([-8.0, 5.0], 0.125, 8.0),
    ([-5.0, 5.0], 1.0, 64.0),
    ([2.0, 0.0], 6.25, 400.0),
];

fn draw_rects(mut draw: Draw2d<'_>) {
    // 40x30 px at x in [100, 140), y in [100, 130) on 640x480 at 32 px/unit:
    // world x: (100 - 320)/32 = -6.875 .. (140 - 320)/32 = -5.625
    // world y: (240 - 130)/32 = 3.4375 .. (240 - 100)/32 = 4.375
    let _ = draw
        .rect(Rect::new(vec2(-6.875, 3.4375), vec2(-5.625, 4.375)))
        .color(RECT_COLOR);
    // 40x30 px white at half alpha at x in [200, 240), y in [100, 130):
    // world x: (200 - 320)/32 = -3.75 .. (240 - 320)/32 = -2.5
    let _ = draw
        .rect(Rect::new(vec2(-3.75, 3.4375), vec2(-2.5, 4.375)))
        .color(Color::rgba(1.0, 1.0, 1.0, 0.5));
}

fn draw_rect_full(mut draw: Draw2d<'_>) {
    let _ = draw
        .rect(Rect::centered(Vec2::ZERO, 20, 15))
        .color(Color::rgba(1.0, 1.0, 1.0, 0.5));
}

fn draw_lines(mut draw: Draw2d<'_>) {
    let _ = draw.line(vec2(-4, 1), vec2(4, 1)).color(Color::WHITE);
    let _ = draw.line(vec2(0, -3), vec2(0, 3)).color(Color::WHITE);
}

fn draw_geometry(mut draw: Draw2d<'_>) {
    let _ = draw
        .line(
            vec2(LINE30_A[0], LINE30_A[1]),
            vec2(LINE30_B[0], LINE30_B[1]),
        )
        .width(LINE30_WIDTH)
        .color(INK);
    let _ = draw
        .ring(vec2(RING_AT[0], RING_AT[1]), RING_RADIUS)
        .width(RING_WIDTH)
        .color(INK);
    let pts: Vec<Vec2> = POLYLINE.iter().map(|&[x, y]| vec2(x, y)).collect();
    let _ = draw.polyline(&pts).width(POLYLINE_WIDTH).color(INK);
    // Layer 1 rectangle covering layer 0 sprite at (6, 4) and covered by layer 2 at (7, 4).
    let _ = draw
        .rect(Rect::centered(vec2(6.5, 4.0), 2, 1))
        .color(LAYER1)
        .layer(1);
}

fn draw_discs(mut draw: Draw2d<'_>) {
    for &([x, y], radius, _) in &DISCS {
        let _ = draw.circle(vec2(x, y), radius).color(INK);
    }
}

fn draw_lit_shapes(mut draw: Draw2d<'_>) {
    let _ = draw.rect(Rect::centered(vec2(-5, 0), 2, 2)).color(LIT_RECT);
    let _ = draw
        .rect(Rect::centered(vec2(0, 0), 2, 2))
        .color(LIT_RECT)
        .unlit();
    let _ = draw
        .rect(Rect::centered(vec2(5, 0), 2, 2))
        .color(GLOW_RECT)
        .glow(1.0)
        .unlit();
}

fn draw_subpixel_edges(mut draw: Draw2d<'_>) {
    // 1. Clipped short trailing dash (0.16 px long x 8 px wide) on an 8-px dashed line.
    let _ = draw
        .line(vec2(-6.0, 4.0), vec2(-1.995, 4.0))
        .width(0.25)
        .dashed(1.0, 1.0)
        .color(Color::WHITE);
    // 2. 1.5-output-pixel stroke at a subpixel y offset.
    let _ = draw
        .line(vec2(-3.0, -4.0 + 0.4 / 32.0), vec2(3.0, -4.0 + 0.4 / 32.0))
        .width(1.5 / 32.0)
        .color(Color::WHITE);
    // 3. Dashed polyline whose third dash crosses the interior vertex (4.0, 3.5).
    let path = [vec2(2.0, 3.0), vec2(4.0, 3.5), vec2(6.0, 3.0)];
    let _ = draw
        .polyline(&path)
        .width(0.25)
        .dashed(0.5, 0.35)
        .color(Color::WHITE);
}

fn draw_distance_zoom_out(mut draw: Draw2d<'_>) {
    // Under Camera2d::exactly(80.0, 60.0) at 640x480 (8 px/unit), 0.08 units = 0.64 px.
    let _ = draw.ring(vec2(-12.0, 0.0), 6.0).width(0.08).color(INK);
    let path = [vec2(0, -4), vec2(10, 4), vec2(20, -4)];
    let _ = draw.polyline(&path).width(0.08).color(INK);
    let _ = draw
        .rect(Rect::centered(vec2(0, 14), 24.0, 0.08))
        .color(INK);
}

pub fn rects(scene: &mut Scene<Rects>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.each_frame(draw_rects);
}

pub fn rect_full(scene: &mut Scene<RectFull>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.each_frame(draw_rect_full);
}

pub fn lines_zoom1(scene: &mut Scene<LinesZoom1>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.each_frame(draw_lines);
}

pub fn lines_zoom_half(scene: &mut Scene<LinesZoomHalf>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(40.0, 30.0));
    scene.each_frame(draw_lines);
}

pub fn lines_zoom2(scene: &mut Scene<LinesZoom2>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(10.0, 7.5));
    scene.each_frame(draw_lines);
}

pub fn geometry(scene: &mut Scene<Geometry>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.on_enter(rules::spawn_layered);
    scene.each_frame(draw_geometry);
}

pub fn discs(scene: &mut Scene<Discs>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.each_frame(draw_discs);
}

pub fn lit_shapes(scene: &mut Scene<LitShapes>) {
    let [r, g, b] = LIT_BG;
    scene.background(Color::rgb(r, g, b));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.lighting(Lighting2d::ambient(AMBIENT));
    scene.each_frame(draw_lit_shapes);
}

pub fn subpixel_edges(scene: &mut Scene<SubpixelEdges>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(20.0, 15.0));
    scene.each_frame(draw_subpixel_edges);
}

pub fn distance_zoom_out(scene: &mut Scene<DistanceZoomOut>) {
    scene.background(Color::rgb(0.0, 0.0, 0.0));
    scene.camera(Camera2d::exactly(80.0, 60.0));
    scene.each_frame(draw_distance_zoom_out);
}

/// Build the proof game with `first` as the starting scene.
pub fn game(rules: Option<thrum::RulesModule>, first: &str) -> Game {
    game_with_capacity(rules, first, 256)
}

/// Build the proof game with an explicit `max_entities` capacity (used to trigger a
/// scene-rebuilding live reload).
pub fn game_with_capacity(rules: Option<thrum::RulesModule>, first: &str, capacity: u32) -> Game {
    let mut game = Game::new("DrawShapes");
    if let Some(rules) = rules {
        game = game.add(rules);
    }
    let game = game.max_entities(capacity).tick_rate(10);
    match first {
        "RectFull" => game
            .scene(rect_full)
            .scene(rects)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(discs)
            .scene(lit_shapes)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
        "LinesZoom1" => game
            .scene(lines_zoom1)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(discs)
            .scene(lit_shapes)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
        "LinesZoomHalf" => game
            .scene(lines_zoom_half)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(discs)
            .scene(lit_shapes)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
        "LinesZoom2" => game
            .scene(lines_zoom2)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(geometry)
            .scene(discs)
            .scene(lit_shapes)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
        "Geometry" => game
            .scene(geometry)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(discs)
            .scene(lit_shapes)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
        "Discs" => game
            .scene(discs)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(lit_shapes)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
        "LitShapes" => game
            .scene(lit_shapes)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(discs)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
        "SubpixelEdges" => game
            .scene(subpixel_edges)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(discs)
            .scene(lit_shapes)
            .scene(distance_zoom_out),
        "DistanceZoomOut" => game
            .scene(distance_zoom_out)
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(discs)
            .scene(lit_shapes)
            .scene(subpixel_edges),
        _ => game
            .scene(rects)
            .scene(rect_full)
            .scene(lines_zoom1)
            .scene(lines_zoom_half)
            .scene(lines_zoom2)
            .scene(geometry)
            .scene(discs)
            .scene(lit_shapes)
            .scene(subpixel_edges)
            .scene(distance_zoom_out),
    }
}

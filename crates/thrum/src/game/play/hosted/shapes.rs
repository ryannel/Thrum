//! Embedded shape sheet and drawn-shape expansion into frame rows of the scene's one sprite draw.

use thrum_render::sprite::{EmbeddedSheet, SpriteRect, SpriteRow, SpriteScene};

use crate::{Camera2d, Shape2d, Transform2d, frame::look::Shape};

use super::sprite_pose;

pub(super) fn shape_row(shape: Shape2d, at: Transform2d) -> SpriteRow {
    let pose = sprite_pose(at);
    let frame = match shape.shape {
        Shape::Rect => 3,
        Shape::Circle => 1,
        Shape::Triangle => 2,
    };
    SpriteRow {
        scale: [
            shape.size.x.float() * pose.scale[0],
            shape.size.y.float() * pose.scale[1],
        ],
        rotation: pose.rotation,
        tint: shape.color.0.map(crate::Num::float),
        ..SpriteRow::new(frame, pose.position)
    }
}

/// Build the hosted 2D sprite scene with the SDK's embedded shape sheet and its centred,
/// analytic-box and analytic-disc frame flags. Shared by `Hosted::new` and live reload's
/// `reload::install_program` so a scene rebuild preserves every shape pivot and sampler kind.
pub(super) fn shape_sprite_scene(frame_capacity: u32) -> SpriteScene {
    let mut scene = SpriteScene::new(shape_sheet(), frame_capacity);
    scene.sheets[0].centred_frames = vec![1, 2, 3, 4, 5, 6];
    scene.sheets[0].box_frames = vec![4];
    scene.sheets[0].disc_frames = vec![5];
    scene
}

fn shape_sheet() -> EmbeddedSheet {
    const SIDE: i32 = 16;
    let pixels: Vec<_> = (0..SIDE)
        .flat_map(|y| {
            (0..4).flat_map(move |shape| {
                (0..SIDE).flat_map(move |x| {
                    let dx = 2 * x + 1 - SIDE;
                    let dy = 2 * y + 1 - SIDE;
                    match shape {
                        1 => {
                            if dx * dx + dy * dy < SIDE * SIDE {
                                [255; 4]
                            } else {
                                [0; 4]
                            }
                        }
                        2 => {
                            if dx.abs() <= i32::midpoint(SIDE, dy) {
                                [255; 4]
                            } else {
                                [0; 4]
                            }
                        }
                        3 => {
                            #[expect(
                                clippy::cast_precision_loss,
                                reason = "small 16x16 texel coords"
                            )]
                            let r = (dx as f32).hypot(dy as f32) / (SIDE as f32);
                            let alpha = if r <= 0.35 {
                                255
                            } else if r >= 1.0 {
                                0
                            } else {
                                let t = (1.0 - r) / 0.65;
                                let s = t * t * (3.0 - 2.0 * t);
                                #[expect(
                                    clippy::cast_possible_truncation,
                                    clippy::cast_sign_loss,
                                    reason = "smoothstep alpha in 0..=255"
                                )]
                                {
                                    (s * 255.0).round() as u8
                                }
                            };
                            [255, 255, 255, alpha]
                        }
                        _ => [255; 4],
                    }
                })
            })
        })
        .collect();
    let side = SIDE.unsigned_abs();
    EmbeddedSheet {
        extent: [side * 4, side],
        rgba: pixels.into(),
        frames: vec![
            // 0: 16x16 white rect, top-left pivot (background, bars, bursts).
            SpriteRect {
                origin: [0, 0],
                size: [side; 2],
            },
            // 1: 16x16 circle, centred pivot (Shape2d::circle).
            SpriteRect {
                origin: [side, 0],
                size: [side; 2],
            },
            // 2: 16x16 triangle, centred pivot (Shape2d::triangle).
            SpriteRect {
                origin: [side * 2, 0],
                size: [side; 2],
            },
            // 3: 16x16 white rect, centred pivot (Shape2d::rect).
            SpriteRect {
                origin: [0, 0],
                size: [side; 2],
            },
            // 4: 1x1 white pixel, centred pivot (Draw2d rect, line, polyline, ring).
            SpriteRect {
                origin: [0, 0],
                size: [1, 1],
            },
            // 5: 16x16 analytic disc, centred pivot (Draw2d circle).
            SpriteRect {
                origin: [0, 0],
                size: [side; 2],
            },
            // 6: 16x16 radial soft dot, centred pivot (particle default sprite).
            SpriteRect {
                origin: [side * 3, 0],
                size: [side; 2],
            },
        ]
        .into(),
        texels_per_unit: 16.0,
    }
}

pub(super) fn push_particles(
    assets: &super::AssetReader,
    looks: &crate::frame::look::Looks,
    rows: &mut Vec<SpriteRow>,
) {
    const FRAME_SOFT_DOT: u32 = 6;
    let Some(particles) = looks.particles.as_deref() else {
        return;
    };
    if particles.settled.is_empty() {
        return;
    }
    rows.reserve(particles.settled.len());
    for (p, &art) in particles.settled.iter().zip(&particles.settled_art) {
        let position = [f64::from(p.at[0]), f64::from(p.at[1])];
        let mut row = match art {
            crate::frame::particle::ParticleArt::SoftDot => {
                SpriteRow::new(FRAME_SOFT_DOT, position)
            }
            crate::frame::particle::ParticleArt::Frame(id) => {
                let Some(frame) = assets.catalog.frames.get(&id) else {
                    continue;
                };
                let Some(row) = assets.frame(frame, position) else {
                    continue;
                };
                row
            }
            crate::frame::particle::ParticleArt::Clip(id) => {
                let Some(clip) = assets.catalog.clips.get(&id) else {
                    continue;
                };
                let Some(frame) = clip.frame(p.age) else {
                    continue;
                };
                let Some(row) = assets.frame(frame, position) else {
                    continue;
                };
                row
            }
        };
        row.scale = [p.size, p.size];
        row.rotation = p.turn;
        row.tint = p.color;
        row.layer = p.layer;
        row.unlit = if p.unlit { 1.0 } else { 0.0 };
        row.additive = p.glow;
        rows.push(row);
    }
}

pub(super) fn push_drawn_shapes(
    rows: &mut Vec<SpriteRow>,
    shapes: &[crate::DrawnShape],
    camera: Camera2d,
    extent: [f32; 2],
    density: f32,
) {
    if shapes.is_empty() {
        return;
    }
    let view = crate::frame::shape::ShapeView::from_camera(camera, Some(extent));
    for shape in shapes {
        push_drawn_shape(rows, shape, camera, extent, density, view);
    }
}

fn push_drawn_shape(
    rows: &mut Vec<SpriteRow>,
    shape: &crate::DrawnShape,
    camera: Camera2d,
    extent: [f32; 2],
    density: f32,
    view: crate::frame::shape::ShapeView,
) {
    const UNIT_TEXELS: f32 = 16.0;
    const FRAME_PIXEL: u32 = 4;
    const FRAME_DISC: u32 = 5;

    let tint = shape.color.0.map(crate::Num::float);
    let layer = shape.layer;
    let sort = shape.sort.map(f64::from);
    let unlit = if shape.unlit { 1.0 } else { 0.0 };
    let additive = shape.glow;
    let base = |frame: u32, position: [f64; 2], scale: [f32; 2], rotation: f32| SpriteRow {
        layer,
        sort,
        tint,
        unlit,
        additive,
        scale,
        rotation,
        ..SpriteRow::new(frame, position)
    };

    let mut emit_segment = |mut a: [f32; 2],
                            mut b: [f32; 2],
                            width: f32,
                            hairline: bool,
                            ext_start: f32,
                            ext_end: f32| {
        if hairline {
            let shown = camera.shown();
            if (b[1] - a[1]).abs() <= 1e-6 {
                let screen_y = extent[1] * 0.5 - (a[1] - shown[1]) * density;
                let snapped_y = shown[1] + (extent[1] * 0.5 - (screen_y.floor() + 0.5)) / density;
                a[1] = snapped_y;
                b[1] = snapped_y;
            } else if (b[0] - a[0]).abs() <= 1e-6 {
                let screen_x = extent[0] * 0.5 + (a[0] - shown[0]) * density;
                let snapped_x = shown[0] + ((screen_x.floor() + 0.5) - extent[0] * 0.5) / density;
                a[0] = snapped_x;
                b[0] = snapped_x;
            }
        }
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy);
        if len <= 1e-9 {
            let dot = width.max(ext_start + ext_end);
            rows.push(base(
                FRAME_PIXEL,
                [f64::from(a[0]), f64::from(a[1])],
                [dot * UNIT_TEXELS, width * UNIT_TEXELS],
                0.0,
            ));
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let shift = 0.5 * (ext_end - ext_start);
        let mid_x = f32::midpoint(a[0], b[0]) + ux * shift;
        let mid_y = f32::midpoint(a[1], b[1]) + uy * shift;
        let total = len + ext_start + ext_end;
        rows.push(base(
            FRAME_PIXEL,
            [f64::from(mid_x), f64::from(mid_y)],
            [total * UNIT_TEXELS, width * UNIT_TEXELS],
            dy.atan2(dx),
        ));
    };

    match &shape.kind {
        crate::DrawnShapeKind::Rect => {
            rows.push(base(
                FRAME_PIXEL,
                [f64::from(shape.at.x.float()), f64::from(shape.at.y.float())],
                [
                    shape.size.x.float() * UNIT_TEXELS,
                    shape.size.y.float() * UNIT_TEXELS,
                ],
                0.0,
            ));
        }
        crate::DrawnShapeKind::Circle => {
            rows.push(base(
                FRAME_DISC,
                [f64::from(shape.at.x.float()), f64::from(shape.at.y.float())],
                [shape.size.x.float(), shape.size.y.float()],
                0.0,
            ));
        }
        crate::DrawnShapeKind::Shape(spec) => {
            let frame = match spec.shape {
                Shape::Rect => 3,
                Shape::Circle => 1,
                Shape::Triangle => 2,
            };
            rows.push(base(
                frame,
                [f64::from(shape.at.x.float()), f64::from(shape.at.y.float())],
                [spec.size.x.float(), spec.size.y.float()],
                0.0,
            ));
        }
        crate::DrawnShapeKind::Line { to } => {
            let a = [shape.at.x.float(), shape.at.y.float()];
            let b = [to.x.float(), to.y.float()];
            let hairline = shape.width.is_none();
            let width = shape.width.unwrap_or(1.0 / density);
            if let Some([on, off]) = shape.dashed
                && off > 0.0
            {
                crate::frame::shape::for_each_dash(
                    a,
                    b,
                    0.0,
                    on,
                    off,
                    view,
                    width * 0.5,
                    |p0, p1, _, _| {
                        emit_segment(p0, p1, width, hairline, 0.0, 0.0);
                    },
                );
            } else {
                emit_segment(a, b, width, hairline, 0.0, 0.0);
            }
        }
        crate::DrawnShapeKind::Polyline { points } => {
            if points.len() < 2 {
                return;
            }
            let hairline = shape.width.is_none();
            let width = shape.width.unwrap_or(1.0 / density);
            if let Some([on, off]) = shape.dashed
                && off > 0.0
            {
                let last = points.len() - 2;
                let mut arc = 0.0f32;
                for (index, pair) in points.windows(2).enumerate() {
                    let a = [pair[0].x.float(), pair[0].y.float()];
                    let b = [pair[1].x.float(), pair[1].y.float()];
                    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                    crate::frame::shape::for_each_dash(
                        a,
                        b,
                        arc,
                        on,
                        off,
                        view,
                        width * 0.5,
                        |p0, p1, at_start, at_end| {
                            let ext_start = if index > 0 && at_start {
                                width * 0.5
                            } else {
                                0.0
                            };
                            let ext_end = if index < last && at_end {
                                width * 0.5
                            } else {
                                0.0
                            };
                            emit_segment(p0, p1, width, hairline, ext_start, ext_end);
                        },
                    );
                    arc += length;
                }
            } else {
                let last = points.len() - 2;
                for (index, pair) in points.windows(2).enumerate() {
                    let a = [pair[0].x.float(), pair[0].y.float()];
                    let b = [pair[1].x.float(), pair[1].y.float()];
                    let ext_start = if index > 0 { width * 0.5 } else { 0.0 };
                    let ext_end = if index < last { width * 0.5 } else { 0.0 };
                    emit_segment(a, b, width, hairline, ext_start, ext_end);
                }
            }
        }
        crate::DrawnShapeKind::Ring => {
            let radius = shape.size.x.float() * 0.5;
            let centre = [shape.at.x.float(), shape.at.y.float()];
            let width = shape.width.unwrap_or(1.0 / density);
            let segments = shape.rows.max(12);
            #[expect(clippy::cast_precision_loss, reason = "segment count is at most 128")]
            let step = std::f32::consts::TAU / segments as f32;
            let half = step * 0.5;
            let r_mid = radius * half.cos();
            let seg_len = 2.0 * (r_mid + width * 0.5) * half.tan() + 0.25 / density;
            for i in 0..segments {
                #[expect(clippy::cast_precision_loss, reason = "segment index is at most 128")]
                let mid_angle = (i as f32 + 0.5) * step;
                let pos = [
                    f64::from(centre[0] + r_mid * mid_angle.cos()),
                    f64::from(centre[1] + r_mid * mid_angle.sin()),
                ];
                rows.push(base(
                    FRAME_PIXEL,
                    pos,
                    [seg_len * UNIT_TEXELS, width * UNIT_TEXELS],
                    mid_angle + std::f32::consts::FRAC_PI_2,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_shapes_leave_frame_rows_unchanged() {
        let before = vec![SpriteRow::new(0, [1.0, 2.0])];
        let mut rows = before.clone();
        push_drawn_shapes(
            &mut rows,
            &[],
            Camera2d::exactly(20.0, 15.0),
            [640.0, 480.0],
            32.0,
        );
        assert_eq!(rows.len(), before.len());
        assert_eq!(rows[0].frame, before[0].frame);
        assert_eq!(rows[0].position, before[0].position);
        assert_eq!(rows[0].scale, before[0].scale);
        assert_eq!(rows[0].tint, before[0].tint);
    }

    #[test]
    fn shape_sprite_scene_configures_centred_box_and_disc_frames() {
        let scene = shape_sprite_scene(64);
        assert_eq!(scene.sheets[0].centred_frames, vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(scene.sheets[0].box_frames, vec![4]);
        assert_eq!(scene.sheets[0].disc_frames, vec![5]);
    }
}

//! RENDER-2D WP16.2: the SDK's play host submits crisp rectangles, 1-output-pixel lines,
//! angled lines, discs, rings, polylines, layered shapes and lit/unlit/glowing shapes on Metal.
//! Shares `draw_shapes_tests/proof.rs` and `rules.rs` with the Chrome WebGPU proof (WP16.3).

#[cfg(target_os = "macos")]
use std::{error::Error, fmt::Write as _, path::PathBuf, time::Duration};

#[cfg(target_os = "macos")]
use thrum_app::offscreen::Offscreen;
#[cfg(target_os = "macos")]
use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    synthetic::CaptureSource,
};

#[cfg(target_os = "macos")]
use super::Hosted;

#[cfg(target_os = "macos")]
#[expect(
    unreachable_pub,
    reason = "a hosted proof game makes these its crate's public rules"
)]
mod rules;

#[cfg(target_os = "macos")]
#[expect(unreachable_pub, reason = "a hosted proof game makes these public")]
mod proof;

#[cfg(all(target_os = "macos", feature = "outdoors"))]
mod cards;
#[cfg(target_os = "macos")]
mod moving;
#[cfg(target_os = "macos")]
mod outdoors;
#[cfg(target_os = "macos")]
mod scene3d;

#[cfg(target_os = "macos")]
use proof::{
    AMBIENT, DENSITY, DISCS, EXTENT, GLOW_RECT, INK, LAYER1, LINE30_A, LINE30_B, LINE30_WIDTH,
    LIT_BG, LIT_RECT, POLYLINE, RECT_COLOR, RING_AT, RING_RADIUS, RING_WIDTH,
};

#[cfg(target_os = "macos")]
type Outcome<T = ()> = Result<T, Box<dyn Error>>;

#[cfg(target_os = "macos")]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a clamped code fits a byte"
)]
fn code(linear: f32) -> u8 {
    let encoded = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(target_os = "macos")]
fn codes(color: crate::Color) -> [u8; 3] {
    let [r, g, b, _] = color.0.map(crate::Num::float);
    [code(r), code(g), code(b)]
}

#[cfg(target_os = "macos")]
fn within_one(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 1)
}

#[cfg(target_os = "macos")]
struct Image {
    extent: [u32; 2],
    rgba: Vec<u8>,
}

#[cfg(target_os = "macos")]
impl Image {
    fn px(&self, x: u32, y: u32) -> [u8; 3] {
        let i = (y as usize * self.extent[0] as usize + x as usize) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "proof coordinates lie inside the picture"
    )]
    fn at_world(&self, world: [f32; 2], density: f32) -> [u8; 3] {
        let x = (self.extent[0] as f32 * 0.5 + world[0] * density).floor() as u32;
        let y = (self.extent[1] as f32 * 0.5 - world[1] * density).floor() as u32;
        self.px(x, y)
    }

    #[expect(clippy::cast_precision_loss, reason = "image coordinates fit f32")]
    fn world_of_px(&self, x: u32, y: u32, density: f32) -> [f32; 2] {
        [
            (x as f32 + 0.5 - self.extent[0] as f32 * 0.5) / density,
            (self.extent[1] as f32 * 0.5 - (y as f32 + 0.5)) / density,
        ]
    }
}

#[cfg(target_os = "macos")]
fn render_scene(
    scene: &str,
    extent: [u32; 2],
    device: &OpenedDevice,
    output: &std::path::Path,
    tag: &str,
) -> Outcome<Image> {
    let assets = super::sprite_looks_tests::cooked()?;
    let game = proof::game(None, scene).test()?;
    assets.verify(&game)?;
    let cooked = assets.store.clone().map(Into::into);
    let mut host = Offscreen::new(
        Hosted::new(game, assets, cooked)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        extent,
    )?;
    for frame in 0..4 {
        host.step_at(Duration::from_millis(100 * frame))?;
        super::super::mac::wait_frames(&mut host)?;
    }
    host.enable_capture(1)?;
    assert!(host.step_at(Duration::from_millis(450))?.submitted);
    let submitted = super::sprite_looks_tests::readback(&mut host)?;
    assert_eq!(submitted.pixel_source, CaptureSource::Sdr);
    assert_eq!(submitted.extent, extent);
    let stats = submitted.sample.sprites.ok_or("sprite pass recorded")?;
    assert_eq!((stats.pending_sheet_rows, stats.missing_frame_rows), (0, 0));
    let path = output.join(format!("{tag}.png"));
    image::save_buffer(
        &path,
        &submitted.rgba,
        extent[0],
        extent[1],
        image::ColorType::Rgba8,
    )?;
    Ok(Image {
        extent,
        rgba: submitted.rgba,
    })
}

/// (1) Aligned 40x30 rectangle, 40x30 half-alpha white (code 188), and full-view half-alpha white.
#[cfg(target_os = "macos")]
fn check_rects(device: &OpenedDevice, output: &std::path::Path, log: &mut String) -> Outcome {
    let img = render_scene("Rects", EXTENT, device, output, "rects")?;
    let expected = codes(RECT_COLOR);
    let black = [0, 0, 0];
    let half_white = [188, 188, 188];
    for y in 98..132 {
        for x in 98..142 {
            let inside = (100..140).contains(&x) && (100..130).contains(&y);
            let want = if inside { expected } else { black };
            let got = img.px(x, y);
            if !within_one(got, want) {
                return Err(
                    format!("(1) 40x30 rect pixel ({x},{y}): got {got:?}, want {want:?}").into(),
                );
            }
        }
    }
    for y in 98..132 {
        for x in 198..242 {
            let inside = (200..240).contains(&x) && (100..130).contains(&y);
            let want = if inside { half_white } else { black };
            let got = img.px(x, y);
            if !within_one(got, want) {
                return Err(format!(
                    "(1) half-alpha rect pixel ({x},{y}): got {got:?}, want {want:?}"
                )
                .into());
            }
        }
    }
    let full = render_scene("RectFull", EXTENT, device, output, "rect_full")?;
    for y in [0, 1, 240, 478, 479] {
        for x in [0, 1, 320, 638, 639] {
            let got = full.px(x, y);
            if !within_one(got, half_white) {
                return Err(format!(
                    "(1) full-view rect pixel ({x},{y}): got {got:?}, want {half_white:?}"
                )
                .into());
            }
        }
    }
    writeln!(
        log,
        "(1) rects: 40x30 exact, half-alpha 188, full-view 188 OK"
    )?;
    Ok(())
}

/// (2) Horizontal and vertical 1-output-pixel lines at zooms 0.5, 1, 2 and densities 1, 2.
#[cfg(target_os = "macos")]
fn check_hairlines(device: &OpenedDevice, output: &std::path::Path, log: &mut String) -> Outcome {
    for (scene, zoom_name, world_w) in [
        ("LinesZoomHalf", "z0.5", 40.0_f32),
        ("LinesZoom1", "z1", 20.0_f32),
        ("LinesZoom2", "z2", 10.0_f32),
    ] {
        for (density_name, extent) in [("d1", [320u32, 240u32]), ("d2", [640u32, 480u32])] {
            let tag = format!("lines_{zoom_name}_{density_name}");
            let img = render_scene(scene, extent, device, output, &tag)?;
            #[expect(clippy::cast_precision_loss, reason = "extent fits f32")]
            let ppu = extent[0] as f32 / world_w;
            // Check horizontal line at y = 1.0, x in [-3.5, -0.5] and [0.5, 3.5] (avoiding x=0 crossing).
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "coordinates lie inside the picture"
            )]
            let x_from = (extent[0] as f32 * 0.5 - 3.5 * ppu).ceil() as u32;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "coordinates lie inside the picture"
            )]
            let x_mid_l = (extent[0] as f32 * 0.5 - 0.5 * ppu).floor() as u32;
            for x in x_from..=x_mid_l {
                let lit_rows: Vec<u32> = (0..extent[1]).filter(|&y| img.px(x, y)[0] > 10).collect();
                if lit_rows.len() != 1 || img.px(x, lit_rows[0])[0] < 254 {
                    return Err(
                        format!("(2) {tag} horizontal col {x}: lit rows {lit_rows:?}").into(),
                    );
                }
            }
            // Check vertical line at x = 0.0, y in [-2.5, -0.5] (avoiding y=1 crossing).
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "coordinates lie inside the picture"
            )]
            let y_top = (extent[1] as f32 * 0.5 + 0.5 * ppu).ceil() as u32;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "coordinates lie inside the picture"
            )]
            let y_bot = (extent[1] as f32 * 0.5 + 2.5 * ppu).floor() as u32;
            for y in y_top..=y_bot {
                let lit_cols: Vec<u32> = (0..extent[0]).filter(|&x| img.px(x, y)[0] > 10).collect();
                if lit_cols.len() != 1 || img.px(lit_cols[0], y)[0] < 254 {
                    return Err(format!("(2) {tag} vertical row {y}: lit cols {lit_cols:?}").into());
                }
            }
        }
    }
    writeln!(
        log,
        "(2) hairlines: 1 output pixel wide at zooms 0.5/1/2 and densities 1/2 OK"
    )?;
    Ok(())
}

/// (3) 8px 30-degree line, (5) ring, (6) 6-point polyline corners, (7) layer 0/1/2 ordering.
#[cfg(target_os = "macos")]
fn check_geometry(device: &OpenedDevice, output: &std::path::Path, log: &mut String) -> Outcome {
    let img = render_scene("Geometry", EXTENT, device, output, "geometry")?;
    let ink = codes(INK);
    let black = [0, 0, 0];

    // (3) 30-degree line: check every pixel in its bounding box.
    let dx = LINE30_B[0] - LINE30_A[0];
    let dy = LINE30_B[1] - LINE30_A[1];
    let len = dx.hypot(dy);
    let ux = dx / len;
    let uy = dy / len;
    let half_w_px = LINE30_WIDTH * 0.5 * DENSITY;
    let len_px = len * DENSITY;
    let mut inside_checked = 0u32;
    let mut outside_checked = 0u32;
    for y in 260..425 {
        for x in 80..280 {
            let w = img.world_of_px(x, y, DENSITY);
            let rx = (w[0] - LINE30_A[0]) * DENSITY;
            let ry = (w[1] - LINE30_A[1]) * DENSITY;
            let along = rx * ux + ry * uy;
            let perp = (-rx * uy + ry * ux).abs();
            // Distance outside true rectangle [0, len_px] x [-half_w_px, +half_w_px].
            let out_along = if along < 0.0 {
                -along
            } else if along > len_px {
                along - len_px
            } else {
                0.0
            };
            let out_perp = (perp - half_w_px).max(0.0);
            let dist_out = out_along.hypot(out_perp);
            if dist_out > 1.05 {
                outside_checked += 1;
                if img.px(x, y) != black {
                    return Err(format!(
                        "(3) 30-deg line leaked at ({x},{y}) dist_out={dist_out:.2}: {:?}",
                        img.px(x, y)
                    )
                    .into());
                }
            } else if along > 1.05 && along < len_px - 1.05 && perp < half_w_px - 1.05 {
                inside_checked += 1;
                if !within_one(img.px(x, y), ink) {
                    return Err(format!(
                        "(3) 30-deg line short inside at ({x},{y}): {:?} vs {ink:?}",
                        img.px(x, y)
                    )
                    .into());
                }
            }
        }
    }
    assert!(inside_checked > 500 && outside_checked > 500);
    writeln!(
        log,
        "(3) 30-deg 8px line: {inside_checked} interior, {outside_checked} exterior OK"
    )?;

    // (5) Ring: ink within width + 1px of true circle, and no gap between segments.
    let r_px = RING_RADIUS * DENSITY;
    let half_ring_px = RING_WIDTH * 0.5 * DENSITY;
    for y in 250..420 {
        for x in 400..560 {
            let w = img.world_of_px(x, y, DENSITY);
            let d_px = ((w[0] - RING_AT[0]) * DENSITY).hypot((w[1] - RING_AT[1]) * DENSITY);
            if (d_px - r_px).abs() > half_ring_px + 1.05 && img.px(x, y) != black {
                return Err(format!(
                    "(5) ring leaked at ({x},{y}) d_px={d_px:.2} r_px={r_px:.2}: {:?}",
                    img.px(x, y)
                )
                .into());
            }
        }
    }
    for deg in 0_u16..360 {
        let a = f32::from(deg).to_radians();
        let wx = RING_AT[0] + RING_RADIUS * a.cos();
        let wy = RING_AT[1] + RING_RADIUS * a.sin();
        let p = img.at_world([wx, wy], DENSITY);
        if p[0] < 100 {
            return Err(format!("(5) ring gap at {deg} deg ({wx:.2},{wy:.2}): {p:?}").into());
        }
    }
    writeln!(
        log,
        "(5) ring: bounds within width+1px and 360/360 angles solid OK"
    )?;

    // (6) Polyline of 6 points: no background pixel inside each of the 4 interior corners.
    for corner in &POLYLINE[1..5] {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "corner lies inside image"
        )]
        let cx = (EXTENT[0] as f32 * 0.5 + corner[0] * DENSITY).floor() as u32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "corner lies inside image"
        )]
        let cy = (EXTENT[1] as f32 * 0.5 - corner[1] * DENSITY).floor() as u32;
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                if dx * dx + dy * dy <= 4 {
                    let p = img.px(cx.saturating_add_signed(dx), cy.saturating_add_signed(dy));
                    if p == black {
                        return Err(format!(
                            "(6) polyline corner {corner:?} has background pixel at offset ({dx},{dy})"
                        )
                        .into());
                    }
                }
            }
        }
    }
    writeln!(
        log,
        "(6) polyline: all 4 interior corners solid (no background pixel) OK"
    )?;

    // (7) Layer 1 shape covers layer 0 sprite at (6, 4) and is covered by layer 2 sprite at (7, 4).
    let over_l0 = img.at_world([6.0, 4.0], DENSITY);
    let under_l2 = img.at_world([7.0, 4.0], DENSITY);
    if !within_one(over_l0, codes(LAYER1)) {
        return Err(format!(
            "(7) layer 1 over layer 0: got {over_l0:?}, want {:?}",
            codes(LAYER1)
        )
        .into());
    }
    if !within_one(under_l2, codes(rules::LAYER2)) {
        return Err(format!(
            "(7) layer 2 over layer 1: got {under_l2:?}, want {:?}",
            codes(rules::LAYER2)
        )
        .into());
    }
    writeln!(
        log,
        "(7) layering: layer 1 covers layer 0 ({over_l0:?}) and is covered by layer 2 ({under_l2:?}) OK"
    )?;
    Ok(())
}

/// (4) Discs of 8, 64 and 400 output pixels across.
#[cfg(target_os = "macos")]
fn check_discs(device: &OpenedDevice, output: &std::path::Path, log: &mut String) -> Outcome {
    let img = render_scene("Discs", EXTENT, device, output, "discs")?;
    let ink = codes(INK);
    let black = [0, 0, 0];
    for &([cx, cy], radius, diameter_px) in &DISCS {
        let r_px = diameter_px * 0.5;
        let margin = (r_px + 4.0).ceil();
        #[expect(clippy::cast_precision_loss, reason = "extent fits f32")]
        let center_x = EXTENT[0] as f32 * 0.5 + cx * DENSITY;
        #[expect(clippy::cast_precision_loss, reason = "extent fits f32")]
        let center_y = EXTENT[1] as f32 * 0.5 - cy * DENSITY;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to image bounds"
        )]
        let x0 = (center_x - margin).max(0.0) as u32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "clamped to image bounds"
        )]
        let x1 = (center_x + margin).min((EXTENT[0] - 1) as f32) as u32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to image bounds"
        )]
        let y0 = (center_y - margin).max(0.0) as u32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "clamped to image bounds"
        )]
        let y1 = (center_y + margin).min((EXTENT[1] - 1) as f32) as u32;
        let mut inside = 0u32;
        let mut outside = 0u32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let w = img.world_of_px(x, y, DENSITY);
                let d_px = ((w[0] - cx) * DENSITY).hypot((w[1] - cy) * DENSITY);
                if d_px < r_px - 1.05 {
                    inside += 1;
                    if !within_one(img.px(x, y), ink) {
                        return Err(format!(
                            "(4) disc {diameter_px}px (r={radius}) short inside at ({x},{y}) d={d_px:.2}: {:?} vs {ink:?}",
                            img.px(x, y)
                        )
                        .into());
                    }
                } else if d_px > r_px + 1.05 {
                    // Don't collide with other discs' regions.
                    let near_other = DISCS.iter().any(|&([ox, oy], _, od)| {
                        (ox.to_bits() != cx.to_bits() || oy.to_bits() != cy.to_bits())
                            && ((w[0] - ox) * DENSITY).hypot((w[1] - oy) * DENSITY)
                                <= od * 0.5 + 2.0
                    });
                    if !near_other {
                        outside += 1;
                        if img.px(x, y) != black {
                            return Err(format!(
                                "(4) disc {diameter_px}px leaked outside at ({x},{y}) d={d_px:.2}: {:?}",
                                img.px(x, y)
                            )
                            .into());
                        }
                    }
                }
            }
        }
        assert!(inside > 0 && outside > 0);
        writeln!(
            log,
            "(4) disc {diameter_px}px: {inside} interior, {outside} exterior OK"
        )?;
    }
    Ok(())
}

/// (8) Lit, unlit and glowing rectangles in a dark lit scene.
#[cfg(target_os = "macos")]
fn check_lit(device: &OpenedDevice, output: &std::path::Path, log: &mut String) -> Outcome {
    let img = render_scene("LitShapes", EXTENT, device, output, "lit_shapes")?;
    let amb = AMBIENT.0.map(crate::Num::float);
    let rect_lin = LIT_RECT.0.map(crate::Num::float);
    let glow_lin = GLOW_RECT.0.map(crate::Num::float);
    let lit_want = [
        code(rect_lin[0] * amb[0]),
        code(rect_lin[1] * amb[1]),
        code(rect_lin[2] * amb[2]),
    ];
    let unlit_want = codes(LIT_RECT);
    let glow_want = [
        code(LIT_BG[0] * amb[0] + glow_lin[0]),
        code(LIT_BG[1] * amb[1] + glow_lin[1]),
        code(LIT_BG[2] * amb[2] + glow_lin[2]),
    ];
    let lit_got = img.at_world([-5.0, 0.0], DENSITY);
    let unlit_got = img.at_world([0.0, 0.0], DENSITY);
    let glow_got = img.at_world([5.0, 0.0], DENSITY);
    if !within_one(lit_got, lit_want) {
        return Err(format!("(8) lit rect: got {lit_got:?}, want {lit_want:?}").into());
    }
    if !within_one(unlit_got, unlit_want) {
        return Err(format!("(8) unlit rect: got {unlit_got:?}, want {unlit_want:?}").into());
    }
    if !within_one(glow_got, glow_want) {
        return Err(format!("(8) glow rect: got {glow_got:?}, want {glow_want:?}").into());
    }
    writeln!(
        log,
        "(8) lit scene: lit={lit_got:?} (want {lit_want:?}), unlit={unlit_got:?} (want {unlit_want:?}), glow={glow_got:?} (want {glow_want:?}) OK"
    )?;
    Ok(())
}

/// Must Fix 1: clipped short dash, 1.5-px subpixel stroke, and dashed polyline corner.
#[cfg(target_os = "macos")]
fn check_subpixel_edges(
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome {
    let img = render_scene("SubpixelEdges", EXTENT, device, output, "subpixel_edges")?;
    let black = [0, 0, 0];

    // 1. Clipped short dash on 8-px dashed line from (-6, 4) to (-1.995, 4):
    // true outline is x in [128.0, 256.16], y in [108.0, 116.0].
    for y in 0..230 {
        for x in 0..320 {
            let cx = x as f32 + 0.5;
            let cy = y as f32 + 0.5;
            let dx = if cx < 128.0 {
                128.0 - cx
            } else if cx > 256.16 {
                cx - 256.16
            } else {
                0.0
            };
            let dy = if cy < 108.0 {
                108.0 - cy
            } else if cy > 116.0 {
                cy - 116.0
            } else {
                0.0
            };
            if dx.hypot(dy) > 1.05 && img.px(x, y) != black {
                return Err(format!(
                    "(MF1) clipped dash leaked at ({x},{y}) dist={:.2}: {:?}",
                    dx.hypot(dy),
                    img.px(x, y)
                )
                .into());
            }
        }
    }

    // 2. 1.5-px stroke at y = -4.0 + 0.4/32.0 (screen y_center = 367.6, outline [366.85, 368.35]),
    // x in [224.0, 416.0].
    for y in 350..385 {
        for x in 200..440 {
            let cx = x as f32 + 0.5;
            let cy = y as f32 + 0.5;
            let dx = if cx < 224.0 {
                224.0 - cx
            } else if cx > 416.0 {
                cx - 416.0
            } else {
                0.0
            };
            let dy = if cy < 366.85 {
                366.85 - cy
            } else if cy > 368.35 {
                cy - 368.35
            } else {
                0.0
            };
            if dx.hypot(dy) > 1.05 && img.px(x, y) != black {
                return Err(format!(
                    "(MF1) 1.5px stroke leaked at ({x},{y}) dist={:.2}: {:?}",
                    dx.hypot(dy),
                    img.px(x, y)
                )
                .into());
            }
        }
    }

    // 3. Suggestion 3: dashed polyline corner at (4.0, 3.5) -> pixel (448, 128) has no notch.
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            if dx * dx + dy * dy <= 4 {
                let p = img.px(
                    448_u32.saturating_add_signed(dx),
                    128_u32.saturating_add_signed(dy),
                );
                if p == black {
                    return Err(format!(
                        "(S3) dashed polyline corner (448,128) has background pixel at ({dx},{dy})"
                    )
                    .into());
                }
            }
        }
    }
    writeln!(
        log,
        "(MF1/S3) subpixel edges: clipped dash, 1.5px stroke, dashed polyline corner OK"
    )?;
    Ok(())
}

/// Must Fix 1: zoomed-out sub-pixel ring, polyline and thin rectangle (8 px/unit, 0.08 u = 0.64 px).
#[cfg(target_os = "macos")]
fn check_distance_zoom_out(
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome {
    let img = render_scene(
        "DistanceZoomOut",
        EXTENT,
        device,
        output,
        "distance_zoom_out",
    )?;
    let black = [0, 0, 0];
    let ppu = 8.0_f32;
    let half_w = 0.08 * 0.5 * ppu; // 0.32 px

    // 1. Thin rectangle centred at (0, 14), 24x0.08 u -> x in [224, 416], y in [127.68, 128.32].
    for y in 80..180 {
        for x in 0..EXTENT[0] {
            let cx = x as f32 + 0.5;
            let cy = y as f32 + 0.5;
            let dx = if cx < 224.0 {
                224.0 - cx
            } else if cx > 416.0 {
                cx - 416.0
            } else {
                0.0
            };
            let dy = if cy < 127.68 {
                127.68 - cy
            } else if cy > 128.32 {
                cy - 128.32
            } else {
                0.0
            };
            if dx.hypot(dy) > 1.05 && img.px(x, y) != black {
                return Err(format!(
                    "(MF1) zoomed-out rect leaked at ({x},{y}) dist={:.2}: {:?}",
                    dx.hypot(dy),
                    img.px(x, y)
                )
                .into());
            }
        }
    }

    // 2. Sub-pixel ring at (-12, 0) r=6 u (48 px) -> centre (224, 240).
    for y in 185..300 {
        for x in 0..310 {
            let cx = x as f32 + 0.5;
            let cy = y as f32 + 0.5;
            let d = (cx - 224.0).hypot(cy - 240.0);
            if (d - 48.0).abs() > half_w + 1.05 && img.px(x, y) != black {
                return Err(format!(
                    "(MF1) zoomed-out ring leaked at ({x},{y}) d={d:.2}: {:?}",
                    img.px(x, y)
                )
                .into());
            }
        }
    }

    // 3. Sub-pixel polyline [(0, -4), (10, 4), (20, -4)] -> [(320, 272), (400, 208), (480, 272)].
    let dist_seg = |px: f32, py: f32, a: [f32; 2], b: [f32; 2]| -> f32 {
        let vx = b[0] - a[0];
        let vy = b[1] - a[1];
        let t = (((px - a[0]) * vx + (py - a[1]) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
        (px - (a[0] + t * vx)).hypot(py - (a[1] + t * vy))
    };
    for y in 185..340 {
        for x in 312..EXTENT[0] {
            let cx = x as f32 + 0.5;
            let cy = y as f32 + 0.5;
            let d1 = dist_seg(cx, cy, [320.0, 272.0], [400.0, 208.0]);
            let d2 = dist_seg(cx, cy, [400.0, 208.0], [480.0, 272.0]);
            if d1.min(d2) > half_w + 1.05 && img.px(x, y) != black {
                return Err(format!(
                    "(MF1) zoomed-out polyline leaked at ({x},{y}) d={:.2}: {:?}",
                    d1.min(d2),
                    img.px(x, y)
                )
                .into());
            }
        }
    }
    writeln!(
        log,
        "(MF1) distance zoom-out: sub-pixel rect, ring, and polyline bounded within 1px OK"
    )?;
    Ok(())
}

/// Must Fix 2: scene-rebuilding live reload preserves centred pivots, analytic boxes and discs.
#[cfg(all(target_os = "macos", feature = "dev"))]
fn check_live_reload(device: &OpenedDevice, output: &std::path::Path, log: &mut String) -> Outcome {
    for scene in ["Discs", "Geometry"] {
        let fresh = render_scene(
            scene,
            EXTENT,
            device,
            output,
            &format!("reload_fresh_{}", scene.to_lowercase()),
        )?;
        let assets = super::sprite_looks_tests::cooked()?;
        let game = proof::game_with_capacity(None, scene, 256).test()?;
        assets.verify(&game)?;
        let cooked = assets.store.clone().map(Into::into);
        let mut host = Offscreen::new(
            Hosted::new(game, assets, cooked)?,
            &device.device,
            &device.capabilities,
            &device.queue,
            EXTENT,
        )?;
        for frame in 0..2 {
            host.step_at(Duration::from_millis(100 * frame))?;
            super::super::mac::wait_frames(&mut host)?;
        }
        // Trigger scene-rebuilding live reload by changing max_entities from 256 to 512.
        let reloaded_assets = super::sprite_looks_tests::cooked()?;
        let reloaded_game = proof::game_with_capacity(None, scene, 512).test()?;
        reloaded_assets.verify(&reloaded_game)?;
        super::reload::install_program(host.host_mut(), reloaded_game, reloaded_assets, false)?;
        for frame in 2..6 {
            host.step_at(Duration::from_millis(100 * frame))?;
            super::super::mac::wait_frames(&mut host)?;
        }
        host.enable_capture(1)?;
        assert!(host.step_at(Duration::from_millis(650))?.submitted);
        let submitted = super::sprite_looks_tests::readback(&mut host)?;
        let path = output.join(format!("reload_after_{}.png", scene.to_lowercase()));
        image::save_buffer(
            &path,
            &submitted.rgba,
            EXTENT[0],
            EXTENT[1],
            image::ColorType::Rgba8,
        )?;
        if submitted.rgba != fresh.rgba {
            return Err(
                format!("(MF2) {scene} pixels differ after scene-rebuilding live reload").into(),
            );
        }
    }
    writeln!(
        log,
        "(MF2) live reload: Discs and Geometry match fresh launch pixel-for-pixel OK"
    )?;
    Ok(())
}

/// The folder a proof leaves its pictures in, a Metal device and the proof's log.
#[cfg(target_os = "macos")]
fn opened(folder: &str) -> Outcome<(PathBuf, OpenedDevice, String)> {
    let output = std::env::var_os("THRUM_DRAW_SHAPES_OUTPUT").map_or_else(
        || std::env::temp_dir().join(format!("{folder}-{}", std::process::id())),
        PathBuf::from,
    );
    std::fs::create_dir_all(&output)?;
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let log = format!("device={}\n", device.capabilities.adapter().name);
    Ok((output, device, log))
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "device: cooks a sheet and reads submitted Metal pixels for drawn shapes"]
fn draw_shapes_on_metal() -> Outcome {
    let (output, device, mut log) = opened("thrum-draw-shapes")?;
    check_rects(&device, &output, &mut log)?;
    check_hairlines(&device, &output, &mut log)?;
    check_geometry(&device, &output, &mut log)?;
    check_discs(&device, &output, &mut log)?;
    check_lit(&device, &output, &mut log)?;
    check_subpixel_edges(&device, &output, &mut log)?;
    check_distance_zoom_out(&device, &output, &mut log)?;
    #[cfg(feature = "dev")]
    check_live_reload(&device, &output, &mut log)?;
    print!("{log}");
    std::fs::write(output.join("readings.txt"), &log)?;
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "device: reads submitted Metal pixels of 3D scenes and of attached things"]
fn draw_scenes_3d_on_metal() -> Outcome {
    let (output, device, mut log) = opened("thrum-draw-scenes-3d")?;
    scene3d::check(&device, &output, &mut log)?;
    moving::check(&device, &output, &mut log)?;
    outdoors::check(&device, &output, &mut log)?;
    print!("{log}");
    Ok(())
}

#[cfg(all(target_os = "macos", feature = "outdoors"))]
#[test]
#[ignore = "device: a new test program compiles the cloud shaders for up to a minute; then it takes 5 s"]
fn a_storm_closes_the_sky_on_metal() -> Outcome {
    let (output, device, _) = opened("thrum-draw-weather")?;
    outdoors::check_weather(&device, &output)
}

#[cfg(all(target_os = "macos", feature = "outdoors"))]
#[test]
#[ignore = "device: measures cards under a deck in submitted Metal pixels"]
fn cards_get_the_light_of_the_sky_above_them_on_metal() -> Outcome {
    cards::check()
}

#[cfg(all(target_os = "macos", feature = "outdoors"))]
#[test]
#[ignore = "device: measures the ground through a turn of the weather in submitted Metal pixels"]
fn a_closing_sky_darkens_the_ground_evenly_on_metal() -> Outcome {
    cards::check_a_turn()
}

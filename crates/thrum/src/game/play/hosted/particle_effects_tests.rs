//! RENDER-2D WP17.2: particle effects submitted on Metal through the SDK's play host.
//! Shares `particle_effects_tests/proof.rs` and `rules.rs` with the Chrome WebGPU proof (WP17.3).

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

#[cfg(target_os = "macos")]
use proof::{AMBIENT, DENSITY, EXTENT};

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
fn codes_rgb(rgb: [f32; 3]) -> [u8; 3] {
    [code(rgb[0]), code(rgb[1]), code(rgb[2])]
}

#[cfg(target_os = "macos")]
fn within_two(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)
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
    fn world_to_px(&self, world: [f32; 2], density: f32) -> [f32; 2] {
        [
            self.extent[0] as f32 * 0.5 + world[0] * density,
            self.extent[1] as f32 * 0.5 - world[1] * density,
        ]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "proof coordinates lie inside the picture"
    )]
    fn at_world(&self, world: [f32; 2], density: f32) -> [u8; 3] {
        let [fx, fy] = self.world_to_px(world, density);
        self.px(fx.floor() as u32, fy.floor() as u32)
    }
}

#[cfg(target_os = "macos")]
fn build_game_in<S: crate::SceneType>(
    scene: S,
    effects_dir: &std::path::Path,
) -> Outcome<crate::TestGame> {
    let mut game = proof::describe(crate::Game::new("ParticlesProof")).test_in(scene)?;
    let loaded = crate::frame::particle::load_effects_from_dir(effects_dir)?;
    game.install_effects(loaded)?;
    Ok(game)
}

#[cfg(target_os = "macos")]
fn render_at<S: crate::SceneType>(
    scene: S,
    effects_dir: &std::path::Path,
    steps_ms: &[u64],
    device: &OpenedDevice,
    output: &std::path::Path,
    tag: &str,
) -> Outcome<Image> {
    let mut assets = super::sprite_looks_tests::cooked()?;
    assets.effects = crate::frame::particle::load_effects_from_dir(effects_dir)?;
    let game = build_game_in(scene, effects_dir)?;
    assets.verify(&game)?;
    let cooked = assets.store.clone().map(Into::into);
    let mut host = Offscreen::new(
        Hosted::new(game, assets, cooked)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    for &t in &steps_ms[..steps_ms.len() - 1] {
        host.step_at(Duration::from_millis(t))?;
        super::super::mac::wait_frames(&mut host)?;
    }
    host.enable_capture(1)?;
    assert!(
        host.step_at(Duration::from_millis(*steps_ms.last().unwrap()))?
            .submitted
    );
    let submitted = super::sprite_looks_tests::readback(&mut host)?;
    assert_eq!(submitted.pixel_source, CaptureSource::Sdr);
    assert_eq!(submitted.extent, EXTENT);
    let stats = submitted.sample.sprites.ok_or("sprite pass recorded")?;
    assert_eq!((stats.pending_sheet_rows, stats.missing_frame_rows), (0, 0));
    let path = output.join(format!("{tag}.png"));
    image::save_buffer(
        &path,
        &submitted.rgba,
        EXTENT[0],
        EXTENT[1],
        image::ColorType::Rgba8,
    )?;
    Ok(Image {
        extent: EXTENT,
        rgba: submitted.rgba,
    })
}

/// (1) Burst of 8: every particle TestScreen reports has its brightest pixel within 2 output
/// pixels of the reported place, in its colour key within 2 8-bit codes.
#[cfg(target_os = "macos")]
fn check_burst8(
    effects_dir: &std::path::Path,
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome {
    // Run TestScreen at the exact same screen-clock moment (t = 500 ms -> life fraction 0.5).
    let mut test_game = build_game_in(proof::Burst8, effects_dir)?;
    test_game.screen().picture(true)?; // t = 0.0 (fires burst)
    test_game.screen().advance(crate::seconds(0.5))?; // t = 0.5
    let reported = test_game.screen().particles();
    assert_eq!(reported.len(), 8, "expected 8 burst particles");

    // In Offscreen, step_at(0) fires the burst at t=0, then step_at(500ms) evaluates at t=0.5s!
    // Wait a couple of warm frames BEFORE firing? Actually burst fires on frame 0 (t=0).
    let img = render_at(
        proof::Burst8,
        effects_dir,
        &[0, 100, 200, 300, 400, 500],
        device,
        output,
        "burst8_t500",
    )?;
    for (idx, p) in reported.iter().enumerate() {
        let [fx, fy] = img.world_to_px(p.at, DENSITY);
        let want = codes_rgb([p.color[0], p.color[1], p.color[2]]);
        #[expect(clippy::cast_possible_truncation, reason = "image coordinates")]
        let (cx, cy) = (fx.round() as i32, fy.round() as i32);
        let mut best_lum = -1i32;
        let mut best_px = [0u8; 3];
        let mut best_dist = f32::MAX;
        for dy in -6..=6 {
            for dx in -6..=6 {
                let x = (cx + dx).clamp(0, EXTENT[0] as i32 - 1) as u32;
                let y = (cy + dy).clamp(0, EXTENT[1] as i32 - 1) as u32;
                let rgb = img.px(x, y);
                let lum = i32::from(rgb[0]) + i32::from(rgb[1]) + i32::from(rgb[2]);
                #[expect(clippy::cast_precision_loss, reason = "small pixel coordinates")]
                let dist = ((x as f32 + 0.5) - fx).hypot((y as f32 + 0.5) - fy);
                if lum > best_lum || (lum == best_lum && dist < best_dist) {
                    best_lum = lum;
                    best_px = rgb;
                    best_dist = dist;
                }
            }
        }
        if best_dist > 2.0 {
            return Err(format!(
                "(1) particle {idx} brightest pixel distance {best_dist:.2}px > 2px (reported {:?}, px [{fx:.1},{fy:.1}])",
                p.at
            )
            .into());
        }
        if !within_two(best_px, want) {
            return Err(format!(
                "(1) particle {idx} brightest pixel {best_px:?} differs from colour key {want:?}"
            )
            .into());
        }
    }
    writeln!(
        log,
        "(1) burst8: 8/8 particles within 2px and 2 codes at t=0.5s PASS"
    )?;
    Ok(())
}

/// (2) Particle naming a frame of the game's sheet (`looks/corners`) shows that frame's texels
/// at a whole-number scale (2x: 16x16 texels -> 32x32 output pixels centred at (320, 240)).
#[cfg(target_os = "macos")]
fn check_sheet_frame(
    effects_dir: &std::path::Path,
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome {
    let img = render_at(
        proof::SheetFrame,
        effects_dir,
        &[0, 100, 200, 300],
        device,
        output,
        "sheet_frame",
    )?;
    // looks/corners has 4 distinct quadrant colours (read from the fixture PNG).
    let png_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sprite_looks/looks/looks.png");
    let src = image::open(&png_path)?.into_rgba8();
    // Cell 0 (0..16, 0..16) is "corners", drawn at 2x scale centred at (320, 240) -> [304..336, 224..256].
    for ty in 0..16u32 {
        for tx in 0..16u32 {
            let sp = src.get_pixel(tx, ty);
            let want = [sp[0], sp[1], sp[2]];
            for sy in 0..2u32 {
                for sx in 0..2u32 {
                    let ox = 304 + tx * 2 + sx;
                    let oy = 224 + ty * 2 + sy;
                    let got = img.px(ox, oy);
                    if got != want {
                        return Err(format!(
                            "(2) sheet_frame texel ({tx},{ty}) at ({ox},{oy}): got {got:?}, want {want:?}"
                        )
                        .into());
                    }
                }
            }
        }
    }
    writeln!(
        log,
        "(2) sheet_frame: looks/corners exact 32x32 (2x scale) texel match PASS"
    )?;
    Ok(())
}

/// (3) Glow adds to the sprite under it; non-glow alpha-blends over it.
#[cfg(target_os = "macos")]
fn check_glow_and_alpha(
    effects_dir: &std::path::Path,
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome {
    let img = render_at(
        proof::GlowAndAlpha,
        effects_dir,
        &[0, 100, 200, 300],
        device,
        output,
        "glow_and_alpha",
    )?;
    let got_glow = img.at_world([-4.0, 0.0], DENSITY);
    let want_glow = codes_rgb([0.7, 0.6, 0.5]);
    if !within_two(got_glow, want_glow) {
        return Err(format!("(3) glow particle: got {got_glow:?}, want {want_glow:?}").into());
    }
    let got_alpha = img.at_world([4.0, 0.0], DENSITY);
    let want_alpha = codes_rgb([0.2, 0.6, 0.3]);
    if !within_two(got_alpha, want_alpha) {
        return Err(format!("(3) alpha particle: got {got_alpha:?}, want {want_alpha:?}").into());
    }
    writeln!(
        log,
        "(3) glow={got_glow:?} (want {want_glow:?}), alpha={got_alpha:?} (want {want_alpha:?}) PASS"
    )?;
    Ok(())
}

/// (4) Particle on layer 1 covers layer 0 sprite and is covered by layer 2 sprite.
#[cfg(target_os = "macos")]
fn check_layers(
    effects_dir: &std::path::Path,
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome {
    let img = render_at(
        proof::Layers,
        effects_dir,
        &[0, 100, 200, 300],
        device,
        output,
        "layers",
    )?;
    let left = img.at_world([-3.0, 0.0], DENSITY);
    let want_green = codes_rgb([0.1, 0.9, 0.1]);
    if !within_two(left, want_green) {
        return Err(format!("(4) layer 1 over layer 0: got {left:?}, want {want_green:?}").into());
    }
    let right = img.at_world([3.0, 0.0], DENSITY);
    let want_blue = codes_rgb([0.1, 0.1, 0.9]);
    if !within_two(right, want_blue) {
        return Err(format!("(4) layer 2 over layer 1: got {right:?}, want {want_blue:?}").into());
    }
    writeln!(log, "(4) layers: left={left:?}, right={right:?} PASS")?;
    Ok(())
}

/// (5) Lit scene: lit particle reads under ambient; unlit particle reads its own colour.
#[cfg(target_os = "macos")]
fn check_lit(
    effects_dir: &std::path::Path,
    device: &OpenedDevice,
    output: &std::path::Path,
    log: &mut String,
) -> Outcome {
    let img = render_at(
        proof::LitParticles,
        effects_dir,
        &[0, 100, 200, 300],
        device,
        output,
        "lit_particles",
    )?;
    let [ar, ag, ab, _] = AMBIENT.0.map(crate::Num::float);
    let got_lit = img.at_world([-3.0, 0.0], DENSITY);
    let want_lit = codes_rgb([0.8 * ar, 0.6 * ag, 0.4 * ab]);
    if !within_two(got_lit, want_lit) {
        return Err(format!("(5) lit particle: got {got_lit:?}, want {want_lit:?}").into());
    }
    let got_unlit = img.at_world([3.0, 0.0], DENSITY);
    let want_unlit = codes_rgb([0.8, 0.6, 0.4]);
    if !within_two(got_unlit, want_unlit) {
        return Err(format!("(5) unlit particle: got {got_unlit:?}, want {want_unlit:?}").into());
    }
    writeln!(
        log,
        "(5) lit={got_lit:?} (want {want_lit:?}), unlit={got_unlit:?} (want {want_unlit:?}) PASS"
    )?;
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "device: cooks a sheet and reads submitted Metal pixels for particle effects"]
fn particle_effects_on_metal() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let scratch = std::env::temp_dir().join(format!("thrum-wp17-metal-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&scratch));
    proof::write_effects(&scratch)?;

    let out = std::env::var_os("THRUM_PARTICLE_EFFECTS_OUTPUT").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../.orchestrate/evidence/RENDER-2D/WP17/metal")
        },
        PathBuf::from,
    );
    std::fs::create_dir_all(&out)?;

    let mut log = format!(
        "device={}\nWP17.2 Metal particle effects readings:\n",
        device.capabilities.adapter().name
    );
    check_burst8(&scratch, &device, &out, &mut log)?;
    check_sheet_frame(&scratch, &device, &out, &mut log)?;
    check_glow_and_alpha(&scratch, &device, &out, &mut log)?;
    check_layers(&scratch, &device, &out, &mut log)?;
    check_lit(&scratch, &device, &out, &mut log)?;
    print!("{log}");
    std::fs::write(out.join("readings.txt"), &log)?;
    drop(std::fs::remove_dir_all(&scratch));
    Ok(())
}

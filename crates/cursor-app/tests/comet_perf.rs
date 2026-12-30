//! Opt-in Windows benchmark. No system cursor replacement, configuration writes or screenshots.
//! cargo test --release --locked -p filide-fluctus-cursor --test comet_perf -- --ignored --nocapture
#![cfg(windows)]

use std::time::Instant;

use cursor_core::{Config, CursorSnapshot, MotionPack, MotionRegistry};
use cursor_platform_win::overlay_win::{pump_messages, OverlayWindow};
use cursor_render::{CursorRenderer, RigVectorRenderer, SceneAnimator};

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn comet_frame_time() -> anyhow::Result<()> {
    const SIDE: u32 = 384;
    const HZ: usize = 120;
    const FRAMES: usize = HZ * 4;
    const DT: f32 = 1.0 / HZ as f32;
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(
        MotionPack::from_json_str(include_str!("../../../assets/packs/fluctus-extra.ffmpack"))
            .map_err(anyhow::Error::msg)?,
    );
    // Use the real window/DC, kept at the initial zero opacity. Do not move the user's mouse.
    let mut overlay = OverlayWindow::new(SIDE, SIDE)?;
    let mut samples = Vec::new();
    let mut previous = CursorSnapshot::default().position;
    for i in 0..=FRAMES {
        let phase = (i % HZ) as f32 * std::f32::consts::TAU / HZ as f32;
        let mut snap = CursorSnapshot {
            timestamp_sec: i as f64 / HZ as f64,
            ..Default::default()
        };
        snap.position.x = 540.0 + 235.0 * phase.sin();
        snap.position.y = 380.0 + 90.0 * (2.0 * phase).sin();
        snap.velocity = (snap.position - previous) / DT;
        previous = snap.position;
        if i != 0 {
            samples.push(snap);
        }
    }
    // Diagnostic only. This time is never subtracted from frame time.
    for run in 0..=3 {
        let mut cost = 0;
        for snap in &samples {
            assert!(pump_messages());
            let start = Instant::now();
            overlay.reposition(
                snap.position.x.round() as i32 - 192,
                snap.position.y.round() as i32 - 192,
            )?;
            cost += start.elapsed().as_nanos();
        }
        if run > 0 {
            println!(
                "run={run} reposition_only_us={:.3}",
                cost as f64 / FRAMES as f64 / 1000.
            );
        }
    }
    // Allow asynchronous screen reads to complete between simulated cursor positions.
    // Leave sleep outside frame time and retain the original unpaced throughput test.
    let paced = std::env::var_os("COMET_PACED").is_some();
    println!("paced={paced}");
    for invert in [false, true] {
        let mut config = Config {
            invert_cursor_paths: invert,
            ..Default::default()
        };
        config
            .motion_bindings
            .insert("move".into(), "extra-comet".into());
        config.inertia.enabled = true;
        let mut renderer = RigVectorRenderer::new(SIDE, SIDE, config.theme)?;
        renderer.set_seed_color(config.cursor_seed_color);
        renderer.set_base_scale(config.cursor_size_scale);
        renderer.set_supersample_2x(config.supersample_2x);
        overlay.set_invert_threshold(config.invert_cursor_threshold);
        for run in 0..=3 {
            let mut scene = SceneAnimator::new(&config, &registry);
            let mut elapsed = Vec::with_capacity(FRAMES);
            let mut raster = 0;
            let mut trails = 0;
            let mut masks = 0;
            let mut dots = 0;
            let epoch = Instant::now();
            for snap in &samples {
                if paced {
                    let due = std::time::Duration::from_secs_f64(elapsed.len() as f64 / HZ as f64);
                    std::thread::sleep(due.saturating_sub(epoch.elapsed()));
                }
                assert!(pump_messages());
                let start = Instant::now();
                let frame = scene.step(snap, DT, &config, &registry, &renderer);
                let late = frame.transform.trail.is_empty();
                renderer.set_invert_mask_enabled(invert);
                renderer.render_frame(frame.kind, &frame.transform)?;
                let mask = renderer.invert_mask();
                let rendered = start.elapsed().as_nanos();
                overlay.present_cursor_region(
                    (SIDE, SIDE),
                    renderer.frame_pixels(),
                    mask,
                    (
                        snap.position.x.round() as i32,
                        snap.position.y.round() as i32,
                    ),
                    late,
                    renderer.comet_bounds(),
                )?;
                elapsed.push(start.elapsed().as_nanos());
                raster += rendered;
                trails += usize::from(!late);
                dots += usize::from(frame.transform.motion_sample.dot_morph >= 1.0);
                masks += usize::from(mask.is_some());
            }
            assert!(trails > FRAMES / 2 && dots > 0);
            if run > 0 {
                elapsed.sort_unstable();
                let mean = elapsed.iter().sum::<u128>() as f64 / FRAMES as f64 / 1000.;
                let p95 = elapsed[FRAMES * 95 / 100 - 1] as f64 / 1000.;
                let over = elapsed
                    .iter()
                    .filter(|&&v| v > 1_000_000_000 / HZ as u128)
                    .count();
                println!("invert={invert} run={run} frames={FRAMES} trails={trails} dots={dots} masks={masks} mean_us={mean:.3} p95_us={p95:.3} scene_render_us={:.3} over_budget={over}", raster as f64 / FRAMES as f64 / 1000.);
            }
        }
    }
    Ok(())
}

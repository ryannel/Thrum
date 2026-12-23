//! WP10: Crowded-mix priority, virtual-voice phase continuity, bounded progressive music
//! streaming, and interruption/Mac stand-in recovery.

mod priority {
    use std::num::NonZeroUsize;

    use thrum_audio::{
        Buses, Config, CrowdConfig, Ducking, Fate, Listener, Play, VoiceSettings,
        diagnostics::{LAYER_NAMES, layered_fixture},
    };

    use crate::support::{audio, close, config, exact, mono, outcomes, pcm, place, pull};

    #[test]
    fn speech_and_high_priority_displace_louder_default_effects_and_survive_burst() {
        let cfg = Config {
            crowd: Some(CrowdConfig::default()),
            one_shots: 3,
            emitters: 1,
            ramp_frames: 8,
            glide_step: 1.0 / 8.0,
            ..config()
        };
        let (mut handle, mut mix) = audio(cfg);
        handle.set_buses(Buses {
            ducking: Ducking {
                floor: 0.5,
                attack: 0.5 / 8.0,
                release: 0.5 / 16.0,
            },
            ..Buses::default()
        });
        let fx_a = mono(&mut handle, vec![8_192; 512]);
        let fx_b = mono(&mut handle, vec![8_192; 512]);
        let fx_c = mono(&mut handle, vec![8_192; 512]);
        let speech_snd = mono(&mut handle, vec![4_096; 256]);
        let emitter_snd = mono(&mut handle, vec![2_048; 256]);
        let track_bytes = layered_fixture(5_120, None, false, &LAYER_NAMES);
        let track = handle.add_music(&track_bytes).expect("cooked track");
        handle.say_music(Some(track), 0.0).expect("say music");

        let emitter = handle
            .start_emitter(
                emitter_snd,
                VoiceSettings {
                    volume: 0.5,
                    ..VoiceSettings::default()
                },
            )
            .expect("emitter");
        handle.update();
        drop(pull(&mut mix, 16));
        assert!(handle.emitter_voiced(emitter));

        // Fill the 3 one-shot slots with louder default-priority effects (0.9, 0.8, 0.7).
        let p1 = handle.play(Play {
            settings: VoiceSettings {
                volume: 0.9,
                ..VoiceSettings::default()
            },
            ..Play::new(fx_a, 1)
        });
        let p2 = handle.play(Play {
            settings: VoiceSettings {
                volume: 0.8,
                ..VoiceSettings::default()
            },
            ..Play::new(fx_b, 2)
        });
        let p3 = handle.play(Play {
            settings: VoiceSettings {
                volume: 0.7,
                ..VoiceSettings::default()
            },
            ..Play::new(fx_c, 3)
        });
        drop(pull(&mut mix, 8));
        let initial = outcomes(&mut handle);
        assert_eq!(initial.len(), 3);
        assert!(initial.iter().all(|o| o.fate == Fate::Started));
        assert_eq!(
            [initial[0].number, initial[1].number, initial[2].number],
            [p1, p2, p3]
        );

        // Quieter speech play (default speech priority 10 > 0) displaces the quietest (0.7) effect.
        let before_displaced = handle.record().displaced;
        let sp = handle.play_speech(Play {
            settings: VoiceSettings {
                volume: 0.25,
                ..VoiceSettings::default()
            },
            ..Play::new(speech_snd, 10)
        });
        let after_speech = pull(&mut mix, 16);
        let sp_outcomes = outcomes(&mut handle);
        assert_eq!(sp_outcomes.len(), 1);
        assert_eq!(sp_outcomes[0].number, sp);
        assert_eq!(sp_outcomes[0].fate, Fate::Started);
        assert_eq!(handle.record().displaced, before_displaced + 1);
        assert_eq!(after_speech.len(), 16);

        // Verify music is actually ducked by comparing against an unducked run with the same music.
        let run_duck_case = |with_speech: bool| {
            let (mut dh, mut dm) = audio(cfg);
            dh.set_buses(Buses {
                ducking: Ducking {
                    floor: 0.5,
                    attack: 0.5 / 8.0,
                    release: 0.5 / 16.0,
                },
                ..Buses::default()
            });
            let d_fx = mono(&mut dh, vec![0; 256]);
            let d_sp = mono(&mut dh, vec![1; 128]);
            let d_track = dh.add_music(&track_bytes).expect("track");
            dh.say_music(Some(d_track), 0.0).expect("say");
            dh.update();
            drop(pull(&mut dm, 32));
            for i in 0..3 {
                dh.play(Play {
                    settings: VoiceSettings {
                        volume: 0.9 - 0.1 * i as f32,
                        ..VoiceSettings::default()
                    },
                    ..Play::new(d_fx, i + 1)
                });
            }
            drop(pull(&mut dm, 16));
            if with_speech {
                let d_sp_num = dh.play_speech(Play {
                    settings: VoiceSettings {
                        volume: 0.2,
                        ..VoiceSettings::default()
                    },
                    ..Play::new(d_sp, 99)
                });
                let out = pull(&mut dm, 24);
                let drained = outcomes(&mut dh);
                assert_eq!(drained[3].number, d_sp_num);
                assert_eq!(drained[3].fate, Fate::Started);
                out
            } else {
                pull(&mut dm, 24)
            }
        };
        let ducked = run_duck_case(true);
        let unducked = run_duck_case(false);
        // After 8-frame duck attack, music energy is reduced to ~0.5x.
        let duck_energy: f32 = ducked[10..24].iter().map(|f| f[0].abs()).sum();
        let unduck_energy: f32 = unducked[10..24].iter().map(|f| f[0].abs()).sum();
        assert!(
            unduck_energy > 0.0 && duck_energy < unduck_energy * 0.6,
            "expected ducking: duck={duck_energy} unduck={unduck_energy}"
        );

        // Separate case: explicit higher-priority effect displaces louder default effect,
        // and displaced voice ramps out within one ramp step per frame.
        let (mut h2, mut m2) = audio(Config {
            crowd: Some(CrowdConfig::default()),
            one_shots: 2,
            emitters: 1,
            ramp_frames: 8,
            glide_step: 1.0 / 8.0,
            ..config()
        });
        let low_s = mono(&mut h2, vec![4_096; 256]);
        let hi_s = mono(&mut h2, vec![2_048; 256]);
        h2.play(Play {
            settings: VoiceSettings {
                volume: 1.0,
                ..VoiceSettings::default()
            },
            ..Play::new(low_s, 1)
        });
        h2.play(Play {
            settings: VoiceSettings {
                volume: 0.8,
                ..VoiceSettings::default()
            },
            ..Play::new(low_s, 2)
        });
        drop(pull(&mut m2, 4));
        drop(outcomes(&mut h2));
        let hi = h2.play_with_priority(
            Play {
                settings: VoiceSettings {
                    volume: 0.2,
                    ..VoiceSettings::default()
                },
                ..Play::new(hi_s, 3)
            },
            5,
        );
        let ramp_frames = pull(&mut m2, 10);
        let hi_out = outcomes(&mut h2);
        assert_eq!(hi_out.len(), 1);
        assert_eq!(hi_out[0].number, hi);
        assert_eq!(hi_out[0].fate, Fate::Started);
        assert_eq!(h2.record().displaced, 1);
        // The displaced 0.8 * 4096 voice ramps down in 8 equal steps; steady sum is 1.0*4096 + 0.2*2048.
        let max_ramp_step = pcm(4_096) * 0.8 / 8.0 + 1e-6;
        for pair in ramp_frames.windows(2) {
            assert!(
                (pair[0][0] - pair[1][0]).abs() <= max_ramp_step,
                "displaced ramp step exceeded bound: {:?} -> {:?}",
                pair[0],
                pair[1]
            );
        }
        close(ramp_frames[8][0], pcm(4_096) + pcm(2_048) * 0.2, 1e-6);

        // Burst of louder lower-priority effects while speech holds all 3 slots leaves speech intact,
        // ends excess lower-priority plays once with Pool, takes no emitter slot, and checks tie/limit.
        check_speech_burst_and_limits();
    }

    fn check_speech_burst_and_limits() {
        let (mut h3, mut m3) = audio(Config {
            crowd: Some(CrowdConfig::default()),
            one_shots: 3,
            emitters: 1,
            ramp_frames: 8,
            ..config()
        });
        let sp_snd = mono(&mut h3, vec![2_048; 256]);
        let fx_snd = mono(&mut h3, vec![8_192; 256]);
        let em_snd = mono(&mut h3, vec![1_024; 256]);
        let em = h3
            .start_emitter(em_snd, VoiceSettings::default())
            .expect("emitter");
        h3.update();
        for i in 0..3 {
            h3.play_speech(Play {
                settings: VoiceSettings {
                    volume: 0.25,
                    ..VoiceSettings::default()
                },
                ..Play::new(sp_snd, i + 1)
            });
        }
        drop(pull(&mut m3, 16));
        let started_sp = outcomes(&mut h3);
        assert_eq!(started_sp.len(), 3);
        assert!(started_sp.iter().all(|o| o.fate == Fate::Started));

        let mut burst = Vec::new();
        for i in 0..6 {
            burst.push(h3.play(Play {
                settings: VoiceSettings {
                    volume: 1.0,
                    ..VoiceSettings::default()
                },
                ..Play::new(fx_snd, 100 + i)
            }));
        }
        drop(pull(&mut m3, 8));
        let burst_outcomes = outcomes(&mut h3);
        assert_eq!(burst_outcomes.len(), 6);
        assert!(burst_outcomes.iter().all(|o| o.fate == Fate::Pool));
        assert_eq!(h3.record().displaced, 0);
        assert!(h3.emitter_voiced(em));
        assert_eq!(h3.record().voiced_emitters, 1);

        // Incoming tie in priority and loudness gets Pool.
        let tie = h3.play_speech(Play {
            settings: VoiceSettings {
                volume: 0.25,
                ..VoiceSettings::default()
            },
            ..Play::new(sp_snd, 200)
        });
        drop(pull(&mut m3, 4));
        let tie_out = outcomes(&mut h3);
        assert_eq!(tie_out.len(), 1);
        assert_eq!(tie_out[0].number, tie);
        assert_eq!(tie_out[0].fate, Fate::Pool);

        // Per-sound simultaneous limit still ends excess plays with Limit regardless of higher priority.
        let limited = h3.play_with_priority(
            Play {
                limit: NonZeroUsize::new(1),
                settings: VoiceSettings {
                    volume: 1.0,
                    ..VoiceSettings::default()
                },
                ..Play::new(sp_snd, 201)
            },
            100,
        );
        drop(pull(&mut m3, 4));
        let lim_out = outcomes(&mut h3);
        assert_eq!(lim_out.len(), 1);
        assert_eq!(lim_out[0].number, limited);
        assert_eq!(lim_out[0].fate, Fate::Limit);
    }

    #[test]
    fn emitter_priority_margin_and_tie_stability() {
        let margin = 0.2;
        let cfg = Config {
            crowd: Some(CrowdConfig::default()),
            emitters: 1,
            emitter_margin: margin,
            ..config()
        };
        let (mut handle, mut mix) = audio(cfg);
        let sound = mono(&mut handle, vec![4_096; 256]);

        // Loud low-priority holder.
        let low = handle
            .start_emitter_with_priority(
                sound,
                VoiceSettings {
                    volume: 1.0,
                    ..VoiceSettings::default()
                },
                0,
            )
            .expect("low emitter");
        handle.update();
        assert!(handle.emitter_voiced(low));

        // Quieter higher-priority emitter takes slot immediately without waiting on emitter_margin.
        let high = handle
            .start_emitter_with_priority(
                sound,
                VoiceSettings {
                    volume: 0.1,
                    ..VoiceSettings::default()
                },
                5,
            )
            .expect("high emitter");
        handle.update();
        assert!(handle.emitter_voiced(high));
        assert!(!handle.emitter_voiced(low));

        // Lower-priority louder challenger never displaces higher-priority holder.
        for _ in 0..20 {
            handle.update();
            assert!(handle.emitter_voiced(high));
        }

        // Equal-priority challengers require emitter_margin.
        handle.end_emitter(low);
        handle.end_emitter(high);
        handle.update();
        drop(pull(&mut mix, 16));

        let base = 0.5_f32;
        let a = handle
            .start_emitter_with_priority(
                sound,
                VoiceSettings {
                    volume: base,
                    ..VoiceSettings::default()
                },
                3,
            )
            .expect("a");
        handle.update();
        assert!(handle.emitter_voiced(a));

        let b = handle
            .start_emitter_with_priority(
                sound,
                VoiceSettings {
                    volume: base * (1.0 + margin * 0.5),
                    ..VoiceSettings::default()
                },
                3,
            )
            .expect("b");
        for _ in 0..20 {
            handle.update();
            assert!(handle.emitter_voiced(a));
            assert!(!handle.emitter_voiced(b));
        }

        // Exceeding margin displaces a.
        handle.set_emitter(
            b,
            VoiceSettings {
                volume: base * (1.0 + margin * 2.0),
                ..VoiceSettings::default()
            },
        );
        handle.update();
        assert!(handle.emitter_voiced(b));
        assert!(!handle.emitter_voiced(a));

        // Equal-priority, equal-loudness ties keep the earlier-started holder.
        handle.end_emitter(a);
        handle.end_emitter(b);
        handle.update();
        let first = handle
            .start_emitter_with_priority(
                sound,
                VoiceSettings {
                    volume: 0.6,
                    ..VoiceSettings::default()
                },
                2,
            )
            .expect("first");
        let second = handle
            .start_emitter_with_priority(
                sound,
                VoiceSettings {
                    volume: 0.6,
                    ..VoiceSettings::default()
                },
                2,
            )
            .expect("second");
        for _ in 0..20 {
            handle.update();
            assert!(handle.emitter_voiced(first));
            assert!(!handle.emitter_voiced(second));
        }
    }

    fn run_virtual_phase_script(splits: &[usize]) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
        // Distinguishable linear ramp loop of 4,800 frames (each sample unique).
        let samples: Vec<i16> = (0..4_800_i16).map(|i| -12_000 + i * 5).collect();

        let cfg = Config {
            crowd: Some(CrowdConfig::default()),
            emitters: 1,
            ramp_frames: 8,
            glide_step: 1.0 / 8.0,
            ..config()
        };
        let (mut handle, mut mix) = audio(cfg);
        let (mut ref_handle, mut ref_mix) = audio(cfg);

        let snd = mono(&mut handle, samples.clone());
        let blocker_snd = mono(&mut handle, vec![1_024; 256]);
        let ref_snd = mono(&mut ref_handle, samples);

        let in_range = Some(place(0.0, 0.0, 10.0));
        let out_of_range = Some(place(20.0, 0.0, 10.0));

        let em = handle
            .start_emitter_with_priority(
                snd,
                VoiceSettings {
                    volume: 0.5,
                    pitch: 1.25,
                    place: in_range,
                    ..VoiceSettings::default()
                },
                1,
            )
            .expect("emitter");
        let ref_em = ref_handle
            .start_emitter_with_priority(
                ref_snd,
                VoiceSettings {
                    volume: 0.5,
                    pitch: 1.25,
                    place: in_range,
                    ..VoiceSettings::default()
                },
                1,
            )
            .expect("ref emitter");
        handle.update();
        ref_handle.update();

        let mut test_out = Vec::new();
        let mut ref_out = Vec::new();
        let mut pull_both = |frames: usize, split_idx: &mut usize| {
            let mut left = frames;
            while left > 0 {
                let step = splits[*split_idx % splits.len()].min(left);
                *split_idx += 1;
                test_out.extend(pull(&mut mix, step));
                ref_out.extend(pull(&mut ref_mix, step));
                left -= step;
            }
        };

        let mut si = 0;
        // Phase 1: voiced for 200 frames at pitch 1.25.
        pull_both(200, &mut si);

        // Phase 2: move outside radius (becomes virtual) for 400 frames.
        handle.move_emitter(em, out_of_range);
        handle.update();
        assert!(!handle.emitter_voiced(em));
        pull_both(400, &mut si);

        // Phase 3: return inside radius (regains slot, glides up from zero, settles on accumulated phase).
        handle.move_emitter(em, in_range);
        handle.update();
        assert!(handle.emitter_voiced(em));
        pull_both(120, &mut si);

        // Phase 4: evict with a higher-priority emitter.
        let blocker = handle
            .start_emitter_with_priority(
                blocker_snd,
                VoiceSettings {
                    volume: 0.2,
                    pitch: 1.0,
                    place: None,
                    ..VoiceSettings::default()
                },
                10,
            )
            .expect("blocker");
        handle.update();
        assert!(!handle.emitter_voiced(em));
        pull_both(160, &mut si);

        // Hold both while test emitter is virtual for 240 frames.
        handle.hold_emitter(em, true);
        ref_handle.hold_emitter(ref_em, true);
        handle.update();
        ref_handle.update();
        pull_both(240, &mut si);

        // Change pitch to 0.75 while virtual and held.
        handle.set_emitter(
            em,
            VoiceSettings {
                volume: 0.5,
                pitch: 0.75,
                place: in_range,
                ..VoiceSettings::default()
            },
        );
        ref_handle.set_emitter(
            ref_em,
            VoiceSettings {
                volume: 0.5,
                pitch: 0.75,
                place: in_range,
                ..VoiceSettings::default()
            },
        );
        handle.update();
        ref_handle.update();
        pull_both(80, &mut si);

        // Unhold both while test emitter is still virtual for 200 frames.
        handle.hold_emitter(em, false);
        ref_handle.hold_emitter(ref_em, false);
        handle.update();
        ref_handle.update();
        pull_both(200, &mut si);

        // End blocker so test emitter regains slot.
        handle.end_emitter(blocker);
        handle.update();
        assert!(handle.emitter_voiced(em));
        pull_both(160, &mut si);

        // Silence listener check not needed; verify settled samples after each re-entry.
        (test_out, ref_out)
    }

    #[test]
    fn virtual_loop_returns_in_phase_across_range_eviction_hold_pitch_and_split_pulls() {
        let (whole_test, whole_ref) = run_virtual_phase_script(&[10_000]);
        let (split_test, _) = run_virtual_phase_script(&[1, 37, 128, 19, 64]);

        // Uneven pull splits at the exact same command frames match bit for bit.
        assert_eq!(whole_test.len(), split_test.len());
        for (a, b) in whole_test.iter().zip(&split_test) {
            exact(*a, *b);
        }

        // First re-entry starts at frame 600 (200 + 400). After glide settles (<= 16 frames),
        // frames 640..720 must match the uninterrupted reference emitter closely.
        assert!(
            whole_test[600][0].abs() < 0.05,
            "re-entry starts near zero gain"
        );
        for f in 640..720 {
            close(whole_test[f][0], whole_ref[f][0], 2.0 / 32_768.0);
        }

        // Second re-entry starts at frame 1400 (720 + 160 + 240 + 80 + 200).
        // After blocker ramps out (8 frames) and emitter glides up (8 frames),
        // frames 1440..1560 match the uninterrupted reference emitter closely.
        for f in 1440..1560 {
            close(whole_test[f][0], whole_ref[f][0], 2.0 / 32_768.0);
        }
        let _ = Listener::default();
    }
}

mod streaming {
    use thrum_audio::{
        BlockFeed, Config, CrowdConfig, Error, Play, VoiceSettings,
        diagnostics::{LAYER_NAMES, layered_fixture},
    };
    use thrum_audio_format::{AudioProductError, MusicLayout, qoa};
    use thrum_test_support::allocations::count;

    use crate::support::{audio, config, exact, mono, pull};

    #[test]
    fn progressive_four_layer_loop_matches_whole_track_bit_for_bit() {
        // 12 stretches with a loop point inside stretch 1 (not on a 20-sample slice boundary).
        let frames = 11 * qoa::FRAME_SAMPLES + 2_345;
        let loop_point = qoa::FRAME_SAMPLES + 1_373;
        let product = layered_fixture(frames, Some(loop_point), false, &LAYER_NAMES);
        let layout = MusicLayout::open(&product).expect("layout");
        assert!(layout.stretch_count() >= 10);

        let header = &product[..layout.header_bytes()];
        let (mut prog_h, mut prog_m) = audio(config());
        let (mut whole_h, mut whole_m) = audio(config());

        let prog_id = prog_h
            .open_progressive_music(header, 3)
            .expect("open progressive");
        let whole_id = whole_h.add_music(&product).expect("add whole");

        // Queue only the initial block and start playback before later blocks arrive.
        let first_range = prog_h
            .progressive_music_status(prog_id)
            .expect("status")
            .next_range
            .expect("first range");
        assert_eq!(
            prog_h
                .feed_music_block(prog_id, &product[first_range])
                .expect("feed first"),
            BlockFeed::Accepted
        );

        let gains_a = [1.0, 0.6, 0.25, 0.8];
        let gains_b = [0.4, 1.0, 0.75, 0.2];
        prog_h
            .say_music_layers(Some(prog_id), &gains_a, 0.0)
            .expect("say prog");
        whole_h
            .say_music_layers(Some(whole_id), &gains_a, 0.0)
            .expect("say whole");
        prog_h.update();
        whole_h.update();

        // Pull first frames before any other block has arrived: playback starts on first pull.
        let p0 = pull(&mut prog_m, 256);
        let w0 = pull(&mut whole_m, 256);
        assert!(p0.iter().any(|f| f[0] != 0.0 || f[1] != 0.0));
        for (a, b) in p0.iter().zip(&w0) {
            exact(*a, *b);
        }

        // Pull across at least two full loop passes with moving layer gains, feeding blocks on demand.
        let total_frames = (frames as usize) + 2 * ((frames - loop_point) as usize) + 4_000;
        let mut pulled = 256_usize;
        let mut flipped = false;
        while pulled < total_frames {
            while let Some(range) = prog_h
                .progressive_music_status(prog_id)
                .expect("status")
                .next_range
            {
                match prog_h
                    .feed_music_block(prog_id, &product[range])
                    .expect("feed")
                {
                    BlockFeed::Accepted => {}
                    BlockFeed::Full | BlockFeed::Complete => break,
                }
            }
            if !flipped && pulled >= 15_000 {
                flipped = true;
                prog_h
                    .say_music_layers(Some(prog_id), &gains_b, 0.25)
                    .expect("move prog gains");
                whole_h
                    .say_music_layers(Some(whole_id), &gains_b, 0.25)
                    .expect("move whole gains");
                prog_h.update();
                whole_h.update();
            }
            let step = 1_024.min(total_frames - pulled);
            let p = pull(&mut prog_m, step);
            let w = pull(&mut whole_m, step);
            for (i, (a, b)) in p.iter().zip(&w).enumerate() {
                assert_eq!(
                    a.map(f32::to_bits),
                    b.map(f32::to_bits),
                    "frame {} differed",
                    pulled + i
                );
            }
            pulled += step;
        }
        assert_eq!(prog_h.record().music_underrun_frames, 0);
    }

    #[test]
    fn a_progressive_track_chosen_again_plays_from_its_beginning() {
        let product = layered_fixture(6 * qoa::FRAME_SAMPLES, None, false, &LAYER_NAMES);
        let layout = MusicLayout::open(&product).expect("layout");
        let (mut handle, mut mix) = audio(config());
        let track = handle
            .open_progressive_music(&product[..layout.header_bytes()], 3)
            .expect("open progressive");
        let mut choose = || {
            handle.say_music(Some(track), 0.0).expect("say");
            handle.update();
            let mut heard = Vec::new();
            for _ in 0..8 {
                while let Some(range) = handle
                    .progressive_music_status(track)
                    .expect("status")
                    .next_range
                {
                    let block = &product[range];
                    if handle.feed_music_block(track, block).expect("feed") != BlockFeed::Accepted {
                        break;
                    }
                }
                heard.extend(pull(&mut mix, 1_024));
            }
            handle.say_music(None, 0.0).expect("silence");
            handle.update();
            let ended = pull(&mut mix, 1_024);
            exact(*ended.last().expect("frames"), [0.0; 2]);
            heard
        };
        let first = choose();
        assert!(first.iter().any(|frame| frame[0] != 0.0));
        for (again, before) in choose().iter().zip(&first) {
            exact(*again, *before);
        }
        assert_eq!(handle.record().music_underrun_frames, 0);
    }

    #[test]
    fn bounded_storage_backpressure_and_corrupt_block_rejection() {
        let short_frames = 10 * qoa::FRAME_SAMPLES;
        let long_frames = 40 * qoa::FRAME_SAMPLES;
        let short_prod = layered_fixture(short_frames, Some(2_000), false, &LAYER_NAMES);
        let long_prod = layered_fixture(long_frames, Some(2_000), false, &LAYER_NAMES);
        let short_layout = MusicLayout::open(&short_prod).expect("short layout");
        let long_layout = MusicLayout::open(&long_prod).expect("long layout");

        let (mut handle, mut mix) = audio(config());
        let (short_id, short_alloc) = count(|| {
            handle
                .open_progressive_music(&short_prod[..short_layout.header_bytes()], 3)
                .expect("open short")
        });
        let (long_id, long_alloc) = count(|| {
            handle
                .open_progressive_music(&long_prod[..long_layout.header_bytes()], 3)
                .expect("open long")
        });
        let short_status = handle
            .progressive_music_status(short_id)
            .expect("short status");
        let long_status = handle
            .progressive_music_status(long_id)
            .expect("long status");
        assert_eq!(short_status.retained_bytes, long_status.retained_bytes);
        assert_eq!(short_alloc.bytes, long_alloc.bytes);

        // Unpulled burst above capacity stops at bound 3 and reports backpressure immediately.
        let mut accepted = 0;
        let mut full_hits = 0;
        for _ in 0..8 {
            let range = handle
                .progressive_music_status(short_id)
                .expect("status")
                .next_range
                .expect("range");
            match handle
                .feed_music_block(short_id, &short_prod[range])
                .expect("valid block")
            {
                BlockFeed::Accepted => accepted += 1,
                BlockFeed::Full => full_hits += 1,
                BlockFeed::Complete => panic!("looping track never completes"),
            }
        }
        assert_eq!(accepted, 3);
        assert_eq!(full_hits, 5);
        let status = handle.progressive_music_status(short_id).expect("status");
        assert_eq!(status.queued, 3);
        assert_eq!(status.high_water, 3);
        assert_eq!(handle.record().music_block_high_water, 3);

        // Drain one block by pulling one stretch, then offer a block with a corrupted QOA header
        // in each of the 4 layers: every corrupt block is rejected with a typed error and leaves
        // queued blocks intact and playable.
        handle.say_music(Some(short_id), 0.0).expect("say");
        handle.update();
        drop(pull(&mut mix, qoa::FRAME_SAMPLES as usize));
        let status_after = handle.progressive_music_status(short_id).expect("status");
        assert_eq!(status_after.queued, 2);

        let next_range = status_after.next_range.expect("next range");
        let frame_len = next_range.len() / short_layout.layers();
        for layer in 0..short_layout.layers() {
            let mut corrupt = short_prod[next_range.clone()].to_vec();
            corrupt[layer * frame_len] ^= 0xff;
            assert_eq!(
                handle.feed_music_block(short_id, &corrupt),
                Err(Error::Product(AudioProductError::Qoa))
            );
        }
        assert_eq!(
            handle
                .progressive_music_status(short_id)
                .expect("status")
                .queued,
            2
        );

        // Queued blocks still play cleanly, and the valid next block is accepted.
        assert_eq!(
            handle
                .feed_music_block(short_id, &short_prod[next_range])
                .expect("valid after corrupt"),
            BlockFeed::Accepted
        );
        let out = pull(&mut mix, 512);
        assert!(out.iter().any(|f| f[0] != 0.0 || f[1] != 0.0));
        assert_eq!(handle.record().music_underrun_frames, 0);
    }

    #[test]
    fn stalled_source_underruns_all_layers_in_step_while_speech_and_effects_continue() {
        let frames = 10 * qoa::FRAME_SAMPLES;
        let product = layered_fixture(frames, Some(1_000), false, &LAYER_NAMES);
        let layout = MusicLayout::open(&product).expect("layout");

        let (mut handle, mut mix) = audio(Config {
            crowd: Some(CrowdConfig::default()),
            ..config()
        });
        let (mut ref_h, mut ref_m) = audio(Config {
            crowd: Some(CrowdConfig::default()),
            ..config()
        });

        let prog = handle
            .open_progressive_music(&product[..layout.header_bytes()], 2)
            .expect("open");
        let whole = ref_h.add_music(&product).expect("whole");

        // Feed only stretch 0.
        let r0 = handle
            .progressive_music_status(prog)
            .expect("status")
            .next_range
            .expect("r0");
        assert_eq!(
            handle.feed_music_block(prog, &product[r0]).expect("feed 0"),
            BlockFeed::Accepted
        );

        let gains = [1.0, 0.75, 0.5, 0.25];
        handle
            .say_music_layers(Some(prog), &gains, 0.0)
            .expect("say");
        ref_h
            .say_music_layers(Some(whole), &gains, 0.0)
            .expect("say whole");
        handle.update();
        ref_h.update();

        // Pull all of stretch 0.
        let p0 = pull(&mut mix, qoa::FRAME_SAMPLES as usize);
        let w0 = pull(&mut ref_m, qoa::FRAME_SAMPLES as usize);
        for (a, b) in p0.iter().zip(&w0) {
            exact(*a, *b);
        }
        assert_eq!(handle.record().music_position, Some(qoa::FRAME_SAMPLES));

        // Now stall (do not feed stretch 1): music contributes zero and counts underrun frames,
        // while speech and effects continue unaffected.
        let speech_snd = mono(&mut handle, vec![2_048; 256]);
        let fx_snd = mono(&mut handle, vec![1_024; 256]);
        handle.play_speech(Play {
            settings: VoiceSettings {
                volume: 0.5,
                ..VoiceSettings::default()
            },
            ..Play::new(speech_snd, 1)
        });
        handle.play(Play {
            settings: VoiceSettings {
                volume: 0.5,
                ..VoiceSettings::default()
            },
            ..Play::new(fx_snd, 2)
        });
        let stalled = pull(&mut mix, 128);
        assert_eq!(handle.record().music_underrun_frames, 128);
        assert_eq!(handle.record().music_position, Some(qoa::FRAME_SAMPLES));
        // Output is purely speech + effect (no music contribution).
        let expected_se = (2_048.0 * 0.5 + 1_024.0 * 0.5) / 32_768.0;
        for frame in &stalled {
            assert!((frame[0] - expected_se).abs() < 1e-5);
        }
        // Finish the speech/effect voices and let duck release settle while still stalled.
        drop(pull(&mut mix, 6_000));
        assert_eq!(handle.record().music_position, Some(qoa::FRAME_SAMPLES));
        assert_eq!(handle.record().music_underrun_frames, 6_128);

        // Feed stretch 1: all 4 layers resume together in step from exact frame 5120!
        let r1 = handle
            .progressive_music_status(prog)
            .expect("status")
            .next_range
            .expect("r1");
        assert_eq!(
            handle.feed_music_block(prog, &product[r1]).expect("feed 1"),
            BlockFeed::Accepted
        );
        let resumed = pull(&mut mix, 512);
        let ref_next = pull(&mut ref_m, 512);
        for (a, b) in resumed.iter().zip(&ref_next) {
            exact(*a, *b);
        }
    }
}

mod recovery {
    use std::time::Instant;

    use thrum_audio::{
        BlockFeed, Buses, Config, CrowdConfig, Ducking, Fate, Handle, Outcome, Play, VoiceSettings,
        diagnostics::{Digest, LAYER_NAMES, ReferenceRun, layered_fixture},
    };
    use thrum_audio_format::{MusicLayout, qoa};
    use thrum_test_support::allocations::count;

    use crate::{
        allocations::watch_free,
        support::{audio, close, config, exact, mono, outcomes, place, pull},
    };

    fn run_crowded_offline(splits: &[usize]) -> (Vec<[f32; 2]>, usize, usize) {
        let frames = 10 * qoa::FRAME_SAMPLES + 1_000;
        let loop_point = qoa::FRAME_SAMPLES + 500;
        let product = layered_fixture(frames, Some(loop_point), false, &LAYER_NAMES);
        let layout = MusicLayout::open(&product).expect("layout");

        let cfg = Config {
            crowd: Some(CrowdConfig::default()),
            one_shots: 3,
            emitters: 2,
            commands: 8,
            ramp_frames: 8,
            glide_step: 1.0 / 8.0,
            ..config()
        };
        let (mut handle, mut mix) = audio(cfg);
        handle.set_buses(Buses {
            ducking: Ducking {
                floor: 0.5,
                attack: 0.5 / 8.0,
                release: 0.5 / 16.0,
            },
            ..Buses::default()
        });

        let sp_snd = mono(&mut handle, vec![3_072; 256]);
        let fx_snd = mono(&mut handle, vec![6_144; 256]);
        let loop_samples: Vec<i16> = (0..2_400_i16).map(|i| -6_000 + i * 5).collect();
        let loop_snd = mono(&mut handle, loop_samples);

        let track = handle
            .open_progressive_music(&product[..layout.header_bytes()], 2)
            .expect("open progressive");
        // Burst local source above block capacity (2).
        for _ in 0..4 {
            let range = handle
                .progressive_music_status(track)
                .expect("status")
                .next_range
                .expect("range");
            let _ = handle
                .feed_music_block(track, &product[range])
                .expect("feed");
        }
        assert_eq!(handle.record().music_block_high_water, 2);
        handle
            .say_music_layers(Some(track), &[0.8, 0.5, 0.3, 0.6], 0.0)
            .expect("say");

        let voiced_em = handle
            .start_emitter_with_priority(
                loop_snd,
                VoiceSettings {
                    volume: 0.25,
                    pitch: 1.1,
                    place: Some(place(0.0, 0.0, 10.0)),
                    ..VoiceSettings::default()
                },
                5,
            )
            .expect("voiced");
        let virtual_em = handle
            .start_emitter_with_priority(
                loop_snd,
                VoiceSettings {
                    volume: 0.25,
                    pitch: 0.9,
                    place: Some(place(20.0, 0.0, 10.0)),
                    ..VoiceSettings::default()
                },
                1,
            )
            .expect("virtual");
        handle.update();
        assert!(handle.emitter_voiced(voiced_em));
        assert!(!handle.emitter_voiced(virtual_em));

        let mut out = Vec::new();
        let mut si = 0;
        let mut pull_split = |m: &mut thrum_audio::Mix, total: usize| {
            let mut left = total;
            while left > 0 {
                let step = splits[si % splits.len()].min(left);
                si += 1;
                out.extend(pull(m, step));
                left -= step;
            }
        };

        // Start speech and burst effects above one-shot and command capacities.
        let sp1 = handle.play_speech(Play {
            settings: VoiceSettings {
                volume: 0.3,
                ..VoiceSettings::default()
            },
            ..Play::new(sp_snd, 10)
        });
        let mut burst = Vec::new();
        for i in 0..12 {
            burst.push(handle.play(Play {
                settings: VoiceSettings {
                    volume: 0.9,
                    ..VoiceSettings::default()
                },
                ..Play::new(fx_snd, 100 + i)
            }));
        }
        pull_split(&mut mix, 64);

        let batch1 = outcomes(&mut handle);
        assert_eq!(batch1.len(), 1 + burst.len());
        assert_eq!(batch1[0].number, sp1);
        assert_eq!(batch1[0].fate, Fate::Started);
        assert!(handle.record().queue_high_water <= cfg.commands);

        // Queue another play right before stopping offline mid-duck and mid-stream.
        let pending_before_stop = handle.play(Play {
            tick: Some(55),
            ..Play::new(fx_snd, 200)
        });
        let pos_before_stop = handle.record().music_position;
        let frames_before_stop = handle.record().frames;

        mix.stop_pulling();
        assert_eq!(handle.record().epoch, 1);
        assert_eq!(handle.record().frames, frames_before_stop);
        let stop_out = outcomes(&mut handle);
        assert_eq!(
            stop_out,
            [Outcome {
                number: pending_before_stop,
                event: 200,
                tick: Some(55),
                epoch: 0,
                fate: Fate::Interrupted,
            }]
        );

        // Bring virtual emitter in range while stopped; resume in new epoch.
        handle.move_emitter(virtual_em, Some(place(0.0, 0.0, 10.0)));
        handle.update();
        mix.start_pulling();
        assert_eq!(handle.record().music_position, pos_before_stop);

        // New speech play in epoch 1 starts once with fresh ducking.
        let sp2 = handle.play_speech(Play {
            settings: VoiceSettings {
                volume: 0.3,
                ..VoiceSettings::default()
            },
            ..Play::new(sp_snd, 300)
        });
        pull_split(&mut mix, 64);
        let resumed_out = outcomes(&mut handle);
        assert_eq!(resumed_out.len(), 1);
        assert_eq!(resumed_out[0].number, sp2);
        assert_eq!(resumed_out[0].epoch, 1);
        assert_eq!(resumed_out[0].fate, Fate::Started);

        let rec = handle.record();
        (out, rec.queue_high_water, rec.music_block_high_water)
    }

    #[test]
    fn crowded_encounter_offline_interruption_split_pulls_bypass_and_zero_heap() {
        // 1. Offline crowded encounter + split-pull determinism.
        let (whole, cmd_hw, blk_hw) = run_crowded_offline(&[10_000]);
        let (split, _, _) = run_crowded_offline(&[1, 13, 37, 64]);
        assert_eq!(whole.len(), split.len());
        for (a, b) in whole.iter().zip(&split) {
            exact(*a, *b);
        }
        assert!(cmd_hw <= 8);
        assert_eq!(blk_hw, 2);

        // 2. Bypass preserves existing reference script digest.
        let mut script = ReferenceRun::default();
        let mut digest = Digest::default();
        let mut buf = [0.0; 1024];
        while script.remaining() != 0 {
            let n = script.pull(&mut buf);
            digest.write(&buf[..n * 2]);
        }
        let expected_digest = include_str!("reference.digest").trim();
        assert_eq!(format!("{:016x}", digest.finish()), expected_digest);

        // 3. Zero allocations and zero frees in warmed pulls across eviction, virtual re-entry,
        //    block handoff, starvation, and recovery, plus cost measurements.
        let frames = 10 * qoa::FRAME_SAMPLES;
        let product = layered_fixture(frames, Some(1_024), false, &LAYER_NAMES);
        let layout = MusicLayout::open(&product).expect("layout");

        let measure = |crowd_enabled: bool| -> (f64, f64, usize, usize, usize) {
            let cfg = Config {
                crowd: crowd_enabled.then(CrowdConfig::default),
                one_shots: 4,
                emitters: 2,
                commands: 32,
                ..config()
            };
            let (mut handle, mut mix) = audio(cfg);
            let s1 = mono(&mut handle, vec![2_048; 1_024]);
            let s2 = mono(&mut handle, vec![1_024; 1_024]);
            let track = if crowd_enabled {
                let id = handle
                    .open_progressive_music(&product[..layout.header_bytes()], 3)
                    .expect("prog");
                while let Some(range) = handle
                    .progressive_music_status(id)
                    .expect("status")
                    .next_range
                {
                    if handle.feed_music_block(id, &product[range]).expect("feed")
                        != BlockFeed::Accepted
                    {
                        break;
                    }
                }
                id
            } else {
                handle.add_music(&product).expect("whole")
            };
            handle
                .say_music_layers(Some(track), &[1.0, 0.7, 0.4, 0.2], 0.0)
                .expect("say");
            let e1 = handle
                .start_emitter_with_priority(
                    s1,
                    VoiceSettings {
                        volume: 0.4,
                        pitch: 1.1,
                        place: Some(place(0.0, 0.0, 10.0)),
                        ..VoiceSettings::default()
                    },
                    1,
                )
                .expect("e1");
            let e2 = handle
                .start_emitter_with_priority(
                    s2,
                    VoiceSettings {
                        volume: 0.4,
                        pitch: 0.9,
                        place: Some(place(1.0, 0.0, 10.0)),
                        ..VoiceSettings::default()
                    },
                    2,
                )
                .expect("e2");
            let e3 = handle
                .start_emitter_with_priority(
                    s1,
                    VoiceSettings {
                        volume: 0.4,
                        pitch: 1.2,
                        place: Some(place(20.0, 0.0, 10.0)),
                        ..VoiceSettings::default()
                    },
                    5,
                )
                .expect("e3");
            handle.update();
            // Warm pull (also initializes speech bus processor).
            handle.play_speech(Play::new(s1, 1));
            let mut scratch = vec![0.0_f32; 512 * 2];
            mix.pull(&mut scratch);
            drop(outcomes(&mut handle));

            // Check zero heap activity in warmed pulls across eviction, virtual re-entry,
            // block handoff, starvation, and recovery.
            if crowd_enabled {
                // Move e3 in range to evict e1.
                handle.move_emitter(e3, Some(place(0.0, 0.0, 10.0)));
                handle.update();
                // Pull across eviction + stretch handoff + starvation.
                let (((), allocs), frees) = watch_free(0, || {
                    count(|| {
                        for _ in 0..32 {
                            mix.pull(&mut scratch);
                        }
                    })
                });
                assert_eq!(allocs.count, 0, "warmed pull allocated");
                assert_eq!(frees, 0, "warmed pull freed");

                // Stop and resume recovery pull with zero heap activity.
                mix.stop_pulling();
                handle.move_emitter(e3, Some(place(20.0, 0.0, 10.0)));
                handle.update();
                mix.start_pulling();
                let (((), allocs2), frees2) = watch_free(0, || {
                    count(|| {
                        mix.pull(&mut scratch);
                    })
                });
                assert_eq!(allocs2.count, 0, "recovery pull allocated");
                assert_eq!(frees2, 0, "recovery pull freed");

                // Refeed blocks for timing loop.
                while let Some(range) = handle
                    .progressive_music_status(track)
                    .expect("status")
                    .next_range
                {
                    if handle
                        .feed_music_block(track, &product[range])
                        .expect("feed")
                        != BlockFeed::Accepted
                    {
                        break;
                    }
                }
            }

            let iters = 200;
            let t0 = Instant::now();
            for i in 0..iters {
                let x = if i % 2 == 0 { 0.0 } else { 20.0 };
                handle.move_emitter(e3, Some(place(x, 0.0, 10.0)));
                handle.update();
            }
            let update_us = t0.elapsed().as_secs_f64() * 1e6 / f64::from(iters);

            let mut pull_elapsed_ns = 0_u128;
            for _ in 0..iters {
                if crowd_enabled {
                    while let Some(range) = handle
                        .progressive_music_status(track)
                        .expect("status")
                        .next_range
                    {
                        if handle
                            .feed_music_block(track, &product[range])
                            .expect("feed")
                            != BlockFeed::Accepted
                        {
                            break;
                        }
                    }
                }
                let t1 = Instant::now();
                mix.pull(&mut scratch);
                pull_elapsed_ns += t1.elapsed().as_nanos();
            }
            let pull_us = pull_elapsed_ns as f64 / (1e3 * f64::from(iters));

            let retained = if crowd_enabled {
                handle
                    .progressive_music_status(track)
                    .expect("status")
                    .retained_bytes
            } else {
                product.len()
            };
            let rec = handle.record();
            let _ = (e1, e2);
            (
                update_us,
                pull_us,
                retained,
                rec.queue_high_water,
                rec.music_block_high_water,
            )
        };

        let (c_upd, c_pull, c_bytes, c_cmd_hw, c_blk_hw) = measure(true);
        let (d_upd, d_pull, d_bytes, d_cmd_hw, d_blk_hw) = measure(false);
        println!(
            "WP10.3 cost record: crowded(update_us={c_upd:.2}, pull_512f_us={c_pull:.2}, progressive_retained_bytes={c_bytes}, cmd_hw={c_cmd_hw}, blk_hw={c_blk_hw}) disabled(update_us={d_upd:.2}, pull_512f_us={d_pull:.2}, whole_track_bytes={d_bytes}, cmd_hw={d_cmd_hw}, blk_hw={d_blk_hw})"
        );
        assert!(c_bytes < d_bytes);
        close(0.0, 0.0, 0.0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn crowded_encounter_mac_stand_in_recovery() {
        use thrum_audio::output::{AppleOutput, OutputError, OutputState};

        let frames = 10 * qoa::FRAME_SAMPLES + 500;
        let loop_point = qoa::FRAME_SAMPLES + 400;
        let product = layered_fixture(frames, Some(loop_point), false, &LAYER_NAMES);
        let layout = MusicLayout::open(&product).expect("layout");

        let cfg = Config {
            crowd: Some(CrowdConfig::default()),
            one_shots: 3,
            emitters: 2,
            commands: 8,
            ramp_frames: 8,
            glide_step: 1.0 / 8.0,
            ..config()
        };
        let (mut handle, mix) = Handle::new(cfg).expect("valid config");
        handle.set_buses(Buses {
            ducking: Ducking {
                floor: 0.5,
                attack: 0.5 / 8.0,
                release: 0.5 / 16.0,
            },
            ..Buses::default()
        });

        let sp_snd = mono(&mut handle, vec![3_072; 256]);
        let fx_snd = mono(&mut handle, vec![6_144; 256]);
        let loop_snd = mono(&mut handle, vec![2_048; 1_024]);

        let track = handle
            .open_progressive_music(&product[..layout.header_bytes()], 2)
            .expect("open progressive");
        for _ in 0..3 {
            let range = handle
                .progressive_music_status(track)
                .expect("status")
                .next_range
                .expect("range");
            let _ = handle
                .feed_music_block(track, &product[range])
                .expect("feed");
        }
        handle
            .say_music_layers(Some(track), &[1.0, 0.5, 0.25, 0.75], 0.0)
            .expect("say");
        let em_voiced = handle
            .start_emitter_with_priority(
                loop_snd,
                VoiceSettings {
                    volume: 0.25,
                    pitch: 1.0,
                    place: Some(place(0.0, 0.0, 10.0)),
                    ..VoiceSettings::default()
                },
                5,
            )
            .expect("voiced");
        let em_virtual = handle
            .start_emitter_with_priority(
                loop_snd,
                VoiceSettings {
                    volume: 0.25,
                    pitch: 1.25,
                    place: Some(place(20.0, 0.0, 10.0)),
                    ..VoiceSettings::default()
                },
                1,
            )
            .expect("virtual");
        handle.update();

        let mut output = AppleOutput::stand_in(mix);
        output.stand_in_set_device(1, true, true, false);
        output.stand_in_set_default(Some(1), false);
        output.open().expect("initial open succeeds");
        assert_eq!(output.state(), (OutputState::Running, 0));

        let sp1 = handle.play_speech(Play {
            settings: VoiceSettings {
                volume: 0.3,
                ..VoiceSettings::default()
            },
            ..Play::new(sp_snd, 1)
        });
        for i in 0..10 {
            handle.play(Play {
                settings: VoiceSettings {
                    volume: 0.9,
                    ..VoiceSettings::default()
                },
                ..Play::new(fx_snd, 10 + i)
            });
        }
        let mut pull_buf = vec![0.0_f32; 64 * 2];
        output.stand_in_pull(&mut pull_buf);
        let init_out = outcomes(&mut handle);
        assert_eq!(init_out[0].number, sp1);
        assert_eq!(init_out[0].fate, Fate::Started);

        let queued = handle.play(Play {
            tick: Some(99),
            ..Play::new(fx_snd, 50)
        });
        let pos_before = handle.record().music_position;
        let frames_before = handle.record().frames;

        // Lose device 1 mid-burst and mid-duck.
        output.stand_in_set_device(1, false, false, true);
        output.stand_in_set_default(None, true);
        assert_eq!(output.service(), Err(OutputError::Unavailable));
        assert_eq!(output.state(), (OutputState::WithoutDevice, 1));
        assert_eq!(handle.record().frames, frames_before);
        assert_eq!(
            outcomes(&mut handle),
            [Outcome {
                number: queued,
                event: 50,
                tick: Some(99),
                epoch: 0,
                fate: Fate::Interrupted,
            }]
        );

        // Replacement device 2 arrives; service alone recovers in epoch 1.
        handle.move_emitter(em_virtual, Some(place(0.0, 0.0, 10.0)));
        handle.update();
        assert!(handle.emitter_voiced(em_voiced));
        assert!(handle.emitter_voiced(em_virtual));

        output.stand_in_set_device(2, true, true, false);
        output.stand_in_set_default(Some(2), true);
        output
            .service()
            .expect("service recovers on replacement device");
        assert_eq!(output.state(), (OutputState::Running, 1));
        assert_eq!(handle.record().music_position, pos_before);

        // First resumed frame starts from silence (rises over one ramp), and new speech starts once.
        let sp2 = handle.play_speech(Play {
            settings: VoiceSettings {
                volume: 0.3,
                ..VoiceSettings::default()
            },
            ..Play::new(sp_snd, 60)
        });
        let mut resumed = vec![[0.0_f32; 2]; cfg.ramp_frames as usize + 8];
        output.stand_in_pull(resumed.as_flattened_mut());
        exact(resumed[0], [0.0; 2]);
        assert!(resumed[cfg.ramp_frames as usize][0] != 0.0);
        let sp2_out = outcomes(&mut handle);
        assert_eq!(sp2_out.len(), 1);
        assert_eq!(sp2_out[0].number, sp2);
        assert_eq!(sp2_out[0].epoch, 1);
        assert_eq!(sp2_out[0].fate, Fate::Started);
        assert!(handle.record().queue_high_water <= cfg.commands);
        assert!(handle.record().music_block_high_water <= 2);
    }
}

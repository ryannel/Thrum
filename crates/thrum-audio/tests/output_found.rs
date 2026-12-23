#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use thrum_audio::{
    Config, Fate, Handle, Outcome, Play, VoiceSettings, Volumes,
    output::{AppleOutput, OutputError, OutputState},
};

#[cfg(target_os = "macos")]
use crate::support::{exact, mono, outcomes, pcm};

#[cfg(target_os = "macos")]
#[test]
fn lost_and_replaced_recovers_via_service_alone() {
    let config = Config::default();
    let (mut handle, mix) = Handle::new(config).expect("valid configuration");
    let sound = mono(&mut handle, vec![8192; 1024]);
    let one_shot = mono(&mut handle, vec![4096; 256]);
    let emitter = handle
        .start_emitter(sound, VoiceSettings::default())
        .expect("valid emitter");
    let track_a = handle
        .add_music(include_bytes!("fixtures/audio/track-a.music"))
        .expect("cooked track");
    let track_b = handle
        .add_music(include_bytes!("fixtures/audio/track-b.music"))
        .expect("cooked track");
    handle.say_music(Some(track_a), 0.0).expect("valid request");
    handle.update();

    let mut output = AppleOutput::stand_in(mix);
    output.stand_in_set_device(1, true, true, false);
    output.stand_in_set_default(Some(1), false);
    output.open().expect("initial open succeeds");
    assert_eq!(output.state(), (OutputState::Running, 0));
    output.stand_in_pull(&mut [0.0; 512]);

    // Queue a one-shot before the device is lost; it must never sound.
    let queued = handle.play(Play {
        tick: Some(77),
        ..Play::new(one_shot, 101)
    });

    // Pull out device 1: IsAlive drops to 0 and default device clears.
    output.stand_in_set_device(1, false, false, true);
    output.stand_in_set_default(None, true);
    assert_eq!(output.service(), Err(OutputError::Unavailable));
    assert_eq!(output.state(), (OutputState::WithoutDevice, 1));
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number: queued,
            event: 101,
            tick: Some(77),
            epoch: 0,
            fate: Fate::Interrupted,
        }]
    );

    // While without a device, plays get NothingPulling and settings updates are kept.
    handle.update();
    let during_loss = handle.play(Play {
        tick: Some(78),
        ..Play::new(one_shot, 102)
    });
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number: during_loss,
            event: 102,
            tick: Some(78),
            epoch: 1,
            fate: Fate::NothingPulling,
        }]
    );

    handle.set_emitter(
        emitter,
        VoiceSettings {
            volume: 0.5,
            ..VoiceSettings::default()
        },
    );
    handle.set_volumes(Volumes {
        music: 0.0,
        ..Volumes::default()
    });
    handle.say_music(Some(track_b), 0.0).expect("valid request");
    handle.update();

    // Device 2 arrives and notifies as the new default; service alone recovers in epoch 1.
    output.stand_in_set_device(2, true, true, false);
    output.stand_in_set_default(Some(2), true);
    output.service().expect("service recovers on new default");
    assert_eq!(output.state(), (OutputState::Running, 1));

    let ramp = config.ramp_frames as usize;
    let mut resumed = vec![[0.0; 2]; ramp + 1];
    output.stand_in_pull(resumed.as_flattened_mut());
    exact(resumed[0], [0.0; 2]);
    let max_step = pcm(4096) / config.ramp_frames as f32 + 1e-6;
    for pair in resumed.windows(2) {
        assert!(
            (pair[1][0] - pair[0][0]).abs() <= max_step,
            "ramp step exceeded bound: {} -> {}",
            pair[0][0],
            pair[1][0]
        );
    }
    exact(resumed[ramp], [pcm(4096); 2]);

    let record = handle.record();
    assert_eq!(record.epoch, 1);
    assert_eq!(record.current_track, Some(track_b));
    assert_eq!(record.voices, 1);

    // Restore music volume and verify the updated track is actually sounding.
    handle.set_volumes(Volumes::default());
    handle.update();
    let mut with_music = [[0.0; 2]; 256];
    output.stand_in_pull(with_music.as_flattened_mut());
    assert!(
        with_music
            .iter()
            .any(|frame| frame[0].to_bits() != pcm(4096).to_bits())
    );
    assert_eq!(outcomes(&mut handle), []);
}

#[cfg(target_os = "macos")]
#[test]
fn absent_at_start_opens_when_device_notifies() {
    let (mut handle, mix) = Handle::new(Config::default()).expect("valid configuration");
    let sound = mono(&mut handle, vec![4096; 64]);
    let mut output = AppleOutput::stand_in(mix);

    assert_eq!(output.open(), Err(OutputError::Unavailable));
    assert_eq!(output.state(), (OutputState::WithoutDevice, 0));

    handle.update();
    let missed = handle.play(Play::new(sound, 201));
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number: missed,
            event: 201,
            tick: None,
            epoch: 0,
            fate: Fate::NothingPulling,
        }]
    );

    // A device appears and notifies the default-device listener registered by open().
    output.stand_in_set_device(1, true, true, false);
    output.stand_in_set_default(Some(1), true);
    output
        .service()
        .expect("service opens newly arrived device");
    assert_eq!(output.state(), (OutputState::Running, 0));

    let played = handle.play(Play::new(sound, 202));
    handle.update();
    let mut buf = [[0.0; 2]; 64];
    output.stand_in_pull(buf.as_flattened_mut());
    exact(buf[0], [pcm(4096); 2]);
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number: played,
            event: 202,
            tick: None,
            epoch: 0,
            fate: Fate::Started,
        }]
    );
}

#[cfg(target_os = "macos")]
#[test]
fn ready_late_recovers_within_five_seconds_without_notification() {
    let (mut handle, mix) = Handle::new(Config::default()).expect("valid configuration");
    let sound = mono(&mut handle, vec![2048; 32]);
    let mut output = AppleOutput::stand_in(mix);

    // First open finds no device and registers the default listener.
    assert_eq!(output.open(), Err(OutputError::Unavailable));
    assert_eq!(output.state(), (OutputState::WithoutDevice, 0));

    // Device 1 becomes default and notifies, but opening its unit fails because it is not ready.
    output.stand_in_set_device(1, true, false, false);
    output.stand_in_set_default(Some(1), true);
    assert_eq!(output.service(), Err(OutputError::Unavailable));
    assert_eq!(output.state(), (OutputState::WithoutDevice, 0));

    let missed = handle.play(Play::new(sound, 301));
    assert_eq!(
        outcomes(&mut handle),
        [Outcome {
            number: missed,
            event: 301,
            tick: None,
            epoch: 0,
            fate: Fate::NothingPulling,
        }]
    );

    // Device becomes ready with no notification at all.
    output.stand_in_set_device(1, true, true, false);
    let started = Instant::now();
    while output.state().0 != OutputState::Running && started.elapsed() < Duration::from_secs(5) {
        let _ = output.service();
        if output.state().0 == OutputState::Running {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        output.state(),
        (OutputState::Running, 0),
        "output did not recover within 5s of service calls"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[cfg(target_os = "macos")]
#[test]
fn closed_and_suspended_outputs_respect_owner_intent() {
    let interval = AppleOutput::retry_interval();
    assert!(
        interval >= Duration::from_millis(250) && interval <= Duration::from_secs(2),
        "retry interval {interval:?} must be between 0.25s and 2s"
    );

    // Closed output: never reopened by service even with a device present and notified.
    let (_handle_closed, mix_closed) = Handle::new(Config::default()).expect("valid configuration");
    let mut closed = AppleOutput::stand_in(mix_closed);
    closed.stand_in_set_device(1, true, true, false);
    closed.stand_in_set_default(Some(1), false);
    closed.open().expect("open succeeds");
    let tries_before_close = closed.open_attempts();
    closed.close();
    assert_eq!(closed.state(), (OutputState::WithoutDevice, 1));

    closed.stand_in_set_default(Some(1), true);
    for _ in 0..1_000 {
        closed.service().expect("closed service is a no-op");
    }
    assert_eq!(closed.state(), (OutputState::WithoutDevice, 1));
    assert_eq!(closed.open_attempts(), tries_before_close);

    // Wait more than two retry intervals while continuing to notify and service.
    let wait_until = Instant::now() + interval * 2 + Duration::from_millis(100);
    while Instant::now() < wait_until {
        closed.stand_in_set_default(Some(1), true);
        closed.service().expect("closed service stays silent");
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(closed.state(), (OutputState::WithoutDevice, 1));
    assert_eq!(closed.open_attempts(), tries_before_close);

    // Suspended output whose device is lost: no try until owner calls resume().
    let (_handle_susp, mix_susp) = Handle::new(Config::default()).expect("valid configuration");
    let mut suspended = AppleOutput::stand_in(mix_susp);
    suspended.stand_in_set_device(1, true, true, false);
    suspended.stand_in_set_default(Some(1), false);
    suspended.open().expect("open succeeds");
    let tries_after_open = suspended.open_attempts();
    suspended.suspend().expect("owner suspended");
    assert_eq!(suspended.state(), (OutputState::Suspended, 1));

    // Lose device 1 while suspended, then make device 2 available and notified.
    suspended.stand_in_set_device(1, false, false, true);
    suspended.stand_in_set_default(None, true);
    assert_eq!(suspended.service(), Err(OutputError::Unavailable));
    assert_eq!(suspended.state(), (OutputState::WithoutDevice, 1));
    assert_eq!(suspended.open_attempts(), tries_after_open);

    suspended.stand_in_set_device(2, true, true, false);
    suspended.stand_in_set_default(Some(2), true);
    for _ in 0..1_000 {
        suspended
            .service()
            .expect("suspended output must not try to open");
    }
    assert_eq!(suspended.state(), (OutputState::WithoutDevice, 1));
    assert_eq!(suspended.open_attempts(), tries_after_open);

    let wait_until = Instant::now() + interval * 2 + Duration::from_millis(100);
    while Instant::now() < wait_until {
        suspended.stand_in_set_default(Some(2), true);
        suspended
            .service()
            .expect("suspended output still does not try");
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(suspended.state(), (OutputState::WithoutDevice, 1));
    assert_eq!(suspended.open_attempts(), tries_after_open);

    // Resume opens the replacement with no call to open().
    suspended.resume().expect("resume opens replacement");
    assert_eq!(suspended.state(), (OutputState::Running, 1));
    assert_eq!(suspended.open_attempts(), tries_after_open + 1);
}

#[cfg(target_os = "macos")]
#[test]
fn running_output_and_retry_rate_limit_and_healthy_route_change() {
    // Running output with nothing notified makes no try in 1,000 service calls.
    let (_handle_run, mix_run) = Handle::new(Config::default()).expect("valid configuration");
    let mut running = AppleOutput::stand_in(mix_run);
    running.stand_in_set_device(1, true, true, false);
    running.stand_in_set_default(Some(1), false);
    running.open().expect("open succeeds");
    assert_eq!(running.open_attempts(), 1);
    for _ in 0..1_000 {
        running.service().expect("running service succeeds");
    }
    assert_eq!(running.state(), (OutputState::Running, 0));
    assert_eq!(running.open_attempts(), 1);

    // Healthy change of default device while old device stays alive keeps epoch and makes no try.
    running.stand_in_set_device(2, true, true, false);
    running.stand_in_set_default(Some(2), true);
    running.service().expect("healthy default change succeeds");
    assert_eq!(running.state(), (OutputState::Running, 0));
    assert_eq!(running.open_attempts(), 1);

    // Straight after a failed try with nothing notified, 1,000 service calls make at most one further try.
    let (_handle_fail, mix_fail) = Handle::new(Config::default()).expect("valid configuration");
    let mut failing = AppleOutput::stand_in(mix_fail);
    failing.stand_in_set_device(1, true, false, false);
    failing.stand_in_set_default(Some(1), false);
    assert_eq!(failing.open(), Err(OutputError::Unavailable));
    let tries_after_fail = failing.open_attempts();
    for _ in 0..1_000 {
        let _ = failing.service();
    }
    let extra_tries = failing.open_attempts() - tries_after_fail;
    assert!(
        extra_tries <= 1,
        "expected at most 1 retry in 1,000 immediate service calls, got {extra_tries}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_fault_in_the_mix_silences_the_output_and_leaves_the_game() {
    let (mut handle, mix) = Handle::new(Config::default()).expect("valid configuration");
    let sound = mono(&mut handle, vec![4096; 4096]);
    let mut output = AppleOutput::stand_in(mix);
    output.stand_in_set_device(1, true, true, false);
    output.stand_in_set_default(Some(1), false);
    output.open().expect("a ready device opens");
    let sounding = handle.play(Play::new(sound, 1));
    let mut samples = [1.0; 256];
    output.stand_in_pull(&mut samples);
    assert!(samples[0] > 0.0);
    drop(outcomes(&mut handle));

    output.stand_in_fault();
    let mut samples = [1.0; 256];
    output.stand_in_pull(&mut samples);
    assert_eq!(samples.map(f32::to_bits), [0; 256]);
    output.stand_in_pull(&mut samples);
    assert_eq!(output.service(), Err(OutputError::Fault));
    assert_eq!(output.state().0, OutputState::WithoutDevice);
    assert_eq!(output.service(), Ok(()), "the fault is reported once");
    assert_eq!(output.resume(), Ok(()));

    handle.update();
    let later = handle.play(Play::new(sound, 2));
    assert!(later > sounding);
    let after = outcomes(&mut handle);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].fate, Fate::NothingPulling);
}

use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Barrier,
    thread,
    time::{Duration, Instant},
};
use thrum_audio::{
    Config, Fate, Handle, Outcome, Play, PlayNumber, Record, VoiceSettings, Volumes,
    diagnostics::{Digest, ReferenceRun},
    output::{AppleOutput, OutputMode, OutputState, Tap},
};
use thrum_audio_format::{SoundProduct, sound_header};

const CAPACITY: usize = 32_768;
const MUSIC: &[u8] = include_bytes!(concat!(
    env!("THRUM_ROOT"),
    "/crates/thrum-audio/tests/fixtures/audio/track-a.music"
));
const KEPT: &str = include_str!(concat!(
    env!("THRUM_ROOT"),
    "/crates/thrum-audio/tests/reference.digest"
));

struct Log {
    root: PathBuf,
    file: File,
}

impl Log {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            file: File::create(root.join("probe.log")).unwrap(),
        }
    }

    fn note(&mut self, note: impl std::fmt::Display) {
        writeln!(self.file, "{note}").unwrap();
        self.file.flush().unwrap();
    }

    fn tap(&mut self, name: &str, tap: &Tap) {
        let mut out =
            BufWriter::new(File::create(self.root.join(format!("{name}.f32le"))).unwrap());
        for &sample in &tap.samples {
            out.write_all(&sample.to_bits().to_le_bytes()).unwrap();
        }
        out.flush().unwrap();
        self.note(format_args!(
            "{name} {} stereo frames, pulls {:?}",
            tap.samples.len() / 2,
            tap.pulls
        ));
    }
}

fn device(config: Config) -> (AppleOutput, Handle) {
    let (handle, source) = Handle::new(config).unwrap();
    let mut output = AppleOutput::new(source, OutputMode::Silenced { frames: CAPACITY });
    output.arm_pulls(0).unwrap();
    output.open().unwrap();
    assert_eq!(output.state(), (OutputState::Running, 0));
    (output, handle)
}

fn wait_for(mut ready: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(8);
    while !ready() {
        assert!(Instant::now() < until, "unit did not render");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn render(output: &AppleOutput, pulls: usize) {
    let end = output.captured_pulls() + pulls;
    output.arm_pulls(pulls).unwrap();
    wait_for(|| output.captured_pulls() == end);
}

fn cooked_signal() -> Vec<u8> {
    let mut bytes = sound_header(173, 2).to_vec();
    for i in 0_i16..173 {
        bytes.extend_from_slice(&(1024 + i * 9).to_le_bytes());
        bytes.extend_from_slice(&(-3072 + i * 7).to_le_bytes());
    }
    bytes
}

fn assert_bits(observed: &[f32], expected: &[f32]) {
    assert_eq!(observed.len(), expected.len());
    for (index, (got, want)) in observed.iter().zip(expected).enumerate() {
        assert_eq!(
            got.to_bits(),
            want.to_bits(),
            "frame {} channel {}",
            index / 2,
            index % 2
        );
    }
}

fn zeros(samples: &[f32]) {
    assert_bits(samples, &vec![0.0; samples.len()]);
}

fn collect(handle: &mut Handle) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    handle.read_outcomes(|outcome| outcomes.push(outcome));
    outcomes
}

fn outcome(number: PlayNumber, play: Play, epoch: u64, fate: Fate) -> Outcome {
    Outcome {
        number,
        event: play.event,
        tick: play.tick,
        epoch,
        fate,
    }
}

fn verify_format(output: &AppleOutput, log: &mut Log) {
    let info = output.info().unwrap();
    assert_eq!(info.client.rate, 48_000.0);
    assert_eq!((info.client.channels, info.client.bits), (2, 32));
    assert!(info.client.float && info.client.interleaved);
    log.note(format_args!("unit {info:?}"));
}

#[cfg(target_os = "macos")]
fn host_time() -> u64 {
    unsafe { objc2_core_audio::AudioGetCurrentHostTime() }
}

#[cfg(target_os = "ios")]
fn host_time() -> u64 {
    0
}

#[cfg(target_os = "macos")]
fn log_host_time(log: &mut Log, called: u64, first_pull_host: u64) {
    assert_ne!(first_pull_host, 0);
    let nanos =
        i128::from(unsafe { objc2_core_audio::AudioConvertHostTimeToNanos(first_pull_host) })
            - i128::from(unsafe { objc2_core_audio::AudioConvertHostTimeToNanos(called) });
    log.note(format_args!("play call host time {called}, first sample presentation host time {first_pull_host}, delta {nanos} ns"));
}

#[cfg(target_os = "ios")]
fn log_host_time(_: &mut Log, _: u64, _: u64) {}

fn output_proofs(log: &mut Log) {
    let product = cooked_signal();
    let samples: Vec<_> = SoundProduct::open(&product)
        .unwrap()
        .samples()
        .map(|sample| f32::from(sample) / 32768.0)
        .collect();
    for with_play in [false, true] {
        let (output, mut handle) = device(Config::default());
        verify_format(&output, log);
        let sound = handle.add_cooked_sound(&product).unwrap();
        let play = Play {
            tick: Some(7),
            ..Play::new(sound, 23)
        };
        render(&output, 2);
        let initial = output.tap().unwrap();
        zeros(&initial.samples);
        let called = host_time();
        let started = Instant::now();
        let number = with_play.then(|| handle.play(play));
        render(&output, 1);
        let observed_elapsed = started.elapsed();
        render(&output, 3);
        let tap = output.tap().unwrap();
        let outcomes = collect(&mut handle);
        log.note(format_args!("with play {with_play}, outcomes {outcomes:?}"));
        if let Some(number) = number {
            let first = initial.samples.len();
            assert_bits(&tap.samples[first..first + samples.len()], &samples);
            assert!(tap.samples.len() > first + samples.len());
            zeros(&tap.samples[first + samples.len()..]);
            assert_eq!(outcomes, [outcome(number, play, 0, Fate::Started)]);
            log_host_time(log, called, tap.pulls[2].host_time);
            log.note(format_args!("play call through observation of first rendered pull (upper bound) {observed_elapsed:?}"));
        } else {
            assert!(outcomes.is_empty());
            assert!(tap.samples.len() > initial.samples.len());
            zeros(&tap.samples);
        }
        log.tap(if with_play { "play" } else { "absent" }, &tap);
    }

    let oracle = ReferenceRun::default();
    let frames = oracle.remaining();
    let mut output = AppleOutput::reference(oracle, frames);
    output.open().unwrap();
    wait_for(|| output.tap().unwrap().samples.len() == frames * 2);
    let tap = output.tap().unwrap();
    log.tap("reference", &tap);
    let mut digest = Digest::default();
    digest.write(&tap.samples);
    let actual = format!("{:016x}", digest.finish());
    log.note(format_args!(
        "reference digest {actual}, kept {}",
        KEPT.trim()
    ));
    if actual != KEPT.trim() {
        let mut oracle = ReferenceRun::default();
        let mut expected = vec![0.0; tap.samples.len()];
        oracle.pull(&mut expected);
        assert_bits(&tap.samples, &expected);
    }
    assert_eq!(actual, KEPT.trim());
}

const SHOT_FRAMES: usize = 131_072;
const LOOP: usize = 997;
const SETTINGS: VoiceSettings = VoiceSettings {
    volume: 0.5,
    pitch: 1.0,
    place: None,
};
const VOLUMES: Volumes = Volumes {
    effects: 0.5,
    music: 0.5,
    master: 0.5,
};

fn initial(handle: &mut Handle) -> (thrum_audio::EmitterId, Play) {
    let signal: Vec<i16> = (0..LOOP)
        .flat_map(|frame| {
            let i = i16::try_from(frame).unwrap();
            [4096 + i * 4, -3072 + i * 2]
        })
        .collect();
    let signal = handle.add_sound(signal.into(), 2).unwrap();
    let loop_id = handle
        .start_emitter(signal, VoiceSettings::default())
        .unwrap();
    let music = handle.add_music(MUSIC).unwrap();
    handle.say_music(Some(music), 0.0).unwrap();
    handle.update();
    let shot = handle
        .add_sound(vec![16384; SHOT_FRAMES].into(), 1)
        .unwrap();
    (
        loop_id,
        Play {
            tick: Some(61),
            ..Play::new(shot, 71)
        },
    )
}

struct Lifecycle {
    output: AppleOutput,
    handle: Handle,
    emitter: thrum_audio::EmitterId,
    play: Play,
    numbers: Vec<PlayNumber>,
    observed: Vec<Outcome>,
    stopped: Record,
    pulls: usize,
}

impl Lifecycle {
    fn config() -> Config {
        Config {
            glide_step: 1.0,
            ..Config::default()
        }
    }

    fn before(log: &mut Log) -> Self {
        let (output, mut handle) = device(Self::config());
        let (emitter, play) = initial(&mut handle);
        render(&output, 2);
        let number = handle.play(play);
        render(&output, 2);
        let observed = collect(&mut handle);
        assert_eq!(observed, [outcome(number, play, 0, Fate::Started)]);
        let tap = output.tap().unwrap();
        let shot_start = tap.pulls[2].first_frame * 2;
        assert!(tap.samples[shot_start] > 0.35);
        let pending = handle.play(play);
        log.note(format_args!(
            "queued {pending:?}; sounding {number:?}; foreground record {:?}",
            handle.record()
        ));
        Self {
            output,
            handle,
            emitter,
            play,
            numbers: vec![number, pending],
            observed,
            stopped: Record::default(),
            pulls: tap.pulls.len(),
        }
    }

    fn suspend(&mut self, log: &mut Log) {
        let before = self.handle.record();
        self.output.suspend().unwrap();
        self.stopped = self.handle.record();
        assert_eq!(self.output.state(), (OutputState::Suspended, 1));
        assert_eq!(before.frames, self.stopped.frames);
        assert_eq!(before.music_position, self.stopped.music_position);
        assert_eq!(
            (self.stopped.epoch, self.stopped.interrupted_voices),
            (1, 1)
        );
        self.numbers.push(self.handle.play(self.play));
        self.observed.extend(collect(&mut self.handle));
        assert_eq!(self.observed.len(), 3);
        assert!(
            self.observed
                .contains(&outcome(self.numbers[1], self.play, 0, Fate::Interrupted))
        );
        assert!(self.observed.contains(&outcome(
            self.numbers[2],
            self.play,
            1,
            Fate::NothingPulling
        )));
        self.handle.set_emitter(self.emitter, SETTINGS);
        self.handle.set_volumes(VOLUMES);
        self.handle.update();
        log.note(format_args!(
            "suspended {:?}; outcomes {:?}",
            self.stopped, self.observed
        ));
    }

    fn resume(&mut self, log: &mut Log) {
        assert_eq!(self.handle.record().frames, self.stopped.frames);
        assert_eq!(self.output.captured_pulls(), self.pulls);
        let start = Barrier::new(2);
        let writes = thread::scope(|scope| {
            let handle = &mut self.handle;
            let game = scope.spawn(|| {
                // Complete one write while stopped, then race further writes against restart.
                handle.set_volumes(Volumes {
                    master: 0.25,
                    ..VOLUMES
                });
                start.wait();
                let mut writes = 1;
                while !handle.record().pulling {
                    handle.set_volumes(Volumes {
                        master: if writes % 2 == 0 { 0.25 } else { 0.75 },
                        ..VOLUMES
                    });
                    writes += 1;
                    thread::yield_now();
                }
                writes
            });
            start.wait();
            self.output.resume().unwrap();
            game.join().unwrap()
        });
        let volumes = self.handle.volumes();
        log.note(format_args!(
            "game wrote volumes {writes} times across restart, final master {}",
            volumes.master
        ));
        assert_eq!(self.output.state(), (OutputState::Running, 1));
        render(&self.output, 4);
        let tap = self.output.tap().unwrap();
        let first = tap.pulls[self.pulls].first_frame;
        assert_eq!(u64::try_from(first).unwrap(), self.stopped.frames);
        assert!(tap.pulls[self.pulls..].iter().all(|pull| pull.epoch == 1));
        let resumed = &tap.samples[first * 2..];
        zeros(&resumed[..2]);
        assert!(resumed[2..].iter().any(|&s| s != 0.0));
        let (mut handle, mut oracle) = Handle::new(Self::config()).unwrap();
        let (emitter, _) = initial(&mut handle);
        oracle.start_pulling();
        oracle.pull(&mut vec![0.0; first * 2]);
        assert_eq!(handle.record().music_position, self.stopped.music_position);
        oracle.stop_pulling();
        handle.set_emitter(emitter, SETTINGS);
        handle.set_volumes(volumes);
        handle.update();
        oracle.start_pulling();
        let mut expected = vec![0.0; resumed.len()];
        oracle.pull(&mut expected);
        assert_bits(resumed, &expected);
        let record = self.handle.record();
        assert_eq!(record.music_position, handle.record().music_position);
        assert_eq!(record.interrupted_voices, 1);
        assert_eq!(record.voices, 1);
        assert!(collect(&mut self.handle).is_empty());
        log.note(format_args!("resumed {record:?}; matched {} frames with loop phase, music phase, new settings and one ramp against the uninterrupted-source buffer", resumed.len()/2));
        log.tap("lifecycle", &tap);
    }
}

#[cfg(target_os = "macos")]
fn deferred(log: &mut Log, commands: usize, emitters: usize) {
    let config = Config {
        commands,
        emitters,
        ..Config::default()
    };
    let (mut output, mut handle) = device(config);
    let signal = handle.add_sound(vec![8192].into(), 1).unwrap();
    let silent = handle.add_sound(vec![0].into(), 1).unwrap();
    let emitter = handle
        .start_emitter(signal, VoiceSettings::default())
        .unwrap();
    handle.update();
    render(&output, 2);
    let before = output.tap().unwrap();
    assert_eq!(before.samples.last(), Some(&0.25));
    let play = Play {
        tick: Some(44),
        ..Play::new(silent, 99)
    };
    let pending: Vec<_> = (0..commands).map(|_| handle.play(play)).collect();
    handle.set_emitter(emitter, SETTINGS);
    handle.update();
    handle.set_volumes(VOLUMES);
    assert_eq!(handle.record().queue_high_water, config.commands);
    log.note(format_args!(
        "{commands} command slots, {emitters} emitter slots: sounding loop, queue full and volume updates deferred: {:?}",
        handle.record()
    ));
    output.suspend().unwrap();
    handle.end_emitter(emitter);
    output.resume().unwrap();
    log.note(format_args!("1 pulling restarted {:?}", output.state()));
    let number = handle.play(play);
    log.note(format_args!("2 silent play submitted {number:?}"));
    handle.update();
    log.note("3 first update returned");
    let mut pulls = 0;
    while output.tap().unwrap().samples.len() / 2 - before.samples.len() / 2
        <= config.ramp_frames as usize
    {
        render(&output, 1);
        pulls += 1;
    }
    render(&output, 1);
    let tap = output.tap().unwrap();
    log.note(format_args!(
        "4 first resumed pull {:?}, {} more pulls",
        tap.pulls[2], pulls
    ));
    assert!(tap.pulls[2..].iter().all(|pull| pull.epoch == 1));
    zeros(&tap.samples[before.samples.len()..]);
    assert_eq!(handle.record().voices, 0);
    assert!(!handle.emitter_voiced(emitter));
    let outcomes = collect(&mut handle);
    assert_eq!(outcomes.len(), commands + 1);
    for expired in pending {
        assert!(outcomes.contains(&outcome(expired, play, 0, Fate::Interrupted)));
    }
    assert!(outcomes.contains(&outcome(number, play, 1, Fate::Started)));
    log.note(format_args!(
        "resumed voice count {}; outcomes {outcomes:?}",
        handle.record().voices
    ));
    log.tap(&format!("deferred-{commands}-{emitters}"), &tap);
}

#[cfg(target_os = "macos")]
fn listener_order(log: &mut Log) {
    use thrum_audio::{Listener, Place};
    let (mut output, mut handle) = device(Config::default());
    let sound = handle.add_sound(vec![8192; 2048].into(), 1).unwrap();
    for (event, case, epoch) in [(1, "initial", 0), (2, "ordinary", 0), (3, "resumed", 1)] {
        if epoch == 1 {
            output.suspend().unwrap();
            output.resume().unwrap();
        }
        handle.set_listener(Listener {
            position: [20.0, 0.0, 0.0],
            ..Listener::default()
        });
        let play = Play {
            tick: Some(13),
            settings: VoiceSettings {
                place: Some(Place {
                    position: [0.0; 3],
                    radius: 2.0,
                }),
                ..VoiceSettings::default()
            },
            ..Play::new(sound, event)
        };
        let number = handle.play(play);
        handle.set_listener(Listener::default());
        let first = output.tap().unwrap().samples.len();
        render(&output, 1);
        let tap = output.tap().unwrap();
        assert!(tap.samples.len() > first);
        zeros(&tap.samples[first..]);
        let outcomes = collect(&mut handle);
        assert_eq!(outcomes, [outcome(number, play, epoch, Fate::OutOfRange)]);
        log.note(format_args!(
            "{case} listener order, silent stereo frames {}: {outcomes:?}",
            (tap.samples.len() - first) / 2
        ));
    }
    log.tap("listener-order", &output.tap().unwrap());
}

#[cfg(target_os = "macos")]
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().unwrap();
    let path = PathBuf::from(args.next().unwrap());
    let mut log = Log::new(&path);
    if mode == "mac-output" {
        output_proofs(&mut log);
    } else {
        let mut lifecycle = Lifecycle::before(&mut log);
        lifecycle.suspend(&mut log);
        std::thread::sleep(Duration::from_millis(100));
        lifecycle.resume(&mut log);
        for (commands, emitters) in [(1, 1), (2, 1), (8, 16)] {
            deferred(&mut log, commands, emitters);
        }
        listener_order(&mut log);
    }
    log.note("PASS");
}

#[cfg(target_os = "ios")]
mod ios {
    use super::*;
    use std::{
        cell::RefCell,
        ffi::{CStr, c_char},
    };
    use thrum_audio::output::OutputError;

    enum Test {
        Lifecycle(Lifecycle),
        Interrupted(AppleOutput, Handle, u64),
    }

    thread_local! {
        static RUN: RefCell<Option<(Log, Test)>> = const { RefCell::new(None) };
    }

    unsafe extern "C" {
        fn probe_interruption(ended: i32);
        fn probe_reset();
        fn probe_media_services_lost();
    }

    fn begin(log: &mut Log) -> Test {
        let (output, handle) = device(Config::default());
        output.arm_pulls(usize::MAX).unwrap();
        wait_for(|| handle.record().frames > 0);
        let mut output = output;
        unsafe { probe_interruption(0) };
        output.service().unwrap();
        assert_eq!(output.state(), (OutputState::Suspended, 1));
        let stopped = handle.record().frames;
        log.note(format_args!(
            "interruption began, stopped at {stopped} frames in epoch 1"
        ));
        Test::Interrupted(output, handle, stopped)
    }

    fn verify_interrupted(log: &mut Log, mut output: AppleOutput, handle: Handle, stopped: u64) {
        output.resume().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(output.state(), (OutputState::Suspended, 1));
        assert_eq!(handle.record().frames, stopped);
        log.note(format_args!(
            "UIKit foreground held {stopped} frames before interruption end"
        ));
        unsafe { probe_interruption(1) };
        output.service().unwrap();
        wait_for(|| handle.record().frames > stopped);
        assert_eq!(output.state(), (OutputState::Running, 1));
        log.note(format_args!(
            "interruption end resumed epoch 1 at {} frames",
            handle.record().frames
        ));

        unsafe { probe_reset() };
        unsafe { probe_interruption(0) };
        output.service().unwrap();
        let reset_frames = handle.record().frames;
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(output.state(), (OutputState::WithoutDevice, 2));
        assert_eq!(handle.record().frames, reset_frames);
        log.note(format_args!(
            "reset then interruption began held {reset_frames} frames in epoch 2"
        ));
        unsafe { probe_interruption(1) };
        output.service().unwrap();
        wait_for(|| handle.record().frames > reset_frames);
        assert_eq!(output.state(), (OutputState::Running, 2));
        log.note(format_args!(
            "interruption end reopened epoch 2 at {} frames",
            handle.record().frames
        ));

        unsafe { probe_interruption(0) };
        output.resume().unwrap();
        assert_eq!(output.state(), (OutputState::Suspended, 3));
        let pending_frames = handle.record().frames;
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(handle.record().frames, pending_frames);
        log.note(format_args!(
            "foreground serviced a pending begin and held {pending_frames} frames in epoch 3"
        ));
        unsafe { probe_interruption(1) };
        output.service().unwrap();
        wait_for(|| handle.record().frames > pending_frames);
        assert_eq!(output.state(), (OutputState::Running, 3));
    }

    fn verify_media_services(log: &mut Log) {
        let (mut output, mut handle) = device(Config {
            ramp_frames: 8,
            ..Config::default()
        });
        let sound = handle.add_sound(vec![8192; 32].into(), 1).unwrap();
        handle
            .start_emitter(sound, VoiceSettings::default())
            .unwrap();
        handle.update();
        render(&output, 1);
        let stopped = handle.record().frames;
        let play = Play {
            tick: Some(73),
            ..Play::new(sound, 91)
        };
        let pending = handle.play(play);
        unsafe { probe_media_services_lost() };
        output.service().unwrap();
        assert_eq!(output.open(), Err(OutputError::Unavailable));
        unsafe { probe_media_services_lost() };
        assert_eq!(output.open(), Err(OutputError::Unavailable));
        output.resume().unwrap();
        assert_eq!(output.state(), (OutputState::WithoutDevice, 1));
        assert!(matches!(output.info(), Err(OutputError::Unavailable)));
        assert_eq!(handle.record().frames, stopped);
        handle.set_volumes(Volumes {
            master: 0.5,
            ..Volumes::default()
        });
        handle.update();
        let absent = handle.play(play);
        let outcomes = collect(&mut handle);
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes.contains(&outcome(pending, play, 0, Fate::Interrupted)));
        assert!(outcomes.contains(&outcome(absent, play, 1, Fate::NothingPulling)));
        log.note(format_args!(
            "media services lost, open returned Unavailable twice, resume deferred at frame {stopped}; {outcomes:?}"
        ));

        unsafe { probe_reset() };
        output.service().unwrap();
        assert_eq!(output.state(), (OutputState::Running, 1));
        render(&output, 1);
        let tap = output.tap().unwrap();
        assert_eq!(tap.pulls[1].epoch, 1);
        assert_eq!(tap.pulls[1].first_frame as u64, stopped);
        let resumed = &tap.samples[tap.pulls[1].first_frame * 2..];
        let expected = (0..resumed.len() / 2)
            .flat_map(|frame| [frame.min(8) as f32 / 64.0; 2])
            .collect::<Vec<_>>();
        assert_bits(resumed, &expected);
        assert_eq!(handle.record().voices, 1);
        log.note("media services reset reopened epoch 1 and restored the loop at current volume");
        log.tap("media-services", &tap);
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn audio_start(path: *const c_char) {
        let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
        let mut log = Log::new(Path::new(path));
        output_proofs(&mut log);
        let lifecycle = Lifecycle::before(&mut log);
        log.note("READY FOR UIKIT BACKGROUND");
        RUN.with(|run| run.replace(Some((log, Test::Lifecycle(lifecycle)))));
    }

    #[unsafe(no_mangle)]
    extern "C" fn audio_background() {
        RUN.with_borrow_mut(|run| {
            if let Some((log, test)) = run {
                match test {
                    Test::Lifecycle(lifecycle) => {
                        lifecycle.suspend(log);
                        log.note("UIKIT DID ENTER BACKGROUND");
                    }
                    Test::Interrupted(output, handle, stopped) => {
                        output.suspend().unwrap();
                        assert_eq!(output.state(), (OutputState::Suspended, 1));
                        assert_eq!(handle.record().frames, *stopped);
                        log.note("UIKIT BACKGROUND DURING INTERRUPTION");
                    }
                }
            }
        });
    }

    #[unsafe(no_mangle)]
    extern "C" fn audio_foreground() {
        RUN.with_borrow_mut(|run| {
            if let Some((mut log, test)) = run.take() {
                match test {
                    Test::Lifecycle(mut lifecycle) => {
                        log.note("UIKIT DID BECOME ACTIVE");
                        lifecycle.resume(&mut log);
                        drop(lifecycle);
                        let interrupted = begin(&mut log);
                        log.note("READY FOR INTERRUPTED UIKIT BACKGROUND");
                        *run = Some((log, interrupted));
                    }
                    Test::Interrupted(output, handle, stopped) => {
                        verify_interrupted(&mut log, output, handle, stopped);
                        verify_media_services(&mut log);
                        log.note("PASS");
                    }
                }
            }
        });
    }
}

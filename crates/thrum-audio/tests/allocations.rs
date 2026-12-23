use thrum_audio::{Config, Listener, Play, VoiceSettings, Volumes, diagnostics::ReferenceRun};
use thrum_test_support::{CountingAllocator, allocations::count};

use crate::support::{audio, config, mono, place};

#[global_allocator]
static ALLOCATOR: WithFrees = WithFrees;

use std::{
    alloc::{GlobalAlloc, Layout},
    cell::Cell,
};

struct WithFrees;

thread_local! {
    static WATCH: Cell<Option<usize>> = const { Cell::new(None) };
    static FREES: Cell<usize> = const { Cell::new(0) };
}

#[expect(
    unsafe_code,
    reason = "the test allocator forwards identical pointers and layouts"
)]
// SAFETY: Allocation and release are forwarded unchanged to the original counting allocator.
unsafe impl GlobalAlloc for WithFrees {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The caller's layout is forwarded.
        unsafe { CountingAllocator.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The caller's layout is forwarded.
        unsafe { CountingAllocator.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note_free(ptr);
        // SAFETY: The caller's pointer, original layout and new size are forwarded.
        unsafe { CountingAllocator.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note_free(ptr);
        // SAFETY: The caller's pointer and layout are forwarded unchanged.
        unsafe { CountingAllocator.dealloc(ptr, layout) }
    }
}

fn note_free(pointer: *mut u8) {
    let _ = WATCH.try_with(|watch| {
        if watch
            .get()
            .is_some_and(|target| target == 0 || target == pointer.addr())
        {
            let _ = FREES.try_with(|frees| frees.set(frees.get() + 1));
        }
    });
}

pub(crate) fn watch_free<T>(pointer: usize, work: impl FnOnce() -> T) -> (T, usize) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            WATCH.with(|watch| watch.set(None));
        }
    }
    assert!(WATCH.with(|watch| watch.replace(Some(pointer))).is_none());
    let reset = Reset;
    FREES.with(|frees| frees.set(0));
    let out = work();
    drop(reset);
    (out, FREES.with(Cell::get))
}

#[test]
fn pulls_over_reference_and_an_interruption_do_not_allocate() {
    let mut script = ReferenceRun::default();
    let config = Config {
        one_shots: 1,
        ..config()
    };
    let (mut handle, mut mix) = audio(config);
    let sound = mono(&mut handle, vec![4096; 1024]);
    let looped = handle
        .start_emitter(sound, VoiceSettings::default())
        .expect("valid emitter");
    handle.update();
    let mut quiet = Play::new(sound, 1);
    quiet.settings.volume = 0.125;
    handle.play(quiet);
    let mut output = [0.0; 256];
    let ((), reference) = count(|| {
        while script.remaining() != 0 {
            let _ = script.pull(&mut output);
        }
    });
    let ((), first_pull) = count(|| mix.pull(&mut output));
    handle.play(Play::new(sound, 2));
    let ((), displaced) = count(|| mix.pull(&mut output));
    handle.play(Play::new(sound, 3));
    let ((), suspended) = count(|| {
        mix.stop_pulling();
        mix.pull(&mut output);
    });
    handle.hold_emitter(looped, true);
    handle.update();
    let ((), resumed) = count(|| {
        mix.start_pulling();
        mix.pull(&mut output);
    });
    handle.end_emitter(looped);
    handle.update();
    let ((), end) = count(|| mix.pull(&mut output));

    for allocations in [reference, first_pull, displaced, suspended, resumed, end] {
        assert_eq!(allocations.count, 0);
        assert_eq!(allocations.bytes, 0);
    }
    assert_eq!(handle.record().displaced, 1);
    assert_eq!(handle.record().interrupted_voices, 1);
}

#[test]
fn handle_frame_calls_do_not_allocate_after_scene_setup() {
    let (mut handle, mut mix) = audio(config());
    let sound = mono(&mut handle, vec![4096; 16]);
    let emitters: Vec<_> = (0..64)
        .map(|_| {
            handle
                .start_emitter(sound, VoiceSettings::default())
                .expect("valid emitter")
        })
        .collect();
    let mut frames = [0.0; 64];
    for _ in 0..4 {
        let ((), frame) = count(|| {
            for emitter in &emitters {
                handle.set_emitter(
                    *emitter,
                    VoiceSettings {
                        volume: 0.25,
                        pitch: 1.07,
                        place: None,
                        ..VoiceSettings::default()
                    },
                );
                handle.move_emitter(*emitter, Some(place(1.0, 1.0, 8.0)));
                handle.hold_emitter(*emitter, true);
                handle.hold_emitter(*emitter, false);
            }
            handle.set_listener(Listener {
                position: [1.0, 0.0, 0.0],
                ..Listener::default()
            });
            handle.set_volumes(Volumes {
                master: 0.75,
                music: 0.5,
                effects: 0.25,
            });
            handle.update();
            handle.play(Play::new(sound, 123));
            handle.read_outcomes(|item| {
                std::hint::black_box(item);
            });
            std::hint::black_box(handle.record());
        });
        assert_eq!(frame.count, 0);
        mix.pull(&mut frames);
    }
}

#[test]
fn layered_pulls_cross_loops_wait_for_bytes_and_end_streams_without_heap_work() {
    use crate::layers::live;
    use thrum_audio::diagnostics::{LAYER_NAMES, layered_fixture};
    let (mut h, mut m) = live();
    let product = layered_fixture(2000, Some(93), false, &LAYER_NAMES);
    let old = h.add_music(&product).unwrap();
    let next = h.add_music(&product).unwrap();
    let third = h.begin_music(&product[..product.len() / 2]).unwrap();
    let check = |mix: &mut thrum_audio::Mix, frames| {
        let mut output = [0.0; 256];
        let (((), allocated), freed) = watch_free(0, || {
            count(|| {
                for _ in 0..frames {
                    mix.pull(&mut output);
                }
            })
        });
        assert_eq!((allocated.count, allocated.bytes, freed), (0, 0, 0));
    };
    let control = Box::new(42_u32);
    let pointer = std::ptr::from_ref(&*control).addr();
    assert_eq!(
        watch_free(pointer, || drop(std::hint::black_box(control))).1,
        1
    );
    h.say_music(Some(old), 0.0).unwrap();
    check(&mut m, 4);
    h.say_music(Some(next), 1.0).unwrap();
    check(&mut m, 4);
    h.say_music(Some(third), 1.0).unwrap();
    h.say_music_layers(Some(third), &[1.0, 0.5, 0.25, 0.0], 1.0)
        .unwrap();
    check(&mut m, 4);
    assert_eq!(h.record().music_streams, 3);
    assert!(h.record().music_underrun_frames > 0);
    h.append_music(third, &product[product.len() / 2..])
        .unwrap();
    check(&mut m, 380);
    assert_eq!(h.record().music_streams, 1);
    h.replace_music(third, &layered_fixture(2000, Some(83), true, &LAYER_NAMES))
        .unwrap();
    check(&mut m, 380);
    assert_eq!(h.record().music_streams, 1);
}

#[test]
fn layered_registration_allocates_only_compressed_bytes_and_fixed_storage() {
    use crate::layers::live;
    use thrum_audio::diagnostics::{LAYER_NAMES, layered_fixture};
    let (mut h, _mix) = live();
    let short = layered_fixture(960, Some(32), false, &LAYER_NAMES);
    let long = layered_fixture(5760, Some(32), false, &LAYER_NAMES);
    let (_, short_count) = count(|| h.add_music(&short).unwrap());
    let (_, long_count) = count(|| h.add_music(&long).unwrap());
    assert!(long_count.bytes > short_count.bytes);
    assert!(long_count.bytes - short_count.bytes <= (long.len() - short.len()) as u64);
}

#[test]
fn layered_registration_on_a_full_table_refuses_before_validation_or_allocation() {
    use thrum_audio::{
        Error,
        diagnostics::{LAYER_NAMES, layered_fixture},
    };
    use thrum_audio_format::MusicLayout;

    let config = Config {
        sounds: 1,
        ..config()
    };
    let (mut handle, _) = audio(config);
    let product = layered_fixture(5_760, Some(32), false, &LAYER_NAMES);
    let header = MusicLayout::open(&product).unwrap().header_bytes();
    handle.add_music(&product).unwrap();
    let owned = product.clone().into_boxed_slice();
    let (results, allocations) = count(|| {
        [
            handle.add_music(&product),
            handle.begin_music(&product[..header]),
            handle.add_music(&[]),
            handle.begin_music(&[]),
            handle.add_music_owned(owned),
            handle.add_music_owned(Box::default()),
        ]
    });
    for result in results {
        assert!(matches!(result, Err(Error::MusicTableFull)));
    }
    assert_eq!(allocations.count, 0);
    assert_eq!(allocations.bytes, 0);
}

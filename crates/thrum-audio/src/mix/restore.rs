use super::{EmitterVoice, voice::Voice};

#[derive(Clone, Copy, Default)]
struct Entry {
    identity: u64,
    // The lower half of the index range denotes an existing voice.
    index: usize,
}

pub(super) struct Restore {
    entries: Vec<Entry>,
    scratch: Vec<Entry>,
    destination: Box<[usize]>,
}

impl Restore {
    pub(super) fn new(slots: usize) -> Self {
        Self {
            entries: Vec::with_capacity(slots * 2),
            scratch: vec![Entry::default(); slots * 2],
            destination: vec![slots; slots].into(),
        }
    }

    pub(super) fn reorder(
        &mut self,
        voices: &mut [Option<Voice>],
        requested: &[Option<EmitterVoice>],
    ) {
        let slots = voices.len();
        self.entries.clear();
        for (index, (voice, emitter)) in voices.iter().zip(requested).enumerate() {
            let old = voice.as_ref().and_then(|voice| voice.emitter);
            let new = emitter.as_ref().map(|emitter| emitter.identity);
            if old == new {
                continue;
            }
            if let Some(identity) = old {
                self.entries.push(Entry { identity, index });
            }
            if let Some(identity) = new {
                self.entries.push(Entry {
                    identity,
                    index: index + slots,
                });
            }
        }
        if self.entries.is_empty() {
            return;
        }
        let scratch = &mut self.scratch[..self.entries.len()];
        // Fixed-width radix passes bound matching work independently of the identities'
        // values or the size of the emitter pool.
        for shift in (0..64).step_by(16) {
            partition(&self.entries, scratch, shift);
            partition(scratch, &mut self.entries, shift + 8);
        }
        self.destination.fill(slots);
        for group in self.entries.chunk_by(|a, b| a.identity == b.identity) {
            // Backpressure can leave a reassignment only partly applied. Match at most
            // one retained slot per identity and discard any stale copy during restore.
            if let Some(old) = group.iter().find(|entry| entry.index < slots)
                && let Some(new) = group.iter().find(|entry| entry.index >= slots)
            {
                self.destination[old.index] = new.index - slots;
            }
        }
        for index in 0..slots {
            // Every swap puts one matched voice in its unique final slot.
            loop {
                let next = self.destination[index];
                if next == slots || next == index {
                    break;
                }
                voices.swap(index, next);
                self.destination.swap(index, next);
            }
        }
    }
}

fn partition(source: &[Entry], target: &mut [Entry], shift: u32) {
    let digit = |entry: Entry| usize::from((entry.identity >> shift).to_le_bytes()[0]);
    let mut offsets = [0; 256];
    for &entry in source {
        offsets[digit(entry)] += 1;
    }
    let mut start = 0;
    for offset in &mut offsets {
        start += std::mem::replace(offset, start);
    }
    for &entry in source {
        let at = &mut offsets[digit(entry)];
        target[*at] = entry;
        *at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Handle, Listener, Mix, VoiceSettings};

    #[test]
    fn reorder_moves_one_voice_when_a_partial_reassignment_left_two_copies() {
        let (mut handle, _) = Handle::new(Config::default()).expect("valid audio connection");
        let sound = handle.add_sound(vec![2048].into(), 1).expect("valid sound");
        let make_voice = |identity| {
            Mix::new_emitter(
                identity,
                sound,
                handle.diagnostic_samples(sound),
                VoiceSettings::default(),
                Listener::default(),
                crate::SpatialMode::Stereo,
                None,
            )
        };
        let mut voices = [Some(make_voice(1)), Some(make_voice(1)), None];
        let requested = [
            None,
            None,
            Some(EmitterVoice {
                path: crate::rooms::Path::Dry,
                identity: 1,
                sound,
                settings: VoiceSettings::default(),
                held: false,
                start_phase: None,
                samples: handle.diagnostic_samples(sound),
            }),
        ];
        Restore::new(3).reorder(&mut voices, &requested);
        assert!(voices[0].is_none());
        assert_eq!(voices[1].as_ref().and_then(|voice| voice.emitter), Some(1));
        assert_eq!(voices[2].as_ref().and_then(|voice| voice.emitter), Some(1));
    }
}

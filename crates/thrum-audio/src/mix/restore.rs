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
        // values or the size of the emitter pool. Existing entries precede new ones in ties
        // only when their old slot was encountered first, so check the index tag.
        for shift in (0..64).step_by(16) {
            partition(&self.entries, scratch, shift);
            partition(scratch, &mut self.entries, shift + 8);
        }
        self.destination.fill(slots);
        for [a, b] in self.entries.array_windows() {
            if a.identity == b.identity {
                let (old, new) = if a.index < slots { (a, b) } else { (b, a) };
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

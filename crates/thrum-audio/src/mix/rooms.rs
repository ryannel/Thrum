//! One mono delay per emitter slot, one stereo reflection line for the effects bus.
use crate::{Config, rooms::Path};

const TAPS: [(usize, f32); 4] = [(480, 0.25), (1056, 0.125), (1728, 0.0625), (2496, 0.03125)];
const TAIL: usize = TAPS[3].0;

pub(super) struct Rooms {
    slots: Box<[History]>,
    reflections: Box<[[f32; 2]]>,
    cursor: usize,
    send: [f32; 2],
    level: f32,
}

impl Rooms {
    pub(super) fn new(config: Config) -> Option<Self> {
        let room = config.rooms?;
        Some(Self {
            slots: (0..config.emitters)
                .map(|_| History {
                    line: vec![0.; room.delay_frames as usize + 2].into(),
                    cursor: 0,
                    valid: 0,
                    current: Path::Dry,
                    next: Path::Dry,
                    latest: Path::Dry,
                    elapsed: 0,
                })
                .collect(),
            reflections: vec![[0.; 2]; TAIL].into(),
            cursor: 0,
            send: [0.; 2],
            level: room.send,
        })
    }

    pub(super) fn set(&mut self, slot: usize, path: Path, fresh: bool) {
        let h = &mut self.slots[slot];
        h.latest = path;
        if fresh {
            h.reset();
        }
    }

    pub(super) fn clear(&mut self) {
        for h in &mut self.slots {
            h.reset();
        }
        self.reflections.fill([0.; 2]);
        self.send = [0.; 2];
    }

    pub(super) fn process(
        &mut self,
        slot: usize,
        mono: f32,
        gains: [f32; 2],
        envelope: f32,
        ramp: u32,
    ) -> f32 {
        let (sample, send) = self.slots[slot].advance(mono, ramp);
        for (sum, gain) in self.send.iter_mut().zip(gains) {
            *sum += send * gain * envelope;
        }
        sample
    }

    pub(super) fn reflect(&mut self, effects: &mut [f32; 2]) {
        for (lag, weight) in TAPS {
            let frame = self.reflections[(self.cursor + TAIL - lag) % TAIL];
            for (out, sample) in effects.iter_mut().zip(frame) {
                *out += sample * weight;
            }
        }
        self.reflections[self.cursor] = self.send.map(|s| s * self.level);
        self.send = [0.; 2];
        self.cursor = (self.cursor + 1) % TAIL;
    }
}

struct History {
    line: Box<[f32]>,
    cursor: usize,
    valid: usize,
    current: Path,
    next: Path,
    latest: Path,
    elapsed: u32,
}

impl History {
    fn reset(&mut self) {
        // Logical clear avoids touching the entire line on slot reuse.
        self.valid = 0;
        self.current = self.latest;
        self.next = self.latest;
        self.elapsed = 0;
    }

    fn read(&self, lag: usize) -> f32 {
        if lag >= self.valid {
            return 0.;
        }
        self.line[(self.cursor + self.line.len() - lag) % self.line.len()]
    }

    fn output(&self, path: Path) -> (f32, f32) {
        let (delay, gain, b) = match path {
            Path::Dry => return (self.read(0), 0.),
            Path::Direct => return (self.read(0), self.read(0)),
            Path::Opening(frames) => (frames as usize, 0.65, 0.2),
            Path::Wall => (0, 0.22, 0.46),
        };
        let filtered = gain * ((1. - b) * self.read(delay) + b * self.read(delay + 1));
        (filtered, filtered)
    }

    fn advance(&mut self, mono: f32, ramp: u32) -> (f32, f32) {
        self.cursor = (self.cursor + 1) % self.line.len();
        self.line[self.cursor] = mono;
        self.valid = (self.valid + 1).min(self.line.len());
        if self.elapsed == 0 {
            self.next = self.latest;
        }
        let (a, send_a) = self.output(self.current);
        if self.current == self.next {
            return (a, send_a);
        }
        let (b, send_b) = self.output(self.next);
        self.elapsed += 1;
        let t = self.elapsed as f32 / ramp as f32;
        if self.elapsed == ramp {
            self.current = self.next;
            self.elapsed = 0;
            return (b, send_b);
        }
        (a + (b - a) * t, send_a + (send_b - send_a) * t)
    }
}

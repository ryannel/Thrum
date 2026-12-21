//! Bounded per-emitter short-HRTF headphone filter history.
use crate::{
    Config,
    spatial::{
        EarTaps, HEADPHONE_HISTORY_FRAMES, HEADPHONE_TAPS_PER_EAR, HeadphoneResponse,
        HeadphoneSupport,
    },
};

pub(super) struct Headphones {
    slots: Box<[History]>,
}

impl Headphones {
    pub(super) fn new(config: Config) -> Option<Self> {
        let spatial = config.spatial?;
        if !matches!(spatial.headphones, HeadphoneSupport::Available) {
            return None;
        }
        Some(Self {
            slots: (0..config.emitters).map(|_| History::default()).collect(),
        })
    }

    pub(super) fn set(&mut self, slot: usize, response: HeadphoneResponse, fresh: bool) {
        let history = &mut self.slots[slot];
        history.latest = response;
        if fresh {
            history.reset();
        }
    }

    pub(super) fn clear(&mut self) {
        for history in &mut self.slots {
            history.reset();
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        size_of_val(&*self.slots)
    }

    pub(super) fn process(
        &mut self,
        slot: usize,
        mono: f32,
        dist_gain: f32,
        envelope: f32,
        ramp: u32,
    ) -> [f32; 2] {
        let stereo = self.slots[slot].advance(mono, ramp);
        let scale = dist_gain * envelope;
        [stereo[0] * scale, stereo[1] * scale]
    }
}

struct History {
    line: [f32; HEADPHONE_HISTORY_FRAMES],
    cursor: usize,
    valid: usize,
    current: HeadphoneResponse,
    next: HeadphoneResponse,
    latest: HeadphoneResponse,
    elapsed: u32,
}

impl Default for History {
    fn default() -> Self {
        let response = HeadphoneResponse::default();
        Self {
            line: [0.0; HEADPHONE_HISTORY_FRAMES],
            cursor: 0,
            valid: 0,
            current: response,
            next: response,
            latest: response,
            elapsed: 0,
        }
    }
}

impl History {
    fn reset(&mut self) {
        self.valid = 0;
        self.current = self.latest;
        self.next = self.latest;
        self.elapsed = 0;
    }

    fn read(&self, lag: usize) -> f32 {
        if lag >= self.valid {
            return 0.0;
        }
        self.line[(self.cursor + HEADPHONE_HISTORY_FRAMES - lag) & (HEADPHONE_HISTORY_FRAMES - 1)]
    }

    fn eval_ear(&self, ear: EarTaps) -> f32 {
        let mut sum = 0.0;
        for i in 0..HEADPHONE_TAPS_PER_EAR {
            sum += self.read(ear.lags[i]) * ear.weights[i];
        }
        sum
    }

    fn eval(&self, response: HeadphoneResponse) -> [f32; 2] {
        [self.eval_ear(response.left), self.eval_ear(response.right)]
    }

    fn advance(&mut self, mono: f32, ramp: u32) -> [f32; 2] {
        self.cursor = (self.cursor + 1) & (HEADPHONE_HISTORY_FRAMES - 1);
        self.line[self.cursor] = mono;
        self.valid = (self.valid + 1).min(HEADPHONE_HISTORY_FRAMES);
        if self.elapsed == 0 {
            self.next = self.latest;
        }
        let a = self.eval(self.current);
        if self.current == self.next {
            return a;
        }
        let b = self.eval(self.next);
        self.elapsed += 1;
        let t = self.elapsed as f32 / ramp as f32;
        if self.elapsed == ramp {
            self.current = self.next;
            self.elapsed = 0;
            return b;
        }
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
}

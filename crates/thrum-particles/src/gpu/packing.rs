//! Bounded upload of new birth records. The GPU's chronological window is
//! selected at encode time. A discarded command buffer never moves its tail.
use crate::{History, Record, birth::birth_key};
use bytemuck::{Pod, Zeroable};
use thrum_render::contribution::EffectTime;

fn halves(value: u64) -> [u32; 2] {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    [
        u32::from_le_bytes([a, b, c, d]),
        u32::from_le_bytes([e, f, g, h]),
    ]
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct Clock {
    tick: [u32; 2],
    dt: f32,
    phase: f32,
}
impl From<EffectTime> for Clock {
    fn from(time: EffectTime) -> Self {
        Self {
            tick: halves(time.tick),
            dt: time.tick_duration.as_secs_f32(),
            phase: if time.capture {
                1.0
            } else {
                time.display_phase
            },
        }
    }
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct Batch {
    origin: [f32; 3],
    level: f32,
    spread: [f32; 3],
    key: u32,
    velocity: [f32; 3],
    count: u32,
    variation: [f32; 3],
    slot: u32,
    wind: [f32; 2],
    tick: [u32; 2],
}

impl Batch {
    fn new(record: &Record, slot: u32) -> Self {
        let b = record.birth;
        Self {
            origin: b.position.to_array(),
            level: b.level.unwrap_or(f32::MIN),
            spread: b.position_spread.to_array(),
            key: birth_key(b.cause, record.tick),
            velocity: b.velocity.to_array(),
            count: b.count,
            variation: b.velocity_spread.to_array(),
            slot,
            wind: record.wind.to_array(),
            tick: halves(record.tick),
        }
    }
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct KindData {
    // Record pool base, circular first, record count, circular capacity.
    records: [u32; 4],
    // First particle slot, output base in draw order, quality, reserved.
    output: [u32; 4],
    forces: [f32; 4],
    rates: [f32; 4],
    curve: [f32; 4],
    shape: [f32; 4],
}

struct Span {
    from: u32,
    to: u32,
    count: u32,
}

/// The conservative capacity covers two adjacent display endpoints.
pub(super) fn capacity(history: &History) -> u32 {
    history.rings.iter().map(|r| 2 * r.kind.capacity).sum()
}

pub(super) struct Upload {
    batches: Vec<Batch>,
    kinds: Vec<KindData>,
    spans: Vec<Span>,
    pub(super) groups: u32,
    pub(super) instances: u32,
}

impl Upload {
    pub(super) fn new(history: &History) -> Self {
        Self {
            batches: Vec::with_capacity(capacity(history) as usize),
            kinds: Vec::with_capacity(history.rings.len()),
            spans: Vec::with_capacity(history.rings.len() * 2),
            groups: 0,
            instances: 0,
        }
    }

    pub(super) fn pack(&mut self, history: &History, fresh: bool, percent: u32) {
        self.groups = 0;
        self.instances = 0;
        self.spans.clear();
        self.batches.clear();
        self.kinds.clear();
        if percent == 0 {
            return;
        }
        let mut pool = 0;
        for ring in &history.rings {
            let k = ring.kind;
            let a = k.appearance;
            let bound = 2 * k.capacity;
            let [first, num, start, particles] = ring.range();
            self.kinds.push(KindData {
                records: [pool, first, num, bound],
                output: [start, self.instances, percent, 0],
                forces: [
                    k.drag.centre,
                    k.drag.radius,
                    k.gravity.centre,
                    k.gravity.radius,
                ],
                rates: [
                    k.wind.centre,
                    k.wind.radius,
                    k.lifetime.centre,
                    k.lifetime.radius,
                ],
                curve: [a.radius[0], a.radius[1], a.opacity[0], a.opacity[1]],
                shape: [a.softness, a.stretch, a.forward, a.radius_spread],
            });
            self.groups += num;
            self.instances += particles;
            if num != 0 {
                let (begin, mut slot, new) = ring.uploads(fresh);
                let from = u32::try_from(self.batches.len()).expect("bounded batch count");
                for batch in new {
                    self.batches.push(Batch::new(batch, slot));
                    slot = (slot + batch.birth.count) % bound;
                }
                let count = u32::try_from(self.batches.len()).expect("bounded batch count") - from;
                let first_span = count.min(bound - begin);
                if first_span > 0 {
                    self.spans.push(Span {
                        from,
                        to: pool + begin,
                        count: first_span,
                    });
                }
                if count > first_span {
                    self.spans.push(Span {
                        from: from + first_span,
                        to: pool,
                        count: count - first_span,
                    });
                }
            }
            pool += bound;
        }
    }

    pub(super) fn write(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        staging: &wgpu::Buffer,
        records: &wgpu::Buffer,
        kinds: &wgpu::Buffer,
    ) {
        queue.write_buffer(kinds, 0, bytemuck::cast_slice(&self.kinds));
        if self.batches.is_empty() {
            return;
        }
        queue.write_buffer(staging, 0, bytemuck::cast_slice(&self.batches));
        let stride = size_of::<Batch>() as u64;
        for span in &self.spans {
            encoder.copy_buffer_to_buffer(
                staging,
                u64::from(span.from) * stride,
                records,
                u64::from(span.to) * stride,
                u64::from(span.count) * stride,
            );
        }
    }
}

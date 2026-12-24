//! Marks: lines and dots that the caller gives a colour each.

use bytemuck::cast_slice;

use crate::batch::{LineInstance, Payload, rgba, widths};

/// A line or a dot in the world. It has a dark casing, so that it reads on any ground, and it shows
/// through what stands in front of it, but fainter.
///
/// Colours are linear RGB with straight alpha, as they should look on screen after exposure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverlayMark {
    /// A straight line between two points.
    Line {
        /// Where it starts and ends, in world metres.
        ends: [[f32; 3]; 2],
        /// Its colour.
        colour: [f32; 4],
        /// Half its width with its casing, in pixels.
        half_px: f32,
    },
    /// A disc that faces the camera.
    Dot {
        /// Its middle, in world metres.
        at: [f32; 3],
        /// Its colour.
        colour: [f32; 4],
        /// Its radius with its casing, in pixels.
        half_px: f32,
    },
}

/// The lines, then the dots, which cover their ends. One with a point that is no number is left out.
pub(crate) fn marks(marks: &[OverlayMark]) -> Payload {
    let mut lines = Vec::with_capacity(marks.len());
    let mut dots = Vec::new();
    for &mark in marks {
        let (list, [a, b], colour, half_px) = match mark {
            OverlayMark::Line {
                ends,
                colour,
                half_px,
            } => (&mut lines, ends, colour, half_px),
            OverlayMark::Dot {
                at,
                colour,
                half_px,
            } => (&mut dots, [at; 2], colour, half_px),
        };
        if a.iter().chain(&b).all(|value| value.is_finite()) {
            list.push(LineInstance {
                a,
                colour: rgba(colour),
                b,
                widths: widths(half_px, 0.0),
            });
        }
    }
    let count = |list: &Vec<LineInstance>| u32::try_from(list.len()).unwrap_or(u32::MAX);
    let counts = [count(&lines), count(&dots), 0, 0];
    lines.append(&mut dots);
    Payload {
        bytes: cast_slice(&lines).to_vec(),
        counts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_come_before_the_dots_that_cover_their_ends() {
        let colour = [1.0, 0.0, 0.0, 1.0];
        let dot = |x: f32| OverlayMark::Dot {
            at: [x, 1.0, 2.0],
            colour,
            half_px: 5.0,
        };
        let line = OverlayMark::Line {
            ends: [[0.0; 3], [0.0, 3.0, 0.0]],
            colour: [0.0, 0.0, 1.0, 0.5],
            half_px: 1.5,
        };
        let payload = marks(&[dot(1.0), line, dot(f32::NAN), dot(4.0)]);
        assert_eq!(payload.counts, [1, 2, 0, 0]);
        let instances: &[LineInstance] = cast_slice(&payload.bytes);
        assert_eq!(instances[0].b, [0.0, 3.0, 0.0]);
        assert_eq!(instances[0].colour, 0x80ff_0000);
        assert_eq!(instances[0].widths, 24);
        assert_eq!([instances[1].a[0], instances[2].a[0]], [1.0, 4.0]);
    }
}

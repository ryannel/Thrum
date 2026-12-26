use std::ops::Mul;

use thrum_core::profile::{Vector, rotate_horizontal};

use crate::{Angle, Data, Num, Vec3, vec2, vec3};

use crate::data::{DataReader, DataWriter, InvalidData, schema_id};

use super::Rot3;

/// Pure yaw keeps exact quarter turns and avoids normalization on the
/// common path. Composed tilts store a unit quaternion, including roll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Orientation {
    Yaw(Angle),
    Tilt(Quaternion),
}

#[derive(Data, Copy)]
pub(super) struct Quaternion {
    vector: Vec3,
    real: Num,
}

// A finite yaw is the original one-word encoding, including when nested in a
// component or a save. The reserved nonfinite word cannot be a legitimate yaw.
const TILT: u32 = 0x7fc0_0000;

impl Data for Rot3 {
    const SCHEMA: &'static str = "thrum::transform::Rot3(Angle)";
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[Angle::SCHEMA_ID]);
    const MAX_ENCODED_BYTES: usize = 4 + Quaternion::MAX_ENCODED_BYTES;

    fn same_encoding(&self, other: &Self) -> bool {
        match (self.0, other.0) {
            (Orientation::Yaw(a), Orientation::Yaw(b)) => a.same_encoding(&b),
            (Orientation::Tilt(a), Orientation::Tilt(b)) => a.same_encoding(&b),
            _ => false,
        }
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        if writer.who.is_some() {
            return;
        }
        match self.0 {
            Orientation::Yaw(angle) => angle.write(writer),
            Orientation::Tilt(quaternion) => {
                TILT.write(writer);
                quaternion.write(writer);
            }
        }
    }

    /// The turn, tip and lean in degrees, as a person or an agent reads an orientation.
    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        let at = |point: Vec3| glam::Vec3::from_array(self.rotate(point).f32());
        let axes = glam::Mat3::from_cols(at(vec3(1, 0, 0)), at(vec3(0, 1, 0)), at(vec3(0, 0, 1)));
        let (turn, tip, lean) = axes.to_euler(glam::EulerRot::YXZ);
        let degrees = |angle: f32| (angle.to_degrees() * 100.0).round() / 100.0;
        serde_json::json!({
            "turn": degrees(turn), "tip": degrees(tip), "lean": degrees(lean),
        })
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        let refused =
            || crate::Error::invalid("Rot3", "expected `turn`, `tip` and `lean` in degrees");
        let fields = value.as_object().ok_or_else(refused)?;
        if fields.is_empty()
            || fields
                .keys()
                .any(|key| !["turn", "tip", "lean"].contains(&key.as_str()))
        {
            return Err(refused());
        }
        let angle = |name: &str| match fields.get(name) {
            None => Ok(0.0),
            Some(value) => crate::dev::scalar::<f32>(&[], value).map(f32::to_radians),
        };
        Ok(Self::turned([
            angle("tip")?,
            angle("turn")?,
            angle("lean")?,
        ]))
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let word = u32::read(reader)?;
        if word == TILT {
            let quaternion = Quaternion::read(reader)?;
            let norm = quaternion.vector.length_squared() + quaternion.real * quaternion.real;
            if (norm - Num::ONE).abs() > 0.000_01 {
                return Err(InvalidData);
            }
            return Ok(Self(Orientation::Tilt(quaternion)));
        }
        if !f32::from_bits(word).is_finite() {
            return Err(InvalidData);
        }
        let angle = Angle::from_input_bits(word);
        if angle.input_bits() != word {
            return Err(InvalidData);
        }
        Ok(Self::about_y(angle))
    }
}

impl Default for Rot3 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Rot3 {
    /// The rotation that leaves a vector where it is.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::IDENTITY, Rot3::about_y(Angle::ZERO));
    /// ```
    pub const IDENTITY: Self = Self::about_y(Angle::ZERO);

    /// Turn by an angle about the upward axis.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let rotation = Rot3::about_y(Angle::degrees(90));
    /// assert_eq!(rotation.forward(), vec3(-1, 0, 0));
    /// ```
    pub const fn about_y(angle: Angle) -> Self {
        Self(Orientation::Yaw(angle))
    }

    /// Turn by an angle about any axis, counter-clockwise as the axis points at the eye. Only the
    /// axis's direction counts, and a zero axis turns nothing.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let tipped = Rot3::about(Vec3::X, Angle::degrees(90));
    /// assert!(tipped.rotate(-Vec3::Z).distance(Vec3::UP) < 0.00001);
    /// let angle = Angle::degrees(30);
    /// assert_eq!(Rot3::about(Vec3::UP, angle), Rot3::about_y(angle));
    /// ```
    pub fn about(axis: Vec3, angle: Angle) -> Self {
        // An upright axis keeps the exact turns of a plain yaw.
        if axis.x == Num::ZERO && axis.z == Num::ZERO {
            return match axis.y.sign() {
                up if up == Num::ONE => Self::about_y(angle),
                level if level == Num::ZERO => Self::IDENTITY,
                _ => Self::about_y(angle.inverse()),
            };
        }
        let half = Angle::turns(angle.signed_turns() * 0.5).direction();
        Self(Orientation::Tilt(
            Quaternion {
                vector: axis.normalized_or_zero() * half.y,
                real: half.x,
            }
            .normalized(),
        ))
    }

    /// Face the given direction, with no roll. A zero direction faces forward.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::facing(vec3(0, 0, -1)), Rot3::IDENTITY);
    /// assert!(Rot3::facing(vec3(0, 1, -1)).forward().y > 0.7);
    /// ```
    pub fn facing(direction: Vec3) -> Self {
        let heading = Angle::of(vec2(-direction.z, -direction.x));
        if direction.y == Num::ZERO {
            return Self::about_y(heading);
        }
        let run = vec2(direction.x, direction.z).length();
        let pitch = Angle::of(vec2(run, direction.y));
        Self::tilted(heading, pitch)
    }

    /// Turn by a yaw about the upward axis and lift the front by a pitch, with no roll.
    pub(crate) fn yaw_pitch(yaw: Angle, pitch: Angle) -> Self {
        if pitch == Angle::ZERO {
            Self::about_y(yaw)
        } else {
            Self::tilted(yaw, pitch)
        }
    }

    fn tilted(yaw: Angle, pitch: Angle) -> Self {
        let half = Angle::turns(pitch.signed_turns() * 0.5).direction();
        let pitch = Quaternion {
            vector: vec3(half.y, 0, 0),
            real: half.x,
        };
        Self(Orientation::Tilt(
            Self::about_y(yaw).quaternion().compose(pitch),
        ))
    }

    /// The rotation that turns by the angles in radians about the sideways, upward and front to
    /// back axes: the turn first, then the tip, then the lean, each about the turned axes.
    pub(crate) fn turned([tip, turn, lean]: [f32; 3]) -> Self {
        let angle = |radians: f32| Angle::turns(radians / std::f32::consts::TAU);
        let yaw = Self::about_y(angle(turn));
        if tip == 0.0 && lean == 0.0 {
            return yaw;
        }
        let about = |radians: f32, axis: Vec3| {
            let half = angle(radians * 0.5).direction();
            Quaternion {
                vector: axis * half.y,
                real: half.x,
            }
        };
        Self(Orientation::Tilt(
            yaw.quaternion()
                .compose(about(tip, vec3(1, 0, 0)))
                .compose(about(lean, vec3(0, 0, 1))),
        ))
    }

    /// The rotation as a quaternion: its vector and its real part.
    pub(crate) fn to_quaternion(self) -> (Vec3, Num) {
        let quaternion = self.quaternion();
        (quaternion.vector, quaternion.real)
    }

    /// The rotation of a quaternion of unit length.
    pub(crate) const fn from_quaternion(vector: Vec3, real: Num) -> Self {
        Self(Orientation::Tilt(Quaternion { vector, real }))
    }

    /// The orientation's horizontal heading.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::IDENTITY.heading(), Angle::ZERO);
    /// ```
    pub fn heading(self) -> Angle {
        match self.0 {
            Orientation::Yaw(angle) => angle,
            Orientation::Tilt(_) => {
                let forward = self.forward();
                Angle::of(vec2(-forward.z, -forward.x))
            }
        }
    }

    /// The direction of the rotated forward vector.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::IDENTITY.forward(), vec3(0, 0, -1));
    /// ```
    pub fn forward(self) -> Vec3 {
        self.rotate(vec3(0, 0, -1))
    }

    /// Rotate a three-dimensional vector.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::about_y(Angle::degrees(90)).rotate(vec3(0, 0, -2)), vec3(-2, 0, 0));
    /// ```
    pub fn rotate(self, point: Vec3) -> Vec3 {
        match self.0 {
            Orientation::Yaw(turn) => {
                let rotated = rotate_horizontal(
                    turn.0.0,
                    Vector {
                        x: point.x.0,
                        y: point.z.0,
                    },
                );
                vec3(Num(rotated.x), point.y, Num(rotated.y))
            }
            Orientation::Tilt(quaternion) => {
                let double = quaternion.vector.cross(point) * 2;
                point + double * quaternion.real + quaternion.vector.cross(double)
            }
        }
    }

    /// Interpolate toward another orientation along the shorter arc.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let a = Rot3::about_y(Angle::degrees(350));
    /// let b = Rot3::about_y(Angle::degrees(10));
    /// assert!(a.interpolate(b, 0.5).forward().distance(vec3(0, 0, -1)) < 0.00001);
    /// ```
    #[must_use]
    pub fn interpolate(self, to: Self, fraction: impl Into<Num>) -> Self {
        let fraction = fraction.into();
        if fraction <= Num::ZERO {
            return self;
        }
        if fraction >= Num::ONE {
            return to;
        }
        if let (Orientation::Yaw(from), Orientation::Yaw(to)) = (self.0, to.0) {
            return Self::about_y(Angle::turns(from.0 + (to - from).signed_turns() * fraction));
        }
        let a = self.quaternion();
        let mut b = to.quaternion();
        if a.vector.dot(b.vector) + a.real * b.real < Num::ZERO {
            b.vector *= -1;
            b.real = -b.real;
        }
        Self(Orientation::Tilt(
            Quaternion {
                vector: a.vector.lerp(b.vector, fraction),
                real: a.real + (b.real - a.real) * fraction,
            }
            .normalized(),
        ))
    }

    /// The rotated right, up and back axes. A plain turn takes one sine and cosine for all three.
    pub(crate) fn axes(self) -> [Vec3; 3] {
        let back = self.rotate(vec3(0, 0, 1));
        match self.0 {
            Orientation::Yaw(_) => [vec3(back.z, 0, -back.x), Vec3::UP, back],
            Orientation::Tilt(_) => [self.rotate(vec3(1, 0, 0)), self.rotate(vec3(0, 1, 0)), back],
        }
    }

    pub(crate) fn inverse(self) -> Self {
        match self.0 {
            Orientation::Yaw(angle) => Self::about_y(angle.inverse()),
            Orientation::Tilt(q) => Self(Orientation::Tilt(Quaternion {
                vector: q.vector * -1,
                real: q.real,
            })),
        }
    }

    fn quaternion(self) -> Quaternion {
        match self.0 {
            Orientation::Yaw(angle) => {
                let half = Angle::turns(angle.signed_turns() * 0.5).direction();
                Quaternion {
                    vector: vec3(0, half.y, 0),
                    real: half.x,
                }
            }
            Orientation::Tilt(q) => q,
        }
    }
}

impl Mul for Rot3 {
    type Output = Self;

    fn mul(self, local: Self) -> Self {
        if let (Orientation::Yaw(parent), Orientation::Yaw(local)) = (self.0, local.0) {
            return Self::about_y(parent.plus(local));
        }
        Self(Orientation::Tilt(
            self.quaternion().compose(local.quaternion()),
        ))
    }
}

impl Quaternion {
    fn compose(self, local: Self) -> Self {
        Self {
            vector: local.vector * self.real
                + self.vector * local.real
                + self.vector.cross(local.vector),
            real: self.real * local.real - self.vector.dot(local.vector),
        }
        .normalized()
    }

    fn normalized(self) -> Self {
        let length = (self.vector.length_squared() + self.real * self.real).sqrt();
        Self {
            vector: self.vector / length,
            real: self.real / length,
        }
    }
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::{StateBytes, StateReader};

    use super::*;

    fn encode(data: &impl Data) -> Vec<u8> {
        let mut bytes = StateBytes::new(Rot3::MAX_ENCODED_BYTES);
        bytes.record(|digest| data.write(&mut DataWriter::new(digest)));
        bytes.into_bytes().unwrap()
    }

    #[test]
    fn the_axes_are_the_turned_axes() {
        let turn = Rot3::about_y(Angle::degrees(37));
        for rotation in [turn, turn * Rot3::turned([0.4, 0.0, -0.9])] {
            let axes = [vec3(1, 0, 0), Vec3::UP, vec3(0, 0, 1)].map(|axis| rotation.rotate(axis));
            for (axis, turned) in rotation.axes().into_iter().zip(axes) {
                assert!(
                    axis.distance(turned) < crate::num(0.0001),
                    "{axis:?}, not {turned:?}"
                );
            }
        }
    }

    #[cfg(feature = "dev")]
    #[test]
    fn a_rotation_reads_in_degrees_and_takes_them_back() {
        let quarter = Rot3::about_y(Angle::degrees(90));
        let read = quarter.dev_read();
        assert_eq!(read["turn"], 90.0);
        assert_eq!(read["tip"].as_f64().map(f64::abs), Some(0.0));
        assert_eq!(Rot3::dev_decode(&read).unwrap(), quarter);
        let tipped = serde_json::json!({"turn": 30.0, "tip": -20.0, "lean": 10.0});
        assert_eq!(Rot3::dev_decode(&tipped).unwrap().dev_read(), tipped);
        assert!(Rot3::dev_decode(&serde_json::json!({"spin": 1.0})).is_err());
    }

    #[test]
    fn rotation_keeps_the_legacy_yaw_bytes_and_round_trips_tilt_exactly() {
        let yaw = Angle::degrees(73);
        assert_eq!(encode(&Rot3::about_y(yaw)), encode(&yaw));
        let tilted = Rot3::facing(vec3(-2, 1, -3));
        let bytes = encode(&tilted);
        let mut input = StateReader::new(&bytes, bytes.len()).unwrap();
        let recovered = Rot3::read(&mut DataReader::new(&mut input)).unwrap();
        assert!(input.is_finished());
        assert!(recovered.same_encoding(&tilted));
    }

    #[test]
    fn rotation_refuses_invalid_yaw_and_zero_quaternion() {
        let mut invalid = [0; Rot3::MAX_ENCODED_BYTES];
        invalid[..4].copy_from_slice(&TILT.to_le_bytes());
        let mut input = StateReader::new(&invalid, invalid.len()).unwrap();
        assert!(Rot3::read(&mut DataReader::new(&mut input)).is_err());

        let outside = 2.0_f32.to_bits().to_le_bytes();
        let mut input = StateReader::new(&outside, outside.len()).unwrap();
        assert!(Rot3::read(&mut DataReader::new(&mut input)).is_err());
    }
}

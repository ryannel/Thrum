//! What is kept for a seat only while there is something to keep.
use super::{FIRST_SEATS, SEAT_COUNT};
use crate::{
    Data,
    data::{DataReader, DataWriter, InvalidData},
};

/// A value for each seat that has one.
///
/// It is written as an array of the first four seats. The first of them says too, in a bit that no such array ever
/// had set, whether the further seats follow, which they do while one of them holds a value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seated<T>(pub(crate) [Option<T>; SEAT_COUNT]);

const HELD: u8 = 1;
const FURTHER: u8 = 2;

impl<T> Default for Seated<T> {
    fn default() -> Self {
        Self([const { None }; SEAT_COUNT])
    }
}

impl<T> Seated<T> {
    fn written(&self) -> &[Option<T>] {
        let further = self.0[FIRST_SEATS..].iter().any(Option::is_some);
        &self.0[..if further { SEAT_COUNT } else { FIRST_SEATS }]
    }
}

impl<T: Data> Data for Seated<T> {
    const SCHEMA: &'static str = <[Option<T>; FIRST_SEATS] as Data>::SCHEMA;
    const SCHEMA_ID: u128 = <[Option<T>; FIRST_SEATS] as Data>::SCHEMA_ID;
    const SAVED_ID: u128 = <[Option<T>; FIRST_SEATS] as Data>::SAVED_ID;
    const MAX_ENCODED_BYTES: usize = <[Option<T>; SEAT_COUNT] as Data>::MAX_ENCODED_BYTES;

    fn same_encoding(&self, other: &Self) -> bool {
        self.0.same_encoding(&other.0)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        let written = self.written();
        for (seat, value) in written.iter().enumerate() {
            let further = seat == 0 && written.len() > FIRST_SEATS;
            let held = if value.is_some() { HELD } else { 0 };
            (held | if further { FURTHER } else { 0 }).write(writer);
            if let Some(value) = value {
                value.write(writer);
            }
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let mut result = Self::default();
        let mut written = FIRST_SEATS;
        for (seat, value) in result.0.iter_mut().enumerate() {
            if seat == written {
                break;
            }
            let holds = u8::read(reader)?;
            if holds & FURTHER != 0 && seat == 0 {
                written = SEAT_COUNT;
            } else if holds > HELD {
                return Err(InvalidData);
            }
            if holds & HELD != 0 {
                *value = Some(T::read(reader)?);
            }
        }
        Ok(result)
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        serde_json::Value::Array(self.written().iter().map(Data::dev_read).collect())
    }
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::{StateBytes, StateReader};

    use super::*;

    fn bytes(value: &impl Data) -> Vec<u8> {
        let mut bytes = StateBytes::new(4_096);
        bytes.record(|digest| value.write(&mut DataWriter::new(digest)));
        bytes.into_bytes().expect("room")
    }

    #[test]
    fn four_seats_are_written_as_an_array_of_them_and_further_ones_come_back() {
        let first = [Some(7_u32), None, None, Some(9)];
        let mut seated = Seated::<u32>::default();
        seated.0[..FIRST_SEATS].copy_from_slice(&first);
        assert_eq!(bytes(&seated), bytes(&first));
        for further in [None, Some(4)] {
            seated.0[11] = further;
            for kept in [None, Some(7)] {
                seated.0[0] = kept;
                let image = bytes(&seated);
                let mut reader = StateReader::new(&image, 4_096).expect("in bounds");
                let read = Seated::read(&mut DataReader::new(&mut reader));
                assert_eq!(read.ok().as_ref(), Some(&seated));
                assert!(reader.is_finished());
            }
        }
    }
}

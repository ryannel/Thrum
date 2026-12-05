use thrum_core::profile::{Digest, StateDecode, StateDecodeError, StateEncode, StateReader};

use super::{ResourceSlot, Resources};

impl Resources {
    /// The receiving program registers the same ordered providers when it
    /// starts. Names need not be cloned or resolved from untrusted input.
    pub(crate) fn write_image(&self, digest: &mut Digest<'_>) {
        (self.active().count() as u64).encode(digest);
        for slot in self.active() {
            slot.value.schema().encode(digest);
            slot.local.encode(digest);
            slot.value.encode_value(digest);
        }
    }

    pub(crate) fn read_image(
        layout: &Self,
        reader: &mut StateReader<'_>,
    ) -> Result<Self, StateDecodeError> {
        let count = layout.active().count();
        if u64::decode(reader)? != count as u64 {
            return Err(StateDecodeError::Invalid);
        }
        reader.charge_allocation(
            count
                .checked_mul(size_of::<ResourceSlot>())
                .ok_or(StateDecodeError::Limit)?,
        )?;
        let mut active = Vec::with_capacity(count);
        for slot in layout.active() {
            if u128::decode(reader)? != slot.value.schema() || bool::decode(reader)? != slot.local {
                return Err(StateDecodeError::Invalid);
            }
            active.push(ResourceSlot {
                value: slot.value.read_image_value(reader)?,
                local: slot.local,
                active: true,
            });
        }
        Ok(Self(active))
    }
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::StateBytes;

    use super::*;
    use crate::{Data, Num, num};

    #[derive(Data)]
    struct Speed(Num);

    #[test]
    fn resources_restore_the_host_value_not_the_local_starting_value() {
        let mut world = Resources::default();
        world.install(&Speed(num(2.0)), false);
        world.install(&Speed(num(4.0)), true);
        let mut layout = Resources::default();
        layout.install(&Speed(num(1.0)), false);
        layout.install(&Speed(num(1.0)), true);

        let mut buffer = StateBytes::new(1_024);
        buffer.record(|digest| world.write_image(digest));
        let image = buffer.into_bytes().unwrap();
        let mut input = StateReader::new(&image, 1_024).unwrap();
        let restored = Resources::read_image(&layout, &mut input).unwrap();
        assert!(input.is_finished());
        assert_eq!(restored.get::<Speed>(), Some(&Speed(num(4.0))));

        let mut missing = Resources::default();
        missing.install(&Speed(num(1.0)), true);
        assert!(matches!(
            Resources::read_image(&missing, &mut StateReader::new(&image, 1_024).unwrap()),
            Err(StateDecodeError::Invalid)
        ));
    }
}

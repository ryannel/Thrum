use std::sync::Arc;

use thrum_core::profile::{StateDecode, StateDecodeError, StateReader};

use super::{Entity, Part, Tree};
use crate::runtime::image::{read_count, read_data};

impl Tree {
    pub(crate) fn read_image(
        reader: &mut StateReader<'_>,
        capacity: usize,
    ) -> Result<Self, StateDecodeError> {
        let invalid = StateDecodeError::Invalid;
        let mut tree = Self::default();
        let mut total = 0_usize;
        for _ in 0..read_count::<(Entity, Arc<Vec<Entity>>)>(reader, capacity)? {
            let parent = entity(reader)?;
            let count = read_count::<(Entity, Entity)>(reader, capacity - total)?;
            reader.charge_allocation(
                count
                    .checked_mul(size_of::<Entity>())
                    .ok_or(StateDecodeError::Limit)?,
            )?;
            let mut children = Vec::with_capacity(count);
            for _ in 0..count {
                let child = entity(reader)?;
                if tree.parents.insert(child, parent).is_some() {
                    return Err(invalid);
                }
                children.push(child);
            }
            if children.is_empty() || tree.children.insert(parent, Arc::new(children)).is_some() {
                return Err(invalid);
            }
            total += count;
        }
        let mut named = 0;
        for _ in 0..read_count::<(Entity, Part)>(reader, capacity)? {
            let parent = entity(reader)?;
            if tree.parts.contains_key(&parent) {
                return Err(invalid);
            }
            let count = read_count::<(Part, Entity)>(reader, capacity - named)?;
            for _ in 0..count {
                let part = read_data::<Part>(reader)?;
                let child = entity(reader)?;
                if tree.parent(child) != Some(parent)
                    || tree
                        .parts
                        .entry(parent)
                        .or_default()
                        .insert(part, child)
                        .is_some()
                {
                    return Err(invalid);
                }
            }
            named += count;
        }
        for _ in 0..read_count::<Entity>(reader, capacity)? {
            if !tree.disabled.insert(entity(reader)?) {
                return Err(invalid);
            }
        }
        tree.rebuild_visibility(reader, total)?;
        Ok(tree)
    }

    fn rebuild_visibility(
        &mut self,
        reader: &mut StateReader<'_>,
        edges: usize,
    ) -> Result<(), StateDecodeError> {
        let work = self
            .children
            .len()
            .checked_add(edges)
            .and_then(|n| n.checked_add(self.disabled.len()))
            .ok_or(StateDecodeError::Limit)?;
        // One traversal plus the derived hidden index.
        reader.charge_allocation(
            work.checked_mul(2 * size_of::<Entity>())
                .ok_or(StateDecodeError::Limit)?,
        )?;
        let mut order = Vec::with_capacity(work);
        order.extend(
            self.children
                .keys()
                .filter(|entity| !self.parents.contains_key(entity))
                .copied(),
        );
        let roots = order.len();
        let mut index = 0;
        while let Some(&next) = order.get(index) {
            order.extend_from_slice(self.children(next));
            index += 1;
        }
        if index - roots != edges {
            return Err(StateDecodeError::Invalid);
        }
        order.extend(
            self.disabled
                .iter()
                .filter(|entity| {
                    !self.parents.contains_key(entity) && !self.children.contains_key(entity)
                })
                .copied(),
        );
        self.refresh_visibility(&order);
        self.stamp.renew();
        Ok(())
    }
}

fn entity(reader: &mut StateReader<'_>) -> Result<Entity, StateDecodeError> {
    let identity = u128::decode(reader)?;
    if identity == 0 {
        return Err(StateDecodeError::Invalid);
    }
    Ok(Entity(identity))
}

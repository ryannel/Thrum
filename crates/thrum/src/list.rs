use std::ops::{Index, IndexMut};

use crate::{
    Data, Players,
    data::{DataReader, DataWriter, InvalidData, schema_id},
};

/// An ordered list with a fixed capacity that can be kept in world data.
///
/// ```
/// use thrum::List;
/// let mut laps = List::<u32, 2>::new();
/// assert!(laps.push(8));
/// assert!(laps.push(6));
/// assert!(!laps.push(7));
/// assert_eq!(laps.pop(), Some(6));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List<T, const N: usize> {
    items: [Option<T>; N],
    len: usize,
}

impl<T, const N: usize> IntoIterator for List<T, N> {
    type Item = T;
    type IntoIter = std::iter::Flatten<std::array::IntoIter<Option<T>, N>>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter().flatten()
    }
}

impl<T, const N: usize> Default for List<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> List<T, N> {
    /// An empty list.
    ///
    /// ```
    /// use thrum::List;
    /// assert!(List::<u32, 4>::new().is_empty());
    /// ```
    pub const fn new() -> Self {
        Self {
            items: [const { None }; N],
            len: 0,
        }
    }

    /// Number of values.
    ///
    /// ```
    /// use thrum::List;
    /// assert_eq!(List::<_, 4>::from([1, 2]).len(), 2);
    /// ```
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether the list contains no values.
    ///
    /// ```
    /// use thrum::List;
    /// assert!(List::<u32, 4>::new().is_empty());
    /// ```
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether no further value fits.
    ///
    /// ```
    /// use thrum::List;
    /// assert!(List::<_, 1>::from([3]).is_full());
    /// ```
    pub const fn is_full(&self) -> bool {
        self.len == N
    }

    /// Append one value if it fits.
    ///
    /// ```
    /// use thrum::List;
    /// let mut list = List::<_, 2>::from([1]);
    /// assert!(list.push(2));
    /// ```
    pub fn push(&mut self, value: T) -> bool {
        self.insert(self.len, value)
    }

    /// Remove the last value, if any.
    ///
    /// ```
    /// use thrum::List;
    /// let mut list = List::<_, 2>::from([1, 2]);
    /// assert_eq!(list.pop(), Some(2));
    /// ```
    pub fn pop(&mut self) -> Option<T> {
        let index = self.len.checked_sub(1)?;
        self.len = index;
        self.items[index].take()
    }

    /// Insert at an index and shift subsequent values right. Returns false if full.
    ///
    /// # Panics
    /// The index exceeds the current length.
    ///
    /// ```
    /// use thrum::List;
    /// let mut list = List::<_, 3>::from([1, 3]);
    /// assert!(list.insert(1, 2));
    /// assert_eq!(list[1], 2);
    /// ```
    pub fn insert(&mut self, index: usize, value: T) -> bool {
        assert!(index <= self.len, "list insertion index exceeds length");
        if self.is_full() {
            return false;
        }
        self.items[index..=self.len].rotate_right(1);
        self.items[index] = Some(value);
        self.len += 1;
        true
    }

    /// Remove the value and shift subsequent values left.
    ///
    /// # Panics
    /// There is no value at the index.
    ///
    /// ```
    /// use thrum::List;
    /// let mut list = List::<_, 3>::from([1, 2, 3]);
    /// assert_eq!(list.remove(1), 2);
    /// assert_eq!(list[1], 3);
    /// ```
    pub fn remove(&mut self, index: usize) -> T {
        assert!(index < self.len, "list removal index exceeds length");
        self.items[index..self.len].rotate_left(1);
        self.pop().expect("occupied list index")
    }

    /// Drop all values.
    ///
    /// ```
    /// use thrum::List;
    /// let mut list = List::<_, 2>::from([1, 2]);
    /// list.clear();
    /// assert!(list.is_empty());
    /// ```
    pub fn clear(&mut self) {
        while self.pop().is_some() {}
    }

    /// Retain values for which the given predicate holds, preserving order.
    ///
    /// ```
    /// use thrum::List;
    /// let mut list = List::<_, 3>::from([1, 2, 3]);
    /// list.retain(|n| n % 2 == 1);
    /// assert_eq!(list, List::from([1, 3]));
    /// ```
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        let mut write = 0;
        for read in 0..self.len {
            if self.items[read].as_ref().is_some_and(&mut keep) {
                self.items.swap(write, read);
                write += 1;
            }
        }
        while self.len > write {
            self.pop();
        }
    }

    /// Read one value if present.
    ///
    /// ```
    /// use thrum::List;
    /// assert_eq!(List::<_, 2>::from([1]).get(1), None);
    /// ```
    pub fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index).and_then(Option::as_ref)
    }

    /// Read the first value.
    ///
    /// ```
    /// use thrum::List;
    /// assert_eq!(List::<_, 2>::from([1, 2]).first(), Some(&1));
    /// ```
    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }

    /// Read the last value.
    ///
    /// ```
    /// use thrum::List;
    /// assert_eq!(List::<_, 2>::from([1, 2]).last(), Some(&2));
    /// ```
    pub fn last(&self) -> Option<&T> {
        self.len.checked_sub(1).and_then(|index| self.get(index))
    }

    /// Whether the given value is present.
    ///
    /// ```
    /// use thrum::List;
    /// assert!(List::<_, 2>::from([1, 2]).contains(&2));
    /// ```
    pub fn contains(&self, value: &T) -> bool
    where
        T: PartialEq,
    {
        self.iter().any(|item| item == value)
    }

    /// Read values in order.
    ///
    /// ```
    /// use thrum::List;
    /// assert_eq!(List::<_, 2>::from([1, 2]).iter().sum::<u32>(), 3);
    /// ```
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &T> {
        self.items[..self.len]
            .iter()
            .map(Option::as_ref)
            .map(occupied)
    }

    /// Edit values in order.
    ///
    /// ```
    /// use thrum::List;
    /// let mut list = List::<_, 2>::from([1, 2]);
    /// for n in list.iter_mut() { *n += 1; }
    /// assert_eq!(list, List::from([2, 3]));
    /// ```
    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = &mut T> {
        self.items[..self.len]
            .iter_mut()
            .map(Option::as_mut)
            .map(occupied)
    }
}

fn occupied<T>(item: Option<T>) -> T {
    item.expect("occupied list index")
}

impl<T, const N: usize, const M: usize> From<[T; M]> for List<T, N> {
    fn from(values: [T; M]) -> Self {
        const { assert!(M <= N, "array exceeds list capacity") };
        let mut out = Self::new();
        for value in values {
            out.push(value);
        }
        out
    }
}

impl<T, const N: usize> Index<usize> for List<T, N> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("occupied list index")
    }
}

impl<T, const N: usize> IndexMut<usize> for List<T, N> {
    fn index_mut(&mut self, index: usize) -> &mut T {
        self.items[index].as_mut().expect("occupied list index")
    }
}

impl<T: Data, const N: usize> Data for List<T, N> {
    const SCHEMA: &'static str = "thrum::List";
    const SCHEMA_ID: u128 = schema_id(Self::SCHEMA, &[T::SCHEMA_ID, N as u128]);
    const SAVED_ID: u128 = schema_id(Self::SCHEMA, &[T::SAVED_ID, N as u128]);
    const MAX_ENCODED_BYTES: usize = 8_usize.saturating_add(T::MAX_ENCODED_BYTES.saturating_mul(N));

    fn same_encoding(&self, other: &Self) -> bool {
        self.len == other.len
            && self
                .iter()
                .zip(other.iter())
                .all(|(a, b)| a.same_encoding(b))
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        (self.len as u64).write(writer);
        for item in self.iter() {
            item.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let count = usize::try_from(u64::read(reader)?).map_err(|_| InvalidData)?;
        if count > N {
            return Err(InvalidData);
        }
        let mut list = Self::new();
        for _ in 0..count {
            list.push(T::read(reader)?);
        }
        Ok(list)
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        serde_json::Value::Array(self.iter().map(Data::dev_read).collect())
    }

    #[cfg(feature = "dev")]
    fn dev_field(&self, field: &[String]) -> crate::Result<crate::dev::FieldValue> {
        let Some((index, rest)) = field.split_first() else {
            return Ok(self.dev_read());
        };
        index
            .parse::<usize>()
            .ok()
            .and_then(|index| self.get(index))
            .ok_or_else(|| crate::dev::field_missing(field))?
            .dev_field(rest)
    }

    #[cfg(feature = "dev")]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        let Some((index, rest)) = field.split_first() else {
            *self = Self::dev_decode(value)?;
            return Ok(());
        };
        index
            .parse::<usize>()
            .ok()
            .and_then(|index| self.items.get_mut(index))
            .and_then(Option::as_mut)
            .ok_or_else(|| crate::dev::field_missing(field))?
            .dev_edit(rest, value)
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        let mut list = Self::new();
        for value in crate::dev::array(value, 0..=N)? {
            list.push(T::dev_decode(value)?);
        }
        Ok(list)
    }

    #[cfg(feature = "dev")]
    fn dev_shape() -> crate::dev::FieldValue {
        crate::dev::sequence_shape(T::dev_shape(), "most", N)
    }

    fn update_players(&mut self, players: Players<'_>, new_tick: bool) {
        for item in self.iter_mut() {
            item.update_players(players, new_tick);
        }
    }
}

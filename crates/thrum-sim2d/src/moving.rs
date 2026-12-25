//! The circle grid for bodies that stay: a change costs what changed, not the crowd.

use crate::{Circle, CircleIndex, QueryError, Shape, valid_circle};
use thrum_core::profile::Number;

/// Where a slot's circle is kept.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Nowhere,
    /// In the index's rows, in the cell its centre is in.
    Cell(usize),
    /// Among the circles that every query looks at.
    Beside(usize),
}

/// A [`CircleIndex`] that is told of each circle that comes, moves or goes.
///
/// A circle that stays in its cell is replaced where it is. One that leaves its cell waits beside
/// the grid, where every query looks at it, until enough wait to be worth building the grid again.
/// Visits come in no particular order.
pub struct MovingCircles {
    index: CircleIndex,
    /// By slot.
    places: Vec<Place>,
    /// Circles that wait for a grid, are larger than a cell or are outside the query domain.
    beside: Vec<Circle>,
    /// How many of those are none that a grid could take.
    unfit: usize,
    len: usize,
    invalid_cells: bool,
    scratch: Vec<Circle>,
}

impl MovingCircles {
    /// An empty grid. An invalid cell size is told by [`check`](Self::check).
    ///
    /// # Panics
    /// Never: a cell of one is valid.
    pub fn new(size: Number) -> Self {
        let (index, invalid_cells) = match CircleIndex::new(size) {
            Ok(index) => (index, false),
            Err(_) => (
                CircleIndex::new(Number::ONE).expect("a unit cell is valid"),
                true,
            ),
        };
        Self {
            index,
            places: Vec::new(),
            beside: Vec::new(),
            unfit: 0,
            len: 0,
            invalid_cells,
            scratch: Vec::new(),
        }
    }

    /// How many circles there are.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether there are no circles.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether the cell size and every circle lie in the query domain.
    ///
    /// # Errors
    /// The cell size is invalid, or the circle of a slot is.
    pub fn check(&self) -> Result<(), QueryError> {
        if self.invalid_cells && self.len != 0 {
            return Err(QueryError::CellSize);
        }
        if self.unfit == 0 {
            return Ok(());
        }
        self.beside
            .iter()
            .filter(|circle| !valid_circle(circle))
            .map(|circle| circle.slot)
            .min()
            .map_or(Ok(()), |slot| Err(QueryError::Body(slot)))
    }

    /// The radius that none in the grid's cells is above.
    pub fn largest(&self) -> Number {
        self.index.maximum_radius
    }

    fn fits(&self, circle: &Circle) -> bool {
        valid_circle(circle) && circle.radius <= self.index.size
    }

    /// Add a slot's circle, or put it where it is now.
    ///
    /// # Panics
    /// A slot is outside the address space.
    pub fn put(&mut self, circle: Circle) {
        let slot = circle.slot as usize;
        if slot >= self.places.len() {
            self.places.resize(slot + 1, Place::Nowhere);
        }
        let fits = self.fits(&circle);
        let key = fits.then(|| self.index.coordinates(circle.centre));
        if let (Place::Cell(at), Some(key)) = (self.places[slot], key)
            && self.index.coordinates(self.index.sorted[at].centre) == key
        {
            self.index.sorted[at] = circle;
            self.index.maximum_radius = self.index.maximum_radius.max(circle.radius);
            return;
        }
        self.take(circle.slot);
        self.len += 1;
        if let Some(key) = key {
            let bucket = self.index.bucket(key);
            let cell = &mut self.index.cells[bucket];
            // A cell has the room it was built with.
            if cell.key == Some(key) && cell.count < cell.written {
                let at = cell.start + cell.count;
                cell.count += 1;
                self.index.sorted[at] = circle;
                self.index.maximum_radius = self.index.maximum_radius.max(circle.radius);
                self.places[slot] = Place::Cell(at);
                return;
            }
        } else {
            self.unfit += 1;
        }
        self.places[slot] = Place::Beside(self.beside.len());
        self.beside.push(circle);
    }

    /// Forget a slot's circle, if it has one.
    pub fn take(&mut self, slot: u32) {
        let Some(place) = self.places.get_mut(slot as usize) else {
            return;
        };
        let filled = match std::mem::take(place) {
            Place::Nowhere => return,
            Place::Beside(at) => {
                let gone = self.beside.swap_remove(at);
                if !self.fits(&gone) {
                    self.unfit -= 1;
                }
                self.beside
                    .get(at)
                    .map(|moved| (moved.slot, Place::Beside(at)))
            }
            Place::Cell(at) => {
                let key = self.index.coordinates(self.index.sorted[at].centre);
                let bucket = self.index.bucket(key);
                let cell = &mut self.index.cells[bucket];
                cell.count -= 1;
                let last = cell.start + cell.count;
                self.index.sorted[at] = self.index.sorted[last];
                (at != last).then(|| (self.index.sorted[at].slot, Place::Cell(at)))
            }
        };
        self.len -= 1;
        if let Some((slot, place)) = filled {
            self.places[slot as usize] = place;
        }
    }

    /// Build the grid again if many circles wait beside it. Call it once after a run of changes.
    /// Whether it was built.
    ///
    /// # Panics
    /// Never: only circles that fit the grid are given to it.
    pub fn settle(&mut self) -> bool {
        const FEW: usize = 32;
        if self.beside.len() - self.unfit <= FEW + self.len / 16 {
            return false;
        }
        let mut circles = std::mem::take(&mut self.scratch);
        circles.clear();
        self.index.each(|circle| circles.push(*circle));
        let mut left = 0;
        for index in 0..self.beside.len() {
            let circle = self.beside[index];
            if self.fits(&circle) {
                circles.push(circle);
            } else {
                self.places[circle.slot as usize] = Place::Beside(left);
                self.beside[left] = circle;
                left += 1;
            }
        }
        self.beside.truncate(left);
        self.index.fill(&circles);
        for (at, circle) in self.index.sorted.iter().enumerate() {
            self.places[circle.slot as usize] = Place::Cell(at);
        }
        self.scratch = circles;
        true
    }

    /// Visit every circle.
    pub fn each(&self, mut visit: impl FnMut(&Circle)) {
        self.beside.iter().for_each(&mut visit);
        self.index.each(visit);
    }

    /// Visit every circle that touches a shape, and answer how many circles were looked at to
    /// find them.
    ///
    /// # Errors
    /// A shape coordinate or radius is outside the domain, or box bounds are reversed.
    pub fn query(&self, shape: Shape, mut visit: impl FnMut(&Circle)) -> Result<usize, QueryError> {
        let looked = self.index.query_counted(shape, &mut visit)?;
        for circle in &self.beside {
            if shape.intersects(circle) {
                visit(circle);
            }
        }
        Ok(looked + self.beside.len())
    }

    /// Visit every circle that may touch a shape, and few that do not. The caller owns the exact
    /// predicate, whose rounding these visits allow for. The answer is as [`query`](Self::query)'s.
    ///
    /// # Errors
    /// A shape coordinate or radius is outside the domain, or box bounds are reversed.
    pub fn query_candidates(
        &self,
        shape: Shape,
        mut visit: impl FnMut(&Circle),
    ) -> Result<usize, QueryError> {
        if !shape.valid() {
            return Err(QueryError::Query);
        }
        let (low, high) = shape.bounds();
        let far = low.x.abs().max(low.y.abs()) + high.x.abs().max(high.y.abs());
        let mut near = |circle: &Circle| {
            let size = far + circle.centre.x.abs() + circle.centre.y.abs() + circle.radius;
            let room = (size + Number::ONE) / Number::from_i32(1 << 18);
            if shape.intersects(&Circle {
                radius: circle.radius + room,
                ..*circle
            }) || !valid_circle(circle)
            {
                visit(circle);
            }
        };
        let looked = self.index.query_matching(shape, |_| true, &mut near)?;
        self.beside.iter().for_each(near);
        Ok(looked + self.beside.len())
    }
}

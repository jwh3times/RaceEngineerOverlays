//! Relative: the cars physically nearest the driver on track, ahead and
//! behind, with the time to each.
//!
//! The widget builds a [`View`] of what it will draw from each snapshot, into
//! rows and strings it reuses, so an update allocates nothing once its strings
//! have grown to fit.

use std::fmt::Write as _;

use reo_service::{RelativeCar, Snapshot};

#[cfg(windows)]
mod draw;

/// The Relative widget.
pub struct Relative {
    each_side: usize,
    /// What it shows now.
    view: View,
    present: bool,
    /// Where the next view is built, to compare with `view` before they swap.
    next: View,
    /// The cars ahead, nearest first, while a view is being built.
    ahead: Vec<RelativeCar>,
}

impl Relative {
    /// A Relative showing up to `each_side` cars ahead of the driver and as
    /// many behind.
    pub fn new(each_side: usize) -> Self {
        let view = || View {
            rows: (0..2 * each_side + 1).map(|_| Row::default()).collect(),
            count: 0,
        };
        Self {
            each_side,
            view: view(),
            present: false,
            next: view(),
            ahead: Vec::with_capacity(each_side),
        }
    }

    /// The most cars it shows on each side of the driver.
    pub fn each_side(&self) -> usize {
        self.each_side
    }

    /// Brings the view up to `snapshot`. Returns whether what it shows
    /// changed.
    pub fn update(&mut self, snapshot: &Snapshot) -> bool {
        let present = self.build(snapshot);
        let changed = present != self.present || (present && self.next != self.view);
        std::mem::swap(&mut self.view, &mut self.next);
        self.present = present;
        changed
    }

    /// Builds the view for `snapshot` into `self.next`. Returns whether there
    /// is anything to show.
    fn build(&mut self, snapshot: &Snapshot) -> bool {
        self.next.count = 0;
        let Some(relative) = snapshot.relative() else {
            return false;
        };
        let cars = relative.cars();
        let me = relative.driver_pos();
        let session = snapshot.session.as_deref();
        let shown = |c: &&RelativeCar| {
            !session
                .and_then(|s| s.entry(c.car_idx))
                .is_some_and(|d| d.is_pace_car)
        };
        self.ahead.clear();
        self.ahead
            .extend(cars[..me].iter().rev().filter(shown).take(self.each_side));
        let behind = cars[me + 1..].iter().filter(shown).take(self.each_side);
        let order = self
            .ahead
            .iter()
            .rev()
            .chain(std::iter::once(&cars[me]))
            .chain(behind);
        for (row, car) in self.next.rows.iter_mut().zip(order) {
            row.fill(car, car.car_idx == cars[me].car_idx, snapshot);
            self.next.count += 1;
        }
        true
    }

    /// What the widget shows, or `None` when it has nothing to show.
    pub fn view(&self) -> Option<&View> {
        self.present.then_some(&self.view)
    }
}

/// What Relative draws.
#[derive(Clone, Debug, Default)]
pub struct View {
    /// Every row the widget can show; the first `count` are in use.
    rows: Vec<Row>,
    count: usize,
}

impl View {
    /// The rows from the farthest ahead to the farthest behind, the driver's
    /// own among them.
    pub fn rows(&self) -> &[Row] {
        &self.rows[..self.count]
    }
}

impl PartialEq for View {
    fn eq(&self, other: &Self) -> bool {
        self.rows() == other.rows()
    }
}

/// One car's row, as text ready to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    car_idx: u16,
    is_driver: bool,
    class_position: String,
    number: String,
    name: String,
    time: String,
}

impl Row {
    /// Rewrites the row for `car`, reusing its strings.
    fn fill(&mut self, car: &RelativeCar, is_driver: bool, snapshot: &Snapshot) {
        self.car_idx = car.car_idx;
        self.is_driver = is_driver;
        let entry = snapshot
            .session
            .as_deref()
            .and_then(|s| s.entry(car.car_idx));
        let telemetry = snapshot.telemetry.cars.get(usize::from(car.car_idx));

        self.class_position.clear();
        if let Some(p) = telemetry.and_then(|t| t.class_position) {
            let _ = write!(self.class_position, "{p}");
        }
        self.number.clear();
        if let Some(e) = entry.filter(|e| !e.car_number.is_empty()) {
            let _ = write!(self.number, "#{}", e.car_number);
        }
        self.name.clear();
        if let Some(e) = entry {
            self.name.push_str(&e.name);
        }
        self.time.clear();
        if let Some(t) = car.time.filter(|_| !is_driver) {
            // Unsigned: the row's place already says ahead or behind.
            let _ = write!(self.time, "{:.1}", t.abs());
        }
    }

    pub fn car_idx(&self) -> u16 {
        self.car_idx
    }

    /// Whether this is the driver's own car.
    pub fn is_driver(&self) -> bool {
        self.is_driver
    }

    /// The car's position in its class, or empty when the sim gives none.
    pub fn class_position(&self) -> &str {
        &self.class_position
    }

    /// The car number as `#7`, or empty when the car has no driver entry.
    pub fn number(&self) -> &str {
        &self.number
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The time to the car in seconds, unsigned with one decimal; empty for the
    /// driver's own row and when no time is known.
    pub fn time(&self) -> &str {
        &self.time
    }
}

//! Relative: the cars physically nearest the driver on track, ahead and
//! behind, with the time to each.
//!
//! The widget builds a [`View`] of what it will draw from each snapshot: the
//! header's lap and clock, and for each row the car's strings (class
//! position, number, name, licence chip, rating, time), its class colour and
//! its state (the driver's own, lapping or lapped, in the pits). It builds into
//! rows and strings it reuses, so an update allocates nothing once its strings
//! have grown to fit.

use std::fmt::Write as _;

use reo_model::TrackSurface;
use reo_service::{RelativeCar, Snapshot};

#[cfg(windows)]
mod draw;

/// The Relative widget.
pub struct Relative {
    each_side: usize,
    /// What it shows now.
    view: View,
    /// Whether it has anything to show.
    showing: bool,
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
            rows: (0..max_rows(each_side)).map(|_| Row::default()).collect(),
            count: 0,
            header: String::new(),
        };
        Self {
            each_side,
            view: view(),
            showing: false,
            next: view(),
            ahead: Vec::with_capacity(each_side),
        }
    }

    /// The most cars it shows on each side of the driver.
    pub fn each_side(&self) -> usize {
        self.each_side
    }

    /// The most rows it shows: the driver's and `each_side` either side.
    pub fn max_rows(&self) -> usize {
        max_rows(self.each_side)
    }

    /// Brings the view up to `snapshot`. Returns whether what it shows
    /// changed.
    pub fn update(&mut self, snapshot: &Snapshot) -> bool {
        let showing = self.build(snapshot);
        // A view with nothing to show has no rows, so two of them are equal.
        let changed = showing != self.showing || self.next != self.view;
        std::mem::swap(&mut self.view, &mut self.next);
        self.showing = showing;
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
        let driver = relative.driver_pos();
        let session = snapshot.session.as_deref();
        let shown = |c: &&RelativeCar| {
            !session
                .and_then(|s| s.entry(c.car_idx))
                .is_some_and(|d| d.is_pace_car)
        };
        self.ahead.clear();
        self.ahead.extend(
            cars[..driver]
                .iter()
                .rev()
                .filter(shown)
                .take(self.each_side),
        );
        let behind = cars[driver + 1..].iter().filter(shown).take(self.each_side);
        let order = self
            .ahead
            .iter()
            .rev()
            .chain(std::iter::once(&cars[driver]))
            .chain(behind);
        write_header(&mut self.next.header, snapshot, cars[driver].car_idx);
        for (row, car) in self.next.rows.iter_mut().zip(order) {
            row.fill(car, car.car_idx == cars[driver].car_idx, snapshot);
            self.next.count += 1;
        }
        true
    }

    /// What the widget shows, or `None` when it has nothing to show.
    pub fn view(&self) -> Option<&View> {
        self.showing.then_some(&self.view)
    }
}

/// Writes the header's text after `RELATIVE`: the driver's lap, out of the
/// session's laps in a lap race, and the time left in a timed session, each
/// left out when the sim doesn't give it.
fn write_header(out: &mut String, snapshot: &Snapshot, driver: u16) {
    out.clear();
    let t = &snapshot.telemetry;
    let lap = t
        .cars
        .get(usize::from(driver))
        .map(|c| c.lap)
        .filter(|&l| l > 0);
    let total = snapshot.session.as_deref().and_then(|s| {
        s.sessions
            .iter()
            .find(|d| Some(d.num) == t.session.session_num)
            .and_then(|d| d.laps)
    });
    if let Some(lap) = lap {
        let _ = write!(out, "L{lap}");
        if let Some(total) = total {
            let _ = write!(out, "/{total}");
        }
    }
    if let Some(left) = t.session.time_remaining {
        if !out.is_empty() {
            out.push_str(" · ");
        }
        // Whole seconds, so the header changes once a second.
        let left = left as u64;
        let (h, m, s) = (left / 3600, left / 60 % 60, left % 60);
        if h > 0 {
            let _ = write!(out, "{h}:{m:02}:{s:02}");
        } else {
            let _ = write!(out, "{m:02}:{s:02}");
        }
    }
}

/// The most rows a Relative of `each_side` shows.
fn max_rows(each_side: usize) -> usize {
    2 * each_side + 1
}

/// What Relative draws.
#[derive(Clone, Debug, Default)]
pub struct View {
    /// Every row the widget can show; the first `count` are in use.
    rows: Vec<Row>,
    count: usize,
    header: String,
}

impl View {
    /// The rows from the farthest ahead to the farthest behind, the driver's
    /// own among them.
    pub fn rows(&self) -> &[Row] {
        &self.rows[..self.count]
    }

    /// What the header shows after `RELATIVE`: `L12 · 31:12` in a timed
    /// session, `L12/30` in a lap race, `L12` with neither.
    pub fn header(&self) -> &str {
        &self.header
    }
}

impl PartialEq for View {
    fn eq(&self, other: &Self) -> bool {
        self.header == other.header && self.rows() == other.rows()
    }
}

/// Whether a car is on the driver's lap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Laps {
    /// On the same lap as the driver, once its place on track is taken out.
    #[default]
    Same,
    /// Laps up on the driver: it is lapping them.
    Lapping,
    /// Laps down: the driver is lapping it.
    Lapped,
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
    class_color: Option<u32>,
    license: String,
    license_color: Option<u32>,
    rating: String,
    laps: Laps,
    in_pits: bool,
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
        self.in_pits = !is_driver
            && telemetry.is_some_and(|t| {
                t.on_pit_road
                    || matches!(
                        t.surface,
                        TrackSurface::InPitStall | TrackSurface::ApproachingPits
                    )
            });
        self.laps = match car.laps {
            1.. => Laps::Lapping,
            ..=-1 => Laps::Lapped,
            0 => Laps::Same,
        };
        self.class_color = entry.and_then(|e| e.class.color);
        self.name.clear();
        if let Some(e) = entry {
            self.name.push_str(&e.name);
        }
        self.license.clear();
        self.license_color = None;
        // An AI driver's licence is the sim's placeholder, never shown.
        if let Some(e) = entry.filter(|e| !e.is_ai)
            && let Some(class) = &e.license_class
        {
            self.license.push_str(class);
            if let Some(sr) = e.safety_rating {
                let _ = write!(self.license, " {sr:.2}");
            }
            self.license_color = e.license_color;
        }
        self.rating.clear();
        if let Some(r) = entry.and_then(|e| e.rating) {
            // In tenths of a thousand, rounded half up.
            let tenths = (i64::from(r) + 50).div_euclid(100);
            let _ = write!(self.rating, "{}.{}k", tenths / 10, tenths % 10);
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

    /// Whether the car is on pit road, in its pit stall or approaching the
    /// pits. Never set on the driver's own row.
    pub fn in_pits(&self) -> bool {
        self.in_pits
    }

    /// Whether the car is lapping the driver, or being lapped by them.
    pub fn laps(&self) -> Laps {
        self.laps
    }

    /// The car's class colour, 0xRRGGBB, as the sim gives it.
    pub fn class_color(&self) -> Option<u32> {
        self.class_color
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The licence chip's text, the class letter and the safety rating
    /// (`A 3.41`); empty when no chip shows.
    pub fn license(&self) -> &str {
        &self.license
    }

    /// The licence chip's colour, 0xRRGGBB, when a chip shows and the sim gives one.
    pub fn license_color(&self) -> Option<u32> {
        self.license_color
    }

    /// The car's rating in thousands with one decimal (`2.4k`), or empty when
    /// the sim gives none.
    pub fn rating(&self) -> &str {
        &self.rating
    }

    /// The time to the car in seconds, unsigned with one decimal; empty for the
    /// driver's own row and when no time is known.
    pub fn time(&self) -> &str {
        &self.time
    }
}

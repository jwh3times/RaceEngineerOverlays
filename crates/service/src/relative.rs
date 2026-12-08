//! Relative's derived state: every car in the world in on-track order around
//! the driver's car, with the time to each and its laps up or down. Worked out
//! once per tick for every widget, in work proportional to the number of cars,
//! into lists reused between ticks.

use std::sync::Arc;

use reo_model::{SessionInfo, Telemetry};

/// One car in Relative's on-track order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RelativeCar {
    pub car_idx: u16,
    /// The car's lap fraction minus the driver's, wrapped to within half a lap
    /// either side: positive ahead of the driver, `0.0` for the driver's car.
    pub lap_offset: f32,
    /// Seconds between the driver's car and this one, on the driver's own pace:
    /// positive when this car is ahead. `None` when no lap time is known to
    /// scale it by.
    pub time: Option<f32>,
    /// Whole laps this car is ahead of the driver (positive: lapping them) or
    /// behind (negative: being lapped), once its position on track is taken out.
    pub laps: i32,
}

/// Every car in the world, in on-track order from the farthest ahead of the
/// driver to the farthest behind, with the driver's own car among them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relative {
    cars: Vec<RelativeCar>,
    driver_pos: usize,
    present: bool,
}

impl Relative {
    /// The cars in on-track order. Cars on pit road, in their stall and
    /// without a driver entry are included; filter by the snapshot's telemetry
    /// and session description.
    pub fn cars(&self) -> &[RelativeCar] {
        &self.cars
    }

    /// Where the driver's own car is in [`Self::cars`].
    pub fn driver_pos(&self) -> usize {
        self.driver_pos
    }

    pub(crate) fn is_present(&self) -> bool {
        self.present
    }

    pub(crate) fn clear(&mut self) {
        self.cars.clear();
        self.driver_pos = 0;
        self.present = false;
    }

    /// `self = src.clone()`, keeping `self`'s allocation.
    pub(crate) fn copy_from(&mut self, src: &Self) {
        self.cars.clone_from(&src.cars);
        self.driver_pos = src.driver_pos;
        self.present = src.present;
    }
}

/// Each car slot's class estimated lap time, rebuilt only when the session
/// description changes.
#[derive(Default)]
pub(crate) struct ClassLapTimes {
    by_car: Vec<Option<f32>>,
    built_for: Option<Arc<SessionInfo>>,
}

impl ClassLapTimes {
    pub(crate) fn update(&mut self, slots: usize, info: Option<&Arc<SessionInfo>>) {
        let same_info = match (&self.built_for, info) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same_info && self.by_car.len() == slots {
            return;
        }
        self.by_car.clear();
        self.by_car.resize(slots, None);
        for d in info.iter().flat_map(|i| &i.drivers) {
            if let Some(slot) = self.by_car.get_mut(usize::from(d.car_idx)) {
                *slot = positive(d.class.est_lap_time);
            }
        }
        self.built_for = info.cloned();
    }

    fn get(&self, car_idx: u16) -> Option<f32> {
        self.by_car.get(usize::from(car_idx)).copied().flatten()
    }
}

/// Works out Relative for the tick `t` into `out`.
pub(crate) fn derive(out: &mut Relative, t: &Telemetry, class_laps: &ClassLapTimes) {
    out.clear();
    let Some(driver_idx) = t.driver.car_idx else {
        return;
    };
    let Some(driver) = t.driver_car() else {
        return;
    };
    let Some(driver_pct) = driver.lap_dist_pct.filter(|_| driver.surface.is_in_world()) else {
        return;
    };
    let driver_class_lap = class_laps.get(driver_idx);
    let reference = driver_class_lap.or(positive(t.driver.lap_best_time));
    let driver_progress = progress(driver.est_time, driver_class_lap);
    let driver_laps = f64::from(driver.lap) + f64::from(driver_pct);

    out.cars.reserve(t.cars.len());
    for car in &t.cars {
        let Some(pct) = car.lap_dist_pct.filter(|_| car.surface.is_in_world()) else {
            continue;
        };
        let lap_offset = wrap(pct - driver_pct);
        let time = reference.map(|lap_time| {
            let ahead = match (
                progress(car.est_time, class_laps.get(car.idx)),
                driver_progress,
            ) {
                (Some(car), Some(driver)) => wrap(car - driver),
                _ => lap_offset,
            };
            ahead * lap_time
        });
        let laps = f64::from(car.lap) + f64::from(pct) - driver_laps - f64::from(lap_offset);
        out.cars.push(RelativeCar {
            car_idx: car.idx,
            lap_offset,
            time,
            laps: laps.round() as i32,
        });
    }
    // Unstable sorts don't allocate; the car index makes the order total.
    out.cars.sort_unstable_by(|a, b| {
        b.lap_offset
            .total_cmp(&a.lap_offset)
            .then(a.car_idx.cmp(&b.car_idx))
    });
    if let Some(pos) = out.cars.iter().position(|c| c.car_idx == driver_idx) {
        out.driver_pos = pos;
        out.present = true;
    } else {
        out.clear();
    }
}

/// Wraps a fraction of a lap into half a lap either side of zero.
fn wrap(x: f32) -> f32 {
    // `+ 0.0` turns a `-0.0` into `0.0`, so it sorts with the driver's car.
    (x - x.round()) + 0.0
}

/// How far through its lap a car is, in time: its estimated time to its
/// position over its class's estimated lap time.
fn progress(est_time: Option<f32>, class_lap: Option<f32>) -> Option<f32> {
    Some(est_time? / class_lap?)
}

fn positive(t: Option<f32>) -> Option<f32> {
    t.filter(|t| t.is_finite() && *t > 0.0)
}

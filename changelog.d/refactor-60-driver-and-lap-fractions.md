### Changed

- The model calls the person racing with reo the driver, as the glossary does. This is slice 1 of
  the route to reo 1.0.
  - The driver's own telemetry is `DriverTelemetry`, read through `Telemetry::driver` and
    `driver_car()`.
  - The session description names the driver's car `driver_car_idx` and its spec `driver_car`
    (`DriverCarSpec`), and looks up any car's entry with `entry(car_idx)`.
- `reo check` labels its line about the driver's car "driver car".
- The iRacing adapter counts car slots from every per-car variable, so a sim that doesn't publish
  lap fractions still lists its cars.

### Fixed

- A car's lap fraction no longer leaks iRacing's `-1` for a slot not in the world. Each car's lap
  fraction, and the driver's own, is now optional: `None` when iRacing doesn't place the car on the
  lap, where it used to read as -100 % or as the start line.
- `reo watch` prints "-" for the driver's lap fraction when it is unknown, in the same column.

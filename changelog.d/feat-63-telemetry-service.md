### Added

- The telemetry service, `reo-service`, the layer between the sim and the widgets. This is slice 3
  of the route to reo 1.0.
  - For each tick the sim publishes, it builds one snapshot: the tick's telemetry, the session
    description, whether a sim is connected, and a count that goes up when the session changes
    (practice to qualifying to the race), but not across a brief reconnect.
  - It works out what Relative needs once, for every widget: the cars in on-track order around
    the driver, the time to each on the driver's own pace (a car of another class included), and
    whether each is lapping the driver or being lapped.
  - Widgets always read the newest snapshot without waiting on the service, and a slow widget
    never holds it up. It allocates nothing per tick, and on the 10-minute AI race it costs about
    1–2 µs a tick.
- `reo check` runs the telemetry service over the whole tape and reports its cost per tick, the
  snapshots it published, the session resets and connection changes it saw, and Relative's
  statistics: how many cars were in the order, the times to the cars directly ahead and behind,
  and how often a car was lapping the driver or being lapped.

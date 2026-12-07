### Changed

- `docs/ARCHITECTURE.md` now sets out the route to reo 1.0 in place of the old roadmap.
  - **Alpha:** eight slices, starting with the model's Driver rename and the lap-position fix.
  - **Beta:** one widget per minor line.
  - **Signing:** the last slice before 1.0.
  - **Open questions:** each is named on the slice that needs it.
- The architecture doc now follows the decisions made since the roadmap:
  - the firm performance budget;
  - one native overlay surface per monitor;
  - an event-driven telemetry service;
  - edit mode instead of a separate settings app;
  - OBS Display Capture for streaming;
  - an iRacing-only 1.0;
  - the planned crates and the slice each lands in;
  - the stack spike's measurements;
  - the release stages and their single update channel.
- The README describes the native overlays, the performance budget and the route's next step.

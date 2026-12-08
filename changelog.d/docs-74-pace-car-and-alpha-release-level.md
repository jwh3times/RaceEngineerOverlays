### Changed

- `docs/ARCHITECTURE.md` explains the high count of ticks with a car being lapped on the 10-minute
  AI race: it is the pace car, parked in its pit stall with a stuck lap count, which Relative keeps
  in its order for the widget to filter out.
- `docs/agents/releases.md` says that during the alpha a route slice releases as a build, even when
  it adds a capability, so `/open-pr` asks about the release level only for slice 8, a beta slice,
  or a change that breaks a driver's workflow.

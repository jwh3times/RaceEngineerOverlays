# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) via the
`v<major>.<minor>.<build>` tags minted by `.github/workflows/release.yml`. Branches never edit this
file: each writes its entries to `changelog.d/`, and the workflow stamps them into the section for
the version its merge mints ([ADR 0001](docs/adr/0001-stamp-changelog-on-tag.md)).

_`v0.0.0` marks the initial commit, which predates this scheme and has no section; its code is
released in 0.1.0._

## [Unreleased]

No unreleased changes.

## [0.1.76] - 2027-01-01

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#146)

## [0.1.75] - 2026-12-28

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#145)

## [0.1.74] - 2026-12-28

### Changed

- build(deps): bump the `cargo-minor-and-patch` group with 2 updates (#144)

## [0.1.73] - 2026-12-27

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#143)

## [0.1.72] - 2026-12-27

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#142)

## [0.1.71] - 2026-12-23

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#141)

## [0.1.70] - 2026-12-23

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#140)

## [0.1.69] - 2026-12-22

### Changed

- ci(deps): bump `actions/create-github-app-token` from `3.4.0` to `3.5.0` in the actions-minor-and-patch group (#139)

## [0.1.68] - 2026-12-21

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#138)

## [0.1.67] - 2026-12-21

### Fixed

- The Windows thread priority test now waits for the worker to start before checking its
  name and priority, preventing intermittent failures when the worker starts slowly.

## [0.1.66] - 2026-12-21

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#135)

## [0.1.65] - 2026-12-19

### Changed

- docs: name Fennec Racing and its products in the glossary (#134)

## [0.1.64] - 2026-12-19

### Changed

- The landing site moves to <https://fennecracing.com>, and the README links it, near the top and in
  "Installing reo". The repository's website field points there too.

## [0.1.63] - 2026-12-19

### Changed

- The landing site is live at <https://race-engineer-overlays.jerryholland00.workers.dev>.
  Cloudflare's Workers Builds deploys it from `main` on every merge, and builds a preview for each
  pull request. The merging guide names the deploy's check, so `/land` confirms the deploy after a
  merge.

## [0.1.62] - 2026-12-18

### Changed

- The merging guide names the release failure where GitHub refuses the release App's key ("A JSON
  web token could not be decoded"), and its fix: a new key in the `release` environment, then a
  re-run of the failed jobs.

## [0.1.61] - 2026-12-18

### Changed

- The agents' follow-up settings record that the repository has no wiki: each human follow-up keeps its steps in its own issue, under `## Steps` and `## Done when`. The landing site's README says its font check also requires the SIL Open Font License in each `OFL.txt`

## [0.1.60] - 2026-12-18

### Added

- A landing site, one static page in `site/` that Cloudflare Workers serves: what reo does, an illustrative Relative, the install steps for the unsigned alpha, and a download button that names the latest release's version and size and links its zip and `SHA256SUMS.txt`. The page asks GitHub's API for the latest release on load; when the API fails or the release lacks either file, both links stay on the releases page. It ships its own fonts, under the SIL Open Font License, a content security policy that allows only its own files and GitHub's API, and no analytics. It isn't live until the maintainer connects Cloudflare's Workers Builds
- `assets/social/render.mjs` renders the repository's social preview, the site's og:image and its hero image from the brand kit with headless Edge, in the campaign's layout, saying "alpha"
- CI's `agents` job checks the site: every local link, stylesheet, script and font names a file it serves, in the same case; every font ships with its licence; and the Wrangler config sits outside the files it serves

## [0.1.59] - 2026-12-18

### Added

- The release zip carries the overlay, `reo-app.exe`, beside the `reo` CLI, so a driver can run reo from a download with no build. The release fails, and uploads nothing, if `reo-app` doesn't report the release's version or the zip lacks any of its files

### Changed

- The README's install section installs reo from the release zip: download it from the latest release, unzip it and run `reo-app.exe`. It says what to expect from the unsigned alpha: SmartScreen asks for "More info", then "Run anyway"; Smart App Control, where it is on, blocks reo; and `SHA256SUMS.txt` verifies the download. Building from source is now for contributors

## [0.1.58] - 2026-12-18

### Changed

- Relative's default theme draws in Race Engineer Overlays identity 1.0's colours instead of amber: a carbon slab with ice text and alloy secondary figures, the driver's row marked in lime (a lime band and a 4 px lime bar), a car lapping the driver in coral and one the driver is lapping in blue, and a car in the pits faded to 0.68. reo never changes a theme file it has already written, so a driver who has run `reo-app` before keeps the amber theme: to take the new default, quit `reo-app`, delete `theme.toml` from the settings folder (`%APPDATA%\reo\`) and start it again, which writes the new default there

## [0.1.57] - 2026-12-18

### Added

- The whole brand kit, Race Engineer Overlays identity 1.0, in `assets/brand/`: the lockups, the palette, web CSS and UI icons, the campaign art and copy, the brand guide, the one-sheet and an overview. It is plain git, not Git LFS (ADR 0004, `docs/adr/0004-brand-kit-in-plain-git.md`), and adds about 30 MB to a clone

### Changed

- reo's tray icon shows the new mark: three slanted timing rows, a lime row between two ice rows, on a dark carbon tile. It replaces the amber stacked panes. The icon file now has a frame drawn for each tray size, 16, 20, 24, 28 and 32 px, so Windows never scales the icon at 100 % to 200 % display scaling, and the rows stay sharp at 16 px
- `assets/brand/render-icon.mjs` draws the new mark, in a small design up to 32 px and a detailed one above, and writes the brand kit's full icon set: favicon PNGs at 16 to 32 and 512 px, icon PNGs at 36 to 1024 px, and `favicon.ico` with eleven frames. It still needs only Node. A script test fails when a committed icon differs by one pixel from what it draws
- The README opens with the "Know the gap." campaign banner

## [0.1.56] - 2026-12-15

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#116)

## [0.1.55] - 2026-12-15

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#115)

## [0.1.54] - 2026-12-14

### Changed

- build(deps): bump the `cargo-minor-and-patch` group with 2 updates (#114)

## [0.1.53] - 2026-12-13

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#112)

## [0.1.52] - 2026-12-13

### Security

- The release App's private key, `RELEASE_APP_PRIVATE_KEY`, moves from a repository secret, which a workflow on any branch could read, to an environment secret of `release`, whose deployment-branch policy admits only `main`. The release workflow's `tag` job declares `environment: release` to read it; the workflow's header and `docs/agents/releases.md` say where the key lives and why

## [0.1.51] - 2026-12-13

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#111)

## [0.1.50] - 2026-12-11

### Changed

- The Doc map entry for `docs/adr/*.md` in `docs/agents/docs.md` follows the shared `domain-modeling` skill's `ADR-FORMAT.md` instead of restating it: an ADR the code has moved on from is deleted, its approach recorded in the new ADR's considered options, rather than superseded (#108)

## [0.1.49] - 2026-12-11

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#106)

## [0.1.48] - 2026-12-11

### Changed

- `docs/agents/dependabot.md`'s list of where each dependency is used names every file that uses `anyhow` and `encoding_rs`: `anyhow` by the `apps/reo-cli/src/` and `apps/reo-app/src/` folders, and `encoding_rs` in `crates/irsdk/tests/client.rs` too. It no longer names `crates/tape/src/name.rs` for `ctrlc`, which only `apps/reo-cli/src/record.rs` uses (#103)

## [0.1.47] - 2026-12-11

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#104)

## [0.1.46] - 2026-12-11

### Changed

- `GLOSSARY.md` defines Flat map, a planned widget that draws the lap as a straight strip with every car placed by its lap distance and coloured by class, and `docs/ARCHITECTURE.md` puts it beside Track map in route slice 15 (#79)

## [0.1.45] - 2026-12-10

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#102)

## [0.1.44] - 2026-12-10

### Changed

- `docs/ARCHITECTURE.md` names the five threads `reo-app` runs of its own: the main thread, which runs the tray icon and polls the settings files, the service, the render thread, the session-YAML parser and the log writer, all below normal priority. Its `reo-ui` row says the style table carries the theme in use, and that placement and the layout file belong to `reo-overlay` and `reo-app` (#98)
- The doc map in `docs/agents/docs.md` sends a change to a shipped data file under `data/` to `README.md`, `AGENTS.md` and `docs/ARCHITECTURE.md`, and a dependency put to a new use to `docs/agents/dependabot.md`, whose list of where each dependency is used now matches the code (#98)

## [0.1.43] - 2026-12-10

### Added

- `reo-app` reads its look from a theme file, `%APPDATA%\reo\theme.toml`, copied from the shipped default the first time it runs: the font, sizes, colours and Relative's columns, in versioned TOML with every setting present. Saving a change to it, or to the layout file, shows within about half a second with no restart: the layout's widgets are placed again and the theme's look redrawn. A file reo can't read, that doesn't parse or that is from another version keeps the last good layout or theme on screen, and the log says why; with no good theme ever read, the built-in default is used. When the theme's font isn't installed, text is drawn in Segoe UI and the log says so (#87)

### Fixed

- A layout file that didn't parse logged its error twice in the same line; it is logged once (#87)

## [0.1.42] - 2026-12-10

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#96)

## [0.1.41] - 2026-12-10

### Added

- `reo-app` is an app a driver starts and leaves running, before or after iRacing. It has no window or console: its icon in the notification area offers **Open settings folder** (`%APPDATA%\reo\`, created if missing) and **Quit**, which stops the overlay, the telemetry service and the adapter cleanly. Only one runs at a time; starting it again leaves the first one running. It logs to `%LOCALAPPDATA%\reo\logs\reo-app.log`, each line stamped with the time, and keeps the previous run's log as `reo-app.1.log`; started from a terminal, it writes there too and Ctrl+C stops it. About once a minute the log gets a counters line: frames presented and shown on each monitor's surface (shown from the swap chain's frame statistics), the CPU each thread used, and private memory. Every thread reo starts runs below normal priority. It needs Windows 10 22H2 or Windows 11, and on anything older it logs why and exits. The README says to run iRacing borderless or windowed, since exclusive fullscreen hides overlays (#86)

## [0.1.40] - 2026-12-10

### Added

- `reo-app` places its widgets from a layout file, `layout.toml` in the driver's settings folder (`%APPDATA%\reo\`), copied from the shipped default on first run. Each widget names its monitor, either `primary` or the monitor's device path from Windows' display configuration (which tells identical monitors apart and survives reboots; `reo-app` logs every monitor's path), and is pinned to one of nine anchors with an offset in device-independent pixels and a scale, so it keeps its size across monitors with different Windows scaling. Relative's cars ahead and behind are set there too. A monitor with no widget gets no surface, and a widget whose monitor isn't connected is left out, with one log line, until the monitor returns. When a monitor is added or removed, or its resolution or scaling changes, `reo-app` reads the layout again and places every widget again without a restart. A layout with a mistake in it is logged; at start the shipped default is used instead, and later the widgets already placed stay. The format is provisional until edit mode (#85)

## [0.1.39] - 2026-12-09

### Changed

- Relative takes on reo's full timing-slab look. Each row marks the car's class with a bar on its left edge and its car number in the sim's class colour, and shows the driver's licence chip (class and safety rating on the licence colour, left out for AI drivers and when the sim gives no licence) and iRating in thousands (`2.4k`). The driver's own row has an amber band and bar; a car lapping the driver has its name in red, and a car the driver is lapping in blue; a car on pit road, in its stall or approaching the pits is dimmed and tagged `PIT`. The header shows the driver's lap with the time left in a timed session, or out of the total in a lap race. Relative redraws only when what it shows changes, and a redraw lays out no text it has drawn before (#84)

## [0.1.38] - 2026-12-09

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#81)

## [0.1.37] - 2026-12-09

### Added

- `reo-app`, reo's first overlay app: it draws Relative on the primary monitor, bottom and left of centre, over iRacing running borderless or windowed. Relative lists the 3 nearest cars ahead and behind the driver in track order, each with its class position, number, name and the time gap, with the pace car left out. It shows only while the driver's car is in the world and the sim is connected, and clicks pass through it. reo-app runs below normal priority and stops with Ctrl+C. Its full look, its layout file, the tray icon and hot reload come in later slices.

## [0.1.36] - 2026-12-09

### Changed

- The sim model splits a driver's licence into its class, safety rating and colour, ready for Relative's licence chip, and marks the cars the sim's AI drives. `reo session` shows them in place of iRacing's raw licence string; a licence that doesn't parse shows as missing rather than guessed, and an AI car keeps the placeholder licence iRacing gives it (#82)

### Fixed

- A car class colour outside 0xRRGGBB is now treated as missing, like the licence colour, instead of being passed on as an impossible colour (#82)

## [0.1.35] - 2026-12-08

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#78)

## [0.1.34] - 2026-12-08

### Changed

- `docs/ARCHITECTURE.md` records reo's default theme as settled for slice 4 of the route to reo 1.0: a dark slab of rows in Bahnschrift SemiCondensed, with each car's class in the sim's class colour and the driver's row in amber, chosen by prototype. Placing widgets across the triples and on a single monitor stays open.

## [0.1.33] - 2026-12-08

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#77)

## [0.1.32] - 2026-12-08

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#76)

## [0.1.31] - 2026-12-08

### Changed

- `docs/ARCHITECTURE.md` explains the high count of ticks with a car being lapped on the 10-minute
  AI race: it is the pace car, parked in its pit stall with a stuck lap count, which Relative keeps
  in its order for the widget to filter out.
- `docs/agents/releases.md` says that during the alpha a route slice releases as a build, even when
  it adds a capability, so `/open-pr` asks about the release level only for slice 8, a beta slice,
  or a change that breaks a driver's workflow.

## [0.1.30] - 2026-12-08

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

## [0.1.29] - 2026-12-07

### Changed

- `docs/ARCHITECTURE.md` lists reo's own tapes (slice 2 of the route to reo 1.0) as done.

## [0.1.28] - 2026-12-07

### Added

- reo records and replays its own tapes, in the new `.reo-tape` format. This is slice 2 of the route
  to reo 1.0.
  - `reo record` records a live iRacing run to `tapes/<yyyy-mm-dd-hhmm>-<track>-<session type>.reo-tape`.
    It waits for iRacing, and stops on Ctrl+C or when the sim exits. `--out <path>` picks the file,
    and an existing file is never overwritten.
  - `reo record --tape <in>` converts an irDashies `.irdt` tape to a `.reo-tape`. Given a
    `.reo-tape`, it rewrites it with an index, dropping a last block that a crashed recorder left
    unfinished.
  - A tape holds iRacing's raw data, so playback runs the real reader and adapter. Compressed, the
    10-minute AI race takes 40 MB where its `.irdt` takes 348 MB, and `reo check` reports the same
    results on both.
- Every `reo record` run says what a tape holds: other drivers' names and customer IDs, your own
  customer ID, the session's IDs and your car setup. It asks you to keep tapes to yourself, and
  `reo record --help`, the README and `SECURITY.md` say the same.

### Changed

- `watch`, `vars` and `session` read a tape with `--tape <path>`, and `check` takes either format;
  reo tells a `.reo-tape` from an `.irdt` by the file.
- `reo check` names the tape's format beside its path.

### Removed

- The `--irdt` flag. Use `--tape`, which reads `.irdt` tapes too.

### Security

- A tape is read as untrusted input: every length is bounds-checked and every size capped, and a
  corrupt or truncated tape gives an error, never a crash.
- `reo record` builds a tape's name from session text only after reducing it to `a-z`, `0-9` and
  dashes, so a track name can't shape the path.

## [0.1.27] - 2026-12-07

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

## [0.1.26] - 2026-12-07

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

## [0.1.25] - 2026-12-07

### Changed

- ci(deps): Bump `actions/setup-node` from `7.1.0` to `7.2.0` in the actions-minor-and-patch group (#58)

## [0.1.24] - 2026-12-07

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#57)

## [0.1.23] - 2026-12-05

### Added

- ADR 0003 records how reo is code-signed: with Azure Artifact Signing under the maintainer's name,
  starting with 1.0. The 0.x releases before it are public and unsigned, as an alpha and then a
  beta.
- The glossary has a Releases section defining Promoted release, Alpha and Beta.

## [0.1.22] - 2026-12-05

### Fixed

- The research findings carry dated corrections where later decisions overtook them. The LMU
  findings no longer call irDashies the overlay reo replaces (reo 1.0 replaces Racelabs and
  iOverlay), and give the performance budget's CPU limit as at most 75 % of one core instead of
  under 10 %. The LMU, widget-data and positions research files no longer say they live on a branch
  that is never merged: all three are on `main` in `docs/research/`.

## [0.1.21] - 2026-12-05

### Changed

- `SECURITY.md` calls the people who choose driver and team names "other drivers", the glossary's
  word, instead of "players".

## [0.1.20] - 2026-12-05

### Added

- The glossary has a Performance section: the performance budget (reo 1.0's firm limits on the
  sim's frame time, CPU, memory, frames never shown and priority), the reference workload it is
  measured on, the baseline it is measured against, and the fast widgets that redraw at the sim's
  rate.

## [0.1.19] - 2026-12-04

### Changed

- The glossary defines Driver, the person racing with reo, in place of "player". Weather no longer
  includes a forecast, since no sim gives reo one.

## [0.1.18] - 2026-12-04

### Changed

- build(deps): Bump `windows` from `0.62.2` to `0.101.0` in the windows-crates group (#43)

## [0.1.17] - 2026-12-04

### Changed

- The glossary defines Manufacturer, Emblem and Emblem pack, the terms for how Standings shows
  which car each driver is in.

## [0.1.16] - 2026-12-04

### Changed

- The glossary describes the 1.0 Standings: in best-lap order in practice and qualifying, with the
  columns the driver chooses. Gap and Interval say what they mean outside a race, and Stint and
  Lap comparison are new terms.

## [0.1.15] - 2026-11-30

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#42)

## [0.1.14] - 2026-11-28

### Added

- The reo icon, in `assets/brand/`: two stacked panes, an outlined one behind a filled amber one,
  on a dark rounded tile. `icon.svg` is the detailed design for large sizes and `favicon.svg` a
  pixel-snapped version that stays sharp in a 16 px browser tab. The PNG sizes up to 1024 px and a
  `favicon.ico` for the browser, the Windows executable and the tray are generated from them by
  `assets/brand/render-icon.mjs`, which needs only Node. Nothing uses the icon yet; it is ready for
  the settings app.

## [0.1.13] - 2026-11-28

### Added

- `docs/research/` keeps the five research findings behind the route to reo 1.0: what Le Mans
  Ultimate's shared memory exposes, where car positions and track outlines come from, what the
  Weather, Race incidents, Pit strategy and Setup cover widgets need, what other overlays put in
  Standings, and how to install, update and sign the app. They are unchanged from the research
  branches they were written on.

## [0.1.12] - 2026-11-28

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#18)

## [0.1.11] - 2026-11-27

### Added

- `GLOSSARY.md` defines Gap (the time a car is behind its class leader) and Interval (the time
  behind the car directly ahead in its class), the two timing terms Standings and the telemetry
  service's derived state use.

## [0.1.10] - 2026-11-27

### Added

- `GLOSSARY.md` defines the project's domain language: sims and tapes, the thirteen widgets planned
  for 1.0 (Standings, Relative, Track map, Radar, Blind spot, Weather, Flag, Inputs, Delta, Fuel,
  Pit strategy, Race incidents and Setup cover), and the configuration terms edit mode, layout,
  theme and profile, each with the words to avoid.

## [0.1.9] - 2026-11-27

### Changed

- The local validation tapes now live in a gitignored `tapes/` folder at the repository root, so
  the validation commands are `reo check tapes/ai-race-10min.irdt` and
  `reo watch --irdt tapes/ai-race-10min.irdt`. The reference clone of irDashies is no longer kept
  in the working tree.

## [0.1.8] - 2026-11-27

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#17)

## [0.1.7] - 2026-11-27

### Changed

- A session revision costs the telemetry poll much less. The poll thread copies only the session
  YAML's text out of shared memory, not the 512 KiB region iRacing reserves for it, into a buffer it
  reuses; the Windows-1252 decode now runs on the background thread with the parse. On a recorded
  10-minute race, the tick that carries a revision drops from about 200 µs to about 17 µs, and in
  steady state the poll thread no longer allocates for a revision (#14)
- `IRacingSource::session_yaml()` updates when the background thread has decoded a revision,
  rather than on the tick that read it; once `wait_for_session` returns it is the newest revision,
  including one that failed to parse.
- `reo check` replays a tape's session-info region at the length iRacing reports, so it measures
  the same copy as the live sim, and splits the revision tick into `copy out` and `hand-off`. The
  worker's line is now `decode + parse`.

## [0.1.6] - 2026-11-26

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#12)

## [0.1.5] - 2026-11-26

### Changed

- The iRacing session YAML is parsed on a background thread, so a session change no longer stalls
  the telemetry poll. On a recorded 10-minute race, the tick that carries a session revision drops
  from about 7.4 ms to about 0.25 ms; the parse itself (about 4.6 ms) runs off the poll thread.
  Until a new revision is parsed, the previous session information stays current, and the change
  is reported a few ticks after the sim published it (#5)
- `reo check` reports the tick that hands off a session revision (`tick + revision`) separately
  from the parse on the worker (`parse (worker)`), and counts `N applied of M revisions`.

## [0.1.4] - 2026-11-26

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#10)

## [0.1.3] - 2026-11-26

### Fixed

- Car classes iRacing leaves unnamed now get a name where one can be inferred. iRacing leaves
  `CarClassShortName` empty in AI and hosted sessions, multi-class ones included, and every class
  came out with an empty name. A class now takes a name any of its drivers carries, or its car's
  name when it holds a single model, such as `Dallara P217 LMP2`. A class of several models, such
  as GT3, has no name, and its class ID still groups it (#6)
- `reo check` lists the session's classes by ID with their names, such as
  `2523 Dallara P217 LMP2 | 4011 (unnamed)`, instead of a single empty name.

## [0.1.2] - 2026-11-26

### Fixed

- The README lists everything the release zip holds: `reo.exe`, `README.md`, `LICENSE`,
  `SECURITY.md` and the release notes as `RELEASE-NOTES.md`.
- `CONTRIBUTING.md` and `AGENTS.md` name the commands CI actually runs (`cargo fmt --all --check`,
  `--locked` on clippy and test), and separate the release-preview scripts no CI job runs (#8)

## [0.1.1] - 2026-11-25

### Changed

- Take the latest shared skills and scripts from `jwh3times/skills` (#4)

## [0.1.0] - 2026-11-25

### Added

- The iRacing telemetry core from the initial commit: the sim-agnostic model, the iRacing
  shared-memory reader and adapter, and the `reo` developer CLI (`watch`, `vars`, `session`,
  `check`), which reads live from iRacing or replays a recorded `.irdt` tape.
- Every merge to `main` is released: a `v<major>.<minor>.<build>` tag, a GitHub Release, and a
  Windows x64 zip of `reo` with its SHA-256 checksum.

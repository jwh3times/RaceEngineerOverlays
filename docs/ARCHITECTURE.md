# Architecture

## Goals, in priority order

1. **Performance on a triple-1440p rig.** The overlay must not cost the sim frames
   or add visible latency, and must never stutter from garbage collection. reo holds a firm
   [performance budget](#performance-budget), checked on the rig before every promoted release.
2. **Our own look.** A distinctive, themeable visual identity, not a stock toolkit.
3. **Sim-agnostic from the start.** reo 1.0 is for iRacing only. Le Mans Ultimate, ACC and AMS2
   come after it, behind the same model. Each field the model gains is checked on paper against
   the [LMU research](research/lmu-shared-memory.md), so the model stays sim-agnostic before a
   second sim exists.

## Decision: native stack (2026-11-25, confirmed 2026-12-04)

```
 sim adapters            telemetry service              overlay
 ┌───────────────┐       ┌───────────────────────┐      ┌──────────────────────────────┐
 │ iracing       │──┐    │ wakes on the sim's    │      │ Direct2D + DirectWrite into  │
 │ lmu, acc,     │  ├───▶│ data-ready signal     │─────▶│ one DirectComposition        │
 │ ams2 (after   │──┘    │ per-tick snapshot +   │      │ surface per monitor, one     │
 │ 1.0)          │       │ derived state (gap,   │      │ render thread, paced to each │
 └───────────────┘       │ interval, class order,│      │ display; edit mode           │
        ▲                │ fuel, histories)      │      └──────────────────────────────┘
        │                └───────────────────────┘
 reo-model: the only contract between adapters and everything downstream
```

- **Overlays draw natively, on one surface per monitor.** Every widget draws with Direct2D and
  DirectWrite into one click-through window and DirectComposition surface per monitor, from a
  single render thread. A live spike on the rig measured this against WebView2 and against a
  window per widget, and it led on every measure
  ([Native Direct2D or WebView2?](https://github.com/jwh3times/RaceEngineerOverlays/issues/28);
  the numbers are [below](#measured-so-far)).
- **Widgets redraw only when their inputs change.** The fast widgets (Inputs, Delta, Radar and
  Track map) redraw at the sim's rate. Each surface draws only as fast as its display composes:
  under sim GPU load, DWM composes some displays only every 4th to 40th vblank and discards the
  frames in between
  ([side-monitor frames](https://github.com/jwh3times/RaceEngineerOverlays/issues/45)).
- **One process, event-driven**
  ([telemetry service](https://github.com/jwh3times/RaceEngineerOverlays/issues/27)):
  - **The service runs on a thread in the app** and blocks on the sim's data-ready signal. It
    polls nothing on a timer, and doesn't wake while the sim publishes nothing. The settings files
    are polled, on the app's main thread: every 250 ms it checks whether to stop and whether a
    settings file was saved.
  - **One snapshot per tick.** It holds the tick's `Telemetry`, the current `Arc<SessionInfo>`, the
    connection state, and derived state that is computed once for every widget.
  - **Widgets always read the newest snapshot** through a lock-free hand-off, so a slow widget
    can't back up the service.
  - **`reo-app` runs five threads of its own:** the main thread (`reo-app`), which runs the tray
    icon's message loop and polls the settings files; the service (`reo-service`); the render
    thread (`reo-render`); the session-YAML parser (`reo-session-parse`); and the log writer
    (`reo-log`). `reo-app` lowers the whole process below normal priority, so all of them run below
    normal, and nothing in it runs above normal.
  - **Derived timing uses the sim's session time,** so a tape replays identically.
- **The model holds only what the sim reports**
  ([model fields](https://github.com/jwh3times/RaceEngineerOverlays/issues/30)). Anything worked
  out over time (gap, interval, lap history, stints, positions gained) is derived state in the
  service. A value only some sims have is an `Option` field on the shared structs, never a
  per-sim struct.
- **Configuration happens in edit mode,** in the overlay itself. Layouts, themes and profiles are
  data files, hot-reloaded, so the look can be iterated without rebuilding.
- **Streaming uses OBS Display Capture** of the monitors the overlays are on. It shows the native
  surfaces with their transparency intact, so 1.0 has no localhost feed
  ([OBS capture](https://github.com/jwh3times/RaceEngineerOverlays/issues/46)).
- **Alternatives considered:**
  - Rejected mainly on resource use: Electron (what irDashies uses), Tauri for everything, and
    .NET WPF/Avalonia.
  - Rejected on how hard a polished custom look is: Qt Quick and immediate-mode GUIs.
  - WebView2 was measured live in the spike. It cost more frame time, about twice the CPU and four
    to six times the memory.

## Performance budget

Set on 2026-12-04
([performance budget](https://github.com/jwh3times/RaceEngineerOverlays/issues/44)).

**The reference workload** is all 13 widgets, one of each, placed across the triples the way the
maintainer races, in a live iRacing race with natural traffic. Each 0.x release is measured with
the widgets it has.

**The limits** are firm. Each is measured on the reference workload, against no-overlay baselines
taken in the same run:

| Measure | Limit |
|---|---|
| Sim frame time, mean | at most +0.5 ms |
| Sim frame time, p99 | at most +1.0 ms above the baselines' p99 |
| CPU, whole process tree | at most 75 % of one core |
| Memory, private, whole process tree | at most 500 MB |
| Frames presented but never shown | at most 10 % of presents per surface |
| Priority | no process above normal |

**How it's checked:**

- `reo measure` runs two live natural-traffic runs of at least 10 minutes each before every
  promoted release, and the worse run counts. It drives `reo-app` and PresentMon and reads reo's
  own counters.
- Each run records its conditions: refresh rates, G-SYNC, HAGS, Surround, the driver version, the
  sim's settings, and the track, car and field size.
- The churn workload, where every widget changes on every tick, is reported as a stress test. It
  never gates a release.
- There is no CI check.
- A breach blocks promotion unless the maintainer waives it in the release notes, with the
  measured numbers.

## Crates

The convention: libraries go in `crates/<name>` as package `reo-<name>`, and binaries go in
`apps/`. The table lists what exists today and what the route adds, from
[the repository layout](https://github.com/jwh3times/RaceEngineerOverlays/issues/33).

| Crate | Role | Lands in |
|---|---|---|
| `crates/model` (`reo-model`) | Sim-agnostic types: `Telemetry` (per tick, reused), `SessionInfo` (rare, `Arc`), the `TelemetrySource` trait. SI units, `None` for "not provided". | exists |
| `crates/irsdk` (`reo-irsdk`) | iRacing shared-memory reader: header and variable table parsing, torn-read-safe row copies, typed `Var<T>` handles, the Windows mapping and event. Includes `testing::ImageBuilder` for synthetic images. | exists |
| `crates/iracing` (`reo-iracing`) | Adapter: maps SDK variables and session YAML onto `reo-model`; `IRacingSource` handles connecting and reconnecting, and decodes and parses each session-YAML revision on a worker thread it owns, so the poll only copies the text out of shared memory. | exists |
| `apps/reo-cli` (`reo`) | Developer CLI: `watch`, `vars`, `session` (live or from a tape), `check` (runs a whole tape through the adapter and the telemetry service and reports timings and sanity statistics) and `record` (records a live run, or converts a tape, to a `.reo-tape`). Later `measure`. | exists |
| `crates/tape` (`reo-tape`) | reo's tape format (`.reo-tape`), the recorder and the player, and the read-only `.irdt` reader moved out of the CLI. The player detects the format and rebuilds the shared-memory image, so the real reader and adapter run on it. Used by the CLI, and by `reo-app`'s developer `--tape`. | exists |
| `crates/service` (`reo-service`) | The telemetry service: the per-tick snapshot (telemetry, the shared session description, the connection state and the session reset count), Relative's derived state, and the latest-value hand-off, a triple buffer read through one `Reader`. It runs on its own `reo-service` thread, or one step at a time for `reo check` and the tests. Its `testing` module is the scripted `TelemetrySource` the service's and the widgets' tests run on. Depends only on `reo-model`, so `reo check` can test it against tapes. | exists |
| `crates/ui` (`reo-ui`) | Text and the style table on Direct2D and DirectWrite, and the `Widget` trait: `Style` carries the theme in use, Relative's columns included, and a widget draws on a `Canvas` over a `Gpu`'s devices. The `Gpu` keeps the DirectWrite layouts of up to 512 drawn texts, dropping the one drawn longest ago, so redrawing an unchanged view lays out no text. Knows nothing of windows, monitors or sims, so a widget can be drawn offscreen in a test (`Offscreen`, on WARP). `Style::default()` is the shipped default theme, which `reo-app` reads a theme file into. When the theme's font family isn't installed, the `Gpu` logs it and draws in Segoe UI; `Gpu::font_family` and `Offscreen::font_family` report the family drawn in. Placement is `reo-overlay`'s, and the layout file `reo-app`'s. | exists |
| `crates/overlay` (`reo-overlay`) | The runtime: a click-through window and DirectComposition surface on each monitor with a widget on it, and the `reo-render` thread, woken by the service after each publish and paced on each swap chain's frame-latency waitable. It presents only the surfaces that are ready and have something to redraw, skipping, never waiting on, one that isn't, and draws nothing while its `Source` says not to (in `reo-app`, while the sim isn't connected). Placement, `place::place`, is a pure function from the layout and the connected monitors to the surfaces, each widget's rectangle and the widgets skipped because their monitor isn't connected. The render thread counts each surface's presents and samples its DXGI frame statistics; `frames` tallies the frames each surface presented and showed, without allocating once a monitor is in the tally, and `Running::take_frames` hands the tally to the app. `place` and `frames` build on every platform, the runtime on Windows only. `spawn` takes a loader giving the `Settings`, the widgets with their places and the theme as a `Style` (a `None` keeps what the thread has). The render thread calls it at start, on `Running::reload`, and on a display change, heard by a hidden window even with no surface up, once the displays have been quiet for 250 ms; each time it places the widgets on the monitors connected then and rebuilds its surfaces. Depends on `reo-ui`, never on a sim. Later: edit mode's mouse handling. | exists |
| `crates/widgets` (`reo-widgets`) | Every widget, one module each; Relative so far. Each builds a view from the service's `Snapshot` and draws it with `reo-ui`. Depends on `reo-model`, `reo-service` and `reo-ui`; never on a sim crate or on `reo-overlay`. | exists |
| `apps/reo-app` (`reo-app`) | The end-user app: wires the iRacing adapter, the service, the runtime and the widgets together, per-monitor DPI aware and below normal priority. It builds the widgets from the driver's layout file, `%APPDATA%\reo\layout.toml`, and draws them in the driver's theme file, `%APPDATA%\reo\theme.toml`, each copied from its default in `data/` (embedded in the exe) on first run. Both are versioned TOML, checked by the same version check (`versioned.rs`). It reads them at start, on every display change, and when one is saved: the main thread's 250 ms check polls each file's modified time and length, and once a change has stayed the same for one poll, it calls `Running::reload`, so a save shows within about half a second. A file unchanged since it was last read isn't read again. A file it can't read or parse, or of a version it doesn't read, is logged and keeps the last value it gave, or its shipped default until one has been read. Hidden developer flags, `--tape <file> --speed N`, play a tape instead of the live sim. A windowless tray app: its notification-area icon has **Open settings folder** and **Quit**, and a named mutex (`Local\reo-app`) keeps it to one instance, a second start printing "already running" and exiting. Everything written to stderr, by reo-app and every crate it runs, goes through a pipe to its `reo-log` thread, which stamps each line with the local time into `%LOCALAPPDATA%\reo\logs\reo-app.log`, keeping the previous run's as `reo-app.1.log`; about once a minute it logs a counters line (frames presented and shown per surface, CPU per thread, private memory). Started from a terminal, it writes there too and Ctrl+C stops it. It needs Windows 10 22H2 (build 19045) or Windows 11, and otherwise logs why and exits. The release zip carries it as `reo-app.exe` beside the CLI's `reo.exe`, until the installer ships it. The names are settled as `reo-app` and `reo`. | exists |
| `crates/lmudata`, `crates/lmu` | LMU's reader and adapter, mirroring iRacing's pair. | after 1.0 |
| `crates/feed` | The optional localhost feed. | after 1.0 |

`data/` holds the data files reo ships: the default layout (`layout.toml`) and the default theme
(`theme.toml`) so far, and later the car-to-manufacturer table and pit service times. The route also adds
`packaging/`, for Velopack's configuration and the pinned emblem pack version. The emblem pack
itself goes in its own repository.

## Measured so far

The 10-minute AI race tape from irDashies' test data (36,000 ticks, 41 cars,
333 variables), measured with `reo check` on a release build (2026-11-27). Tape
replay keeps the session-info region length the sim reports (512 KiB, with the
66 KB YAML NUL-terminated inside it), so the copy matches the live layout:

- Read and map one tick: **mean 1.2–1.4 µs, p99 2.4 µs**.
- iRacing revises the session YAML about 70 times in 10 minutes. The adapter
  decodes and parses each revision on a worker thread it owns, and all 70 are
  applied:
  - The tick that hands a revision to the worker costs **mean about 17 µs, p50
    11 µs, p99 19 µs**. That is the tick itself, the copy of the text (not the
    whole region) out of shared memory into a reused buffer (**about 6 µs**), and
    the hand-off (**about 4.5 µs**). The median adds up; the mean carries the
    first revision, which starts the worker and allocates the first buffer
    (about 300 µs). In steady state the poll thread allocates nothing for a
    revision; it allocates only for one that arrives while the worker holds the
    only buffer and another is waiting, or one that outgrows the buffer. Before
    the buffer was reused, allocating and faulting in fresh pages made this tick
    about 200 µs.
  - The decode and parse on the worker cost **mean 4.6 ms, max about 7.5 ms**.

**reo's own tapes** (2026-12-07), on the same AI race, release build:

- Converted to `.reo-tape`, the 348.2 MB `.irdt` becomes **40.2 MB, about 8.7 times smaller**:
  about 4 MB a minute, or 240 MB an hour, where the raw rows are about 2 GB an hour. Each block
  holds about a second of rows, XORed with the row before and compressed with zstd at level 3.
- `reo check` reports the same records, ticks, session parses and ranges on both files; only the
  timings differ.
- Recording, timed per poll by replaying the tape into the recorder: **p50 0.4 µs**, and the
  poll that closes and compresses a block **p99 about 0.6 ms, max 1.1–4.4 ms**. That is well inside
  a 16.7 ms tick, so the recorder compresses inline, and it allocates nothing per tick in steady
  state.

**The telemetry service** (2026-12-08), on the same AI race (41 cars), release build:

- The service's own share of a tick, timed around the derive and the publish apart from the
  adapter's poll, over eleven runs: **mean 1.1–1.6 µs, p50 0.9–1.5 µs, p99 2.2–3.2 µs**, max
  140–800 µs. It allocates nothing per tick in steady state.
- `reo check` reports the same service results on the `.irdt` and on its `.reo-tape`: 36,000
  snapshots, one session reset, and Relative on every tick with up to 41 cars in the order.
- Relative's times to the cars directly ahead and behind stay within 2 s. A car of another class
  almost level with the driver can get a time whose sign disagrees with its place in the order (by
  up to 0.33 s), because each class has its own estimated-time profile.
- `reo check` counts 32,051 ticks with a car being lapped, almost all from the pace car, which sits
  in its pit stall with a stuck lap count. The service's Relative keeps the pace car in the order;
  the Relative widget leaves it out by its driver entry (`DriverEntry::is_pace_car`).

**The stack spike** (2026-12-04). It drew 13 Relative widgets on the rig against live iRacing,
measured with PresentMon 2.6.0. Each figure is the change in the sim's mean frame time from the
no-overlay baselines either side (9.6–10.8 ms), then CPU as a share of one core, then private
memory:

| Configuration | Natural traffic (2 runs) | Churn, every widget every tick (2 runs) |
|---|---|---|
| **Native, surface per monitor** | +0.18–0.36 ms, 17–20 %, 120–121 MB | +0.53–0.63 ms, 50–51 %, 122–123 MB |
| WebView2, surface per monitor | +0.39–0.44 ms, 39–48 %, 531–535 MB | +0.75–0.84 ms, 89–93 %, 741–748 MB |
| Native, window per widget | +0.89–1.17 ms, 20–79 %, 121–122 MB | +1.22–2.15 ms, 59–99 %, 123–124 MB |

- About 80 % of native's CPU is spent in `Present`, most of it on the sim's own display.
- On three of the four displays, most overlay frames were never shown. DWM composed those
  displays slowly under the sim's GPU load, which is why pacing is required.
- The spike's code stays on its throwaway branch. The crates above are written fresh.

## Route to 1.0

reo 1.0 replaces Racelabs and iOverlay on the maintainer's triple-1440p rig for an iRacing race.
It has the 13 widgets, installs and updates itself, is code-signed for other sim racers, and stays
inside the [performance budget](#performance-budget). The route was charted on the
[Direction: the route to reo 1.0](https://github.com/jwh3times/RaceEngineerOverlays/issues/21)
map (2026-11-27 to 2026-12-07), which holds the decision behind each step.

**How each slice is worked:**

- Each slice goes through `/to-spec`, and also `/to-tickets` when it spans sessions, in the order
  below.
- An **Open** question settles first, in `/grill-with-docs` (or `/prototype`, where it says so),
  before that slice's spec.
- The model grows with the widgets. A model field lands with the first widget that reads it, and
  there is no big-bang model change.

### Release stages

- **Alpha:** the `0.1.x` line, public and unsigned. It ends once a driver can install, update and
  race with Relative and Standings. The slice that reaches that point runs the Bump command
  (`docs/agents/releases.md`) to `0.2.0`.
- **Beta:** from `0.2.0` to the last `0.x.y`, public and unsigned. Each widget slice opens the
  next minor line with the Bump command.
- **1.0:** the first official release, and the first one signed.
- **One update channel** carries every install from alpha through beta to 1.0:
  - Every merge to `main` mints a tagged prerelease, which the updater ignores.
  - The maintainer promotes a release, after `reo measure` passes, when users should have it.
  - Velopack offers only promoted releases.
- **Release notes:** every promoted 0.x release's notes and the README's install section (written
  for the hand-built zip, ahead of slice 6) say three things:
  - reo is unsigned until 1.0, so SmartScreen asks for "More info → Run anyway";
  - Smart App Control, where it is on, blocks reo, and turning it off is the user's decision;
  - the attached `SHA256SUMS.txt` verifies the download.

### Done

- **Core:** the iRacing reader, the model, the adapter, the CLI and `.irdt` tape playback.
- **The model's Driver, and lap position without a sentinel** (slice 1).
- **reo's own tapes:** `reo-tape`, `reo record`, and `--tape` for either format (slice 2).
- **The telemetry service:** `reo-service`, with the snapshot, session resets, Relative's derived
  state and the hand-off, and `reo check` running it over a whole tape (slice 3).
- **Stack spike:** native against WebView2, measured live.

### Alpha (`0.1.x`)

1. **The model's Driver, and lap position without a sentinel**
   ([#60](https://github.com/jwh3times/RaceEngineerOverlays/issues/60)). This is the **first
   slice**. It changes no behaviour except the sentinel fix, and the CLI's wording to match.
   - The model's names follow **Driver** in `GLOSSARY.md`: `Telemetry::driver`
     (`DriverTelemetry`), `SessionInfo::driver_car_idx` and `driver_car` (`DriverCarSpec`), and
     `SessionInfo::entry(car_idx)` for a car's `DriverEntry`.
   - `lap_dist_pct`, each car's and the driver's, is an `Option<f32>`. The iRacing adapter maps
     its `-1` (a car slot not in the world) and an unpublished variable to `None`, following rule
     1 in `AGENTS.md`.
2. **reo's own tapes (`reo-tape`)**, as decided in
   [the tape decision](https://github.com/jwh3times/RaceEngineerOverlays/issues/29). The service
   and the first widgets are then tested against tapes recorded on the rig, not only irDashies' AI
   race.
   - **Format:** raw sim data (the SDK header, the variable table, every 60 Hz row, and each
     session-YAML revision), with versioned, skippable records. Blocks of about a second are
     compressed with zstd, and keyframes and an index let playback jump.
   - **Recording:** `reo record`, live, or converting `.irdt` with `--tape <in>`.
   - **Reading:** `--tape` replaces `--irdt`, and the format is detected from the file.
   - **The `.irdt` reader** is in the crate, read-only.
   - **Git:** `.reo-tape` is in `.gitignore` and rule 7 in `AGENTS.md`.
   - **Tape privacy** ([#62](https://github.com/jwh3times/RaceEngineerOverlays/issues/62)):
     tapes stay raw and local, with nothing redacted. Every `reo record` run prints what a tape
     holds and asks the recorder to keep it to themselves, with no prompt; `reo record --help`,
     the README and SECURITY.md say the same. The track and session type are made safe before
     they go into a file name.
3. **The telemetry service (`reo-service`).** It holds:
   - the per-tick snapshot, the latest-value hand-off and the connection state;
   - session resets and sim time;
   - the derived state Relative needs: on-track order and the time to each nearby car.

   `reo check` runs the service over a whole tape.
4. **The overlay runtime and Relative (`reo-ui`, `reo-overlay`, `reo-widgets`, `apps/reo-app`).**
   - **`reo-ui`:** the `Widget` trait, text and the style table.
   - **`reo-overlay`:** one surface per monitor, placement, the render thread and pacing.
   - **`reo-app`:** the layout file, and the whole process below normal priority.
   - **The first widget:** Relative, with the model fields it reads, placed from a layout data file
     in `data/`.
   - **Counters:** `reo-app` writes a summary line to its log about once a minute: frames presented
     and shown per surface, CPU per thread, and private memory.
   - **The default theme,** carried by the style table, as chosen with `/prototype` in
     [the visual identity decision](https://github.com/jwh3times/RaceEngineerOverlays/issues/64#issuecomment-7539162121):
     a dark slab of rows in Bahnschrift SemiCondensed with tabular figures, each car's class in the
     sim's class colour, and the driver's row marked in lime. Its colours and opacities come from
     Race Engineer Overlays identity 1.0 (`assets/brand/`): a carbon slab, ice text and alloy
     secondary figures, a car lapping the driver in coral and one the driver is lapping in blue,
     and a car in the pits faded.
   - **Displays,** as decided in
     [the slice's spec](https://github.com/jwh3times/RaceEngineerOverlays/issues/64):
     - The layout places each widget on a named monitor, at one of nine anchors with an offset and
       a scale. A monitor is named by its device path from Windows' display configuration, which
       survives reboots and tells identical monitors apart, or by `primary`.
     - Sizes and offsets are device-independent pixels, scaled by each monitor's DPI; the process
       is per-monitor DPI aware (v2).
     - Only a monitor with a widget gets a surface. A widget whose monitor isn't connected is
       skipped, never moved, and comes back with its monitor; a display change re-runs placement.
       Surround, or any spanned display, is one wide monitor.
     - The layout and the theme are versioned TOML files, hot-reloaded from the driver's settings
       folder and copied there from `data/` on first run, until edit mode settles the format.
5. **`reo measure`.** The CLI subcommand that checks the [budget](#performance-budget). It must
   come before the first promoted release.
6. **Install and update** ([#66](https://github.com/jwh3times/RaceEngineerOverlays/issues/66)).
   This slice ends with the **first promoted alpha**.
   - **Brought forward:** the hand-built zip carries the overlay, `reo-app.exe`, beside `reo.exe`
     ([#120](https://github.com/jwh3times/RaceEngineerOverlays/issues/120)). The `package` job
     checks that both report the tag's version and that the zip lists every file before it
     uploads, and the README's install section installs from the zip.
   - **Velopack:** its configuration in `packaging/`. The release workflow's `package` job runs
     `vpk pack`, and its `Setup.exe`, portable zip and update packages replace the hand-built zip.
   - **Promotion:** every merge mints a prerelease, and only promoted releases reach users.
   - **Updates in `reo-app`:** a check at start-up and every few hours, never during a live session.
     The download runs in the background and applies on restart, and a setting turns the checks
     off. This is reo's only network call.
   - **The README's install section** moves from the zip to `Setup.exe`.
   - **Names:** settled as `reo-app` for the end-user exe and `reo` for the CLI, following identity
     1.0's naming rule. **Open:** Velopack's package ID, which can't change once installs exist on
     the update channel.
7. **Standings**, with the columns, sessions and rows decided in
   [the Standings decision](https://github.com/jwh3times/RaceEngineerOverlays/issues/31).
   - **Derived state:** class order, gap and interval, lap history, stints, pit-lane times,
     positions gained and strength of field, plus the model fields Standings reads.
   - **Emblems**
     ([the emblem decision](https://github.com/jwh3times/RaceEngineerOverlays/issues/32)): the
     car-to-manufacturer table in `data/`, the emblem pack in its own repository, pinned in
     `packaging/`, and the user's own folder.
8. **Edit mode.** This slice ends the alpha and runs the Bump command to `0.2.0`.
   - **What it does:** move, resize, show and hide widgets, plus Standings' per-column settings.
   - **What it saves:** layouts, themes and profiles as data files.
   - **Preview:** placeholder data when no session is live.
   - **Setup notes:** a streamer's Display Capture also picks up anything else on that monitor.
   - **Open:**
     - the layout and profile file format;
     - where other drivers' preview data comes from (they have no tapes, and a shipped demo tape
       needs driver names and customer IDs scrubbed);
     - whether anything still needs a separate settings app.

### Beta (`0.2.0` onwards)

Each slice adds one widget, with its derived state and the model fields it reads, in the map's
widget order:

9. **Inputs** (a fast widget, drawn from the input history).
10. **Delta** (a fast widget). It adds the `delta_to_*` fields.
11. **Fuel**, with fuel per lap. **Open:** whether fuel per lap carries over from practice into
    the race.
12. **Flag**, with the per-car flags, including the new `FURLED` bit.
13. **Blind spot**, for the driver, from iRacing's spotter indicator.
14. **Radar** (a fast widget). It shows exact along-track distances around the driver's car, with
    sides paired heuristically. It shows distances only when the camera is on another car.
15. **Track map** (a fast widget). **Open:** how an outline is recorded from the driver's own laps
    (heading and velocity, or latitude and longitude from `.ibt` files), stored and keyed, and
    whether recorded outlines may be shared under the sims' terms. **Flat map** ships beside it,
    as its own widget
    ([the flat map decision](https://github.com/jwh3times/RaceEngineerOverlays/issues/79)): it
    places cars by lap distance and needs no outline. **Open:** whether it is a fast widget.
16. **Weather.** It shows current conditions and a short-range trend the service derives. No sim
    gives a forecast, so it shows none.
17. **Race incidents.** It shows the driver's own incidents, with their type and points, and
    inferred events for other cars.
18. **Pit strategy.** **Open:**
    - how per-class tyre and fuel service times, which iRacing changes each season, are kept
      current;
    - how the pit window, the stops and the rejoin position are computed.
19. **Setup cover**, driven by `setup_visible`.
20. **Signing**, the last slice before 1.0
    ([ADR 0003](adr/0003-azure-artifact-signing-from-1-0.md)).
    - **Owner actions:** the Azure Artifact Signing account, identity validation, and its renewal
      follow-up.
    - **CI:** the `signing` environment and its OIDC federated credential, and
      `vpk pack --azureTrustedSignFile`.
    - **The check:** `Get-AuthenticodeSignature` checks every `.exe` before upload. Signing fails
      closed.

### 1.0

- **The release:** run the Bump command to `1.0.0`, then promote a signed prerelease built after
  slice 20.
- **The bar:** it passes `reo measure` on the full reference workload.
- **The notes:** the README and release notes drop the unsigned-download text.

### After 1.0

- **Other sims:** Le Mans Ultimate first (the research and the adapter decision are recorded, and
  ADR 0002 is reserved for its layout), then ACC and AMS2.
- **Streaming:** the localhost feed and per-widget stream pages.
- **Spectating:** widgets that follow the car the camera is on, not the driver's own.
- **Displays:** VR.
- **Distribution:** the Microsoft Store and MSIX.
- **Data no sim gives reo today:** a weather forecast, and Standings' Country column.

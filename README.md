![A graphite race car with a lime stripe turns right at sunset. The headline reads “Know the gap.” Race Engineer Overlays provides live relative timing for iRacing.](assets/brand/campaign/readme.png)

# Race Engineer Overlays

Fast, native sim-racing overlays: a Rust telemetry core, and widgets drawn with Direct2D into one
transparent overlay per monitor and arranged in an in-overlay edit mode. reo 1.0 is for iRacing; Le
Mans Ultimate, ACC and AMS2 follow after it, behind the same model.

To see what it draws, download it and install it, visit
[fennecracing.com](https://fennecracing.com).

The goal is overlays that cost the sim nothing you'd notice on a triple-1440p rig, with no
garbage-collection stutter. reo holds a firm performance budget on frame time, CPU and memory,
checked on the rig before every promoted release. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
for the budget, the stack decision, the measurements so far and the route to 1.0.

## Status

Early. The telemetry core is done: it reads iRacing's shared memory (about 1.2 µs per tick) and
maps it onto a sim-agnostic model. The stack is chosen after a live spike on the rig: native
Direct2D, one surface per monitor. The model calls the person racing the driver, and a car not on
the lap has no lap position (`None`), not iRacing's `-1` sentinel. reo records and replays its own
tapes (`reo record`). The telemetry service publishes one snapshot per sim tick, with the derived
state Relative needs, and `reo check` runs it over a whole tape. The overlay app, `reo-app`, draws
the first widget, Relative, over iRacing: a dark timing slab of the nearest cars ahead and behind,
each with its class colour, licence, iRating and time, the driver's row marked in lime, cars
lapping or lapped in their own colours and cars in the pits faded. Where each widget sits and how
it looks come from a layout file and a theme file, and a change saved to either shows while
`reo-app` runs.

## Installing reo

reo is an alpha. It needs Windows 10 22H2 or Windows 11.

1. Download `race-engineer-overlays-v<version>-windows-x64.zip` from
   [fennecracing.com](https://fennecracing.com), or from the
   [latest release](https://github.com/jwh3times/RaceEngineerOverlays/releases/latest).
2. Unzip it into a folder of your choice, and run `reo-app.exe` from there.
3. Look for reo's icon in the notification area: reo is running, and it shows Relative once you're
   in an iRacing session.

The alpha isn't signed (signing starts with 1.0), so Windows treats the download with suspicion:

- **SmartScreen** says "Windows protected your PC" the first time you run it. Choose **More
  info**, then **Run anyway**.
- **Smart App Control**, where it is on, blocks reo. Turning it off is your decision.
- **`SHA256SUMS.txt`**, published beside the zip in the release, verifies the download. In
  PowerShell, `(Get-FileHash <zip>).Hash.ToLower()` prints the zip's SHA-256, which must match the
  zip's line in `SHA256SUMS.txt`.

Every merge to `main` publishes a release. Its zip holds `reo-app.exe`, the overlay, and `reo.exe`,
the developer CLI (below), with `README.md`, `LICENSE`, `SECURITY.md` and the release notes as
`RELEASE-NOTES.md`. There are no automatic updates yet: to move to a newer release, quit reo and
replace its folder with the new zip's. Your layout and theme stay in `%APPDATA%\reo\`. An installer
with updates replaces the zip later in the alpha.

### Running `reo-app`

Start `reo-app.exe` before or after iRacing, and leave it running: it waits for the sim, and shows
its widgets only while you're in a session. It has no window. Its icon in the notification area
has **Open settings folder**, which opens `%APPDATA%\reo\`, and **Quit**, which stops it. Only one
runs at a time: starting it again leaves the first one running.

Run iRacing in **borderless** or **windowed** mode. Exclusive fullscreen draws over every other
window, overlays included, so reo can't show over it.

`reo-app` logs to `%LOCALAPPDATA%\reo\logs\reo-app.log`, and keeps the previous run's log beside it
as `reo-app.1.log`; attach both to a bug report. About once a minute the log gets a counters line:
frames presented and shown on each monitor, the CPU each thread used, and private memory.

`reo-app` places its widgets from a layout file, `%APPDATA%\reo\layout.toml`, which it writes from
the shipped default on its first run. The file puts each widget on a monitor (`primary`, or a
monitor's device path, which `reo-app` logs for each monitor it finds), at an anchor with an
offset and a scale; its comments describe every setting. A widget whose monitor isn't connected is
left out until the monitor returns.

It draws them in a theme file, `%APPDATA%\reo\theme.toml`, also written from the shipped default on
its first run: the font, the sizes and spacing, the colours, and Relative's columns. Every setting
in it must be present, and its comments describe each one. A colour is `"#RRGGBB"`, or
`{ rgb = "#RRGGBB", alpha = 0.94 }` to see through it. If the font isn't installed, the widgets
are drawn in Segoe UI.

`reo-app` reads both files at start, whenever a monitor is added or removed or changes resolution
or scaling, and whenever you save one while it runs: the change shows within about half a second.
A file it can't read, that doesn't parse, or of a version it doesn't know keeps the last layout or
theme it could read (the shipped default, until it has read one), and the log says why. Both formats
will change when edit mode arrives.

## The `reo` CLI

A developer tool for recording and inspecting telemetry, live from iRacing or from a tape. A
tape is reo's own `.reo-tape` or an irDashies `.irdt`; reo tells them apart from the file.

```bash
reo watch                     # a running summary line, live from iRacing
reo watch --tape <tape> --speed 10
reo vars --tape <tape>        # every SDK variable with its current value
reo session --raw --tape <tape>
reo check <tape>              # replay a whole tape through the adapter and the telemetry service, and report timings and sanity statistics
reo record                    # record a live iRacing run to tapes/, until Ctrl+C or the sim exits
reo record --tape <tape>      # convert a tape to a .reo-tape, or re-write one cut off mid-recording
```

`reo record` names a tape `tapes/<yyyy-mm-dd-hhmm>-<track>-<session type>.reo-tape`, or takes
`--out <path>`, and never overwrites a file.

### Tapes and privacy

A tape holds iRacing's raw data: other drivers' names and iRacing customer IDs, your own customer
ID, the session's IDs (enough to look the race up on iRacing) and your car setup. Nothing is
removed. Keep your tapes to yourself: don't post them or attach them to issues. `reo record` says
this every time it runs.

## Building from source

For contributors; to race with reo, install it from a release (above). Building needs Windows,
with the Rust toolchain from [rustup](https://rustup.rs/). `rust-toolchain.toml` pins Rust
1.100, which rustup installs on the first build.

```bash
cargo build --release --locked -p reo-cli    # target/release/reo.exe
cargo build --release --locked -p reo-app    # target/release/reo-app.exe, the overlay app
cargo test --workspace --locked
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md). Report security issues as in
[SECURITY.md](SECURITY.md).

## License

[AGPL-3.0-only](LICENSE).

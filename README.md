# Race Engineer Overlays

Fast, native sim-racing overlays: a Rust telemetry core, and widgets drawn with Direct2D into one
transparent overlay per monitor and arranged in an in-overlay edit mode. reo 1.0 is for iRacing; Le
Mans Ultimate, ACC and AMS2 follow after it, behind the same model.

The goal is overlays that cost the sim nothing you'd notice on a triple-1440p rig, with no
garbage-collection stutter. reo holds a firm performance budget on frame time, CPU and memory,
checked on the rig before every promoted release. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
for the budget, the stack decision, the measurements so far and the route to 1.0.

## Status

Early. The telemetry core is done: it reads iRacing's shared memory (about 1.2 µs per tick) and
maps it onto a sim-agnostic model. The stack is chosen after a live spike on the rig: native
Direct2D, one surface per monitor. The model calls the person racing the driver, and a car not on
the lap has no lap position (`None`), not iRacing's `-1` sentinel. There are no widgets yet. The
next step is the route's second slice: reo's own tape format and recorder.

## The `reo` CLI

A developer tool for inspecting telemetry, live from iRacing or from a recorded `.irdt` tape:

```bash
reo watch                     # a running summary line, live from iRacing
reo watch --irdt <tape> --speed 10
reo vars --irdt <tape>        # every SDK variable with its current value
reo session --raw --irdt <tape>
reo check <tape>              # replay a whole tape and report timings and sanity statistics
```

Every merge to `main` publishes a GitHub Release with a Windows x64 zip containing `reo.exe`,
`README.md`, `LICENSE`, `SECURITY.md` and the release notes as `RELEASE-NOTES.md`, plus
`SHA256SUMS.txt`.

## Building from source

Windows, with the Rust toolchain from [rustup](https://rustup.rs/). `rust-toolchain.toml` pins Rust
1.100, which rustup installs on the first build.

```bash
cargo build --release --locked -p reo-cli    # target/release/reo.exe
cargo test --workspace --locked
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md). Report security issues as in
[SECURITY.md](SECURITY.md).

## License

[AGPL-3.0-only](LICENSE).

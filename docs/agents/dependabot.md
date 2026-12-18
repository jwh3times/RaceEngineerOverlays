# Dependabot

What reviewing a Dependabot pull request takes here, read by the `dependabot` skill in a session
and in the scheduled review. These facts apply to this repository only.

## Stack

- **The Rust workspace** (`Cargo.toml`, `Cargo.lock`, `crates/*`, `apps/*`): sim-racing overlays,
  Windows-only. `windows` maps iRacing's shared memory and opens its data-valid event
  (`crates/irsdk/src/windows.rs`), and draws the overlay: Direct3D 11, Direct2D and DirectWrite in
  `crates/ui/src/d2d.rs`, and the click-through window, DXGI swap chain and DirectComposition in
  `crates/overlay/src/window.rs` and `render.rs`, and runs `reo-app`'s tray icon, single-instance
  mutex, log pipe, console Ctrl+C handler and counters (`apps/reo-app/src/`); `windows-numerics`
  gives Direct2D its matrix and vector types (`crates/ui/src/d2d.rs`); `encoding_rs` decodes iRacing's Windows-1252 strings;
  `serde_yaml_ng` parses the session YAML (`crates/iracing/src/session.rs`); `toml`, with `serde`'s
  derive, parses the driver's layout and theme files (`apps/reo-app/src/layout.rs`, `theme.rs`
  and `versioned.rs`); `thiserror` and `anyhow` carry the errors; `clap` parses the `reo` CLI and
  `reo-app`'s flags. `zstd` compresses
  and decompresses the blocks of a `.reo-tape` (`crates/tape/src/writer.rs`, `reader.rs`),
  building libzstd from C through `zstd-sys`; `jiff` gives the local time in a tape's default name
  (`crates/tape/src/name.rs`, `apps/reo-cli/src/record.rs`); `ctrlc` stops `reo record`.
  `triple_buffer` is the telemetry service's lock-free hand-off of the newest snapshot to its
  reader (`crates/service/src/lib.rs`).
- **Toolchain:** `rust-toolchain.toml` pins Rust 1.100, the same as `rust-version` in Cargo.toml
  (the MSRV). Dependabot does not bump it.
- **Node 26** (`.nvmrc`) runs the repository scripts, which have no dependencies and no
  `package.json`.
- **The landing site** (`site/`) has no dependencies and no `package.json` either, so Dependabot
  never bumps anything for it. Workers Builds deploys it with whatever `npx wrangler` fetches at
  build time (`site/README.md`).

`.github/workflows/ci.yml` runs three jobs, all required on `main`: `rust` (on `windows-latest`:
`rustup toolchain install`, then `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and a debug build of
`reo-app` whose `--version` output must be captured), `changelog`
(`node scripts/check-changelog.mjs`) and `agents` (the repository scripts on Node 26).
`release.yml` runs on a push to `main`: `tag` stamps the changelog and tags the merge, and
`package` builds the release zip on Windows.

`.github/dependabot.yml` opens updates daily; one review covers a grouped PR:

- **cargo, `/`:** `cargo-minor-and-patch` groups minor and patch updates; each major is its own PR.
  The `windows`/`windows-*` crates travel together in `windows-crates`, majors included.
- **github-actions, `/`:** `actions-minor-and-patch`; each major is its own PR. Actions are pinned
  by commit SHA with a version comment, and Dependabot updates both.

## Review triggers

- **`windows`, on any bump.** Its `0.x` minors are breaking: feature names, handle types and
  function signatures move (`OpenFileMappingW`, `MapViewOfFile`, `VirtualQuery`, `OpenEventW`,
  `WaitForSingleObject` in `crates/irsdk/src/windows.rs`; the Direct2D, DirectWrite, DXGI and
  DirectComposition calls in `crates/ui/src/d2d.rs` and `crates/overlay/src/`). CI builds that
  code, but no test opens a real iRacing mapping, and no test opens a window, a swap chain or a
  DirectComposition surface: the drawing tests draw offscreen on Direct2D's software device (WARP).
- **`serde_yaml_ng`, on any bump.** iRacing's session YAML is not always valid YAML, and the
  parser's leniency is what `reo_iracing::session::sanitize` relies on; a change in what it
  accepts reaches every driver name.
- **A dependency whose new version raises its own `rust-version` above 1.100.** CI builds on 1.100,
  so it goes red; that is the MSRV holding, not a flake (Grounding facts).

## Resolution

- **Toolchain.** `rustup toolchain install` at the repository root installs the 1.100 toolchain
  `rust-toolchain.toml` names, with clippy and rustfmt. Node 26 from `.nvmrc`.
- **cargo** (`Cargo.toml`, `Cargo.lock`), from the repository root:
  `cargo build --workspace --locked`.

## Where to look

- `Cargo.toml`'s `[workspace.dependencies]` (versions and the `windows` feature list) and
  `[workspace.lints]`; each crate adds its own `windows` features in its `Cargo.toml`
  (`crates/ui`, `crates/overlay`, `apps/reo-app`).
- `crates/irsdk/src/windows.rs`, `crates/overlay/src/render.rs`, `runtime.rs` and `window.rs`,
  and `apps/reo-app/src/` (windows), `crates/ui/src/d2d.rs` (windows, windows-numerics),
  `crates/irsdk/src/layout.rs`, `client.rs` and `testing.rs`, and `crates/irsdk/tests/client.rs`
  (encoding_rs), `crates/iracing/src/session.rs` (serde_yaml_ng), `apps/reo-cli/src/main.rs` and
  `apps/reo-app/src/main.rs` (clap), `apps/reo-cli/src/` and `apps/reo-app/src/` (anyhow),
  `crates/tape/src/writer.rs` and `reader.rs` (zstd),
  `crates/tape/src/name.rs` (jiff), `apps/reo-cli/src/record.rs` (jiff, ctrlc),
  `crates/service/src/lib.rs` (triple_buffer), `apps/reo-app/src/layout.rs` and `theme.rs` (serde),
  `apps/reo-app/src/versioned.rs` (toml, serde), and the error types in `crates/irsdk/src/lib.rs`,
  `crates/tape/src/lib.rs` and `apps/reo-app/src/layout.rs`, `theme.rs` and `versioned.rs`
  (thiserror).
- The `with:` inputs in `ci.yml` and `release.yml`.

## Grounding facts

- **CI builds on Rust 1.100, the MSRV.** A dependency that needs a newer compiler fails the `rust`
  job with an error naming the required `rustc` version. The fix is a decision, not a retry: hold
  the dependency back, or raise `rust-version` and `rust-toolchain.toml` together in their own PR.
- **No test touches a running sim.** The suite builds synthetic shared-memory images
  (`reo_irsdk::testing::ImageBuilder`) and, above the adapter, plain model values; a green CI says
  nothing about a live iRacing mapping. The
  maintainer can replay a recorded race locally with `reo check <tape>` (`AGENTS.md`).
- **The changelog check says nothing about the dependency.** CI runs `check-changelog.mjs` with no
  `--source`, so a branch with no `changelog.d/` fragment, as a Dependabot branch is, passes it. At
  release, `scripts/stamp-changelog.mjs` writes that merge's entry under `Changed` from its PR title.
- **Clippy warnings are errors.** A clippy that comes with a toolchain change can add lints; a
  dependency bump alone does not change clippy, since the toolchain is pinned.

## Playbook

- **`windows` minor (0.x):** read its release notes, then search `crates/irsdk/src/windows.rs`,
  `crates/ui/src/d2d.rs`, `crates/overlay/src/` and `apps/reo-app/src/` for each changed
  API, and check the feature lists in `Cargo.toml` and the crates' own. Gates: the Resolution
  build, `cargo clippy` and `cargo test --workspace --locked`. Ask the maintainer to run
  `reo watch` against a live iRacing session, and `reo-app --tape <tape>` to see the overlay draw,
  before merging.
- **GitHub Actions major:** NEEDS EFFORT only when a removed or renamed input, or a changed default,
  reaches a `with:` input; name the step. The inputs in use: `actions/checkout` (`fetch-depth: 0`,
  `ref`, `token`, `persist-credentials: false`), `actions/setup-node` (`node-version-file: .nvmrc`),
  `actions/create-github-app-token` (`client-id`, `private-key`, `permission-contents: write`) and
  `Swatinem/rust-cache` (none).

### Changed

- `docs/agents/dependabot.md`'s list of where each dependency is used names every file that uses `anyhow` and `encoding_rs`: `anyhow` by the `apps/reo-cli/src/` and `apps/reo-app/src/` folders, and `encoding_rs` in `crates/irsdk/tests/client.rs` too. It no longer names `crates/tape/src/name.rs` for `ctrlc`, which only `apps/reo-cli/src/record.rs` uses (#103)

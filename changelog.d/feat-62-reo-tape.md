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

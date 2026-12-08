# Security

## Reporting

Please report vulnerabilities privately through GitHub's "Report a vulnerability" button on this
repository's **Security** tab, not in public issues.

## What the overlays trust

- **Sim shared memory is untrusted input.** It is written by another process. The reader copies
  out of it and never holds references into it, validates the header (version, buffer count and
  sizes) before using it, drops variables whose offsets would overrun a row, and re-checks the
  tick count after each copy.
- **Session text is untrusted input.** Driver and team names in iRacing's session YAML are
  chosen by other drivers. They are decoded as Windows-1252 and quoted before parsing. They are
  never executed, and used in a path only after being made safe: `reo record` names a tape after
  the track and the session type, reduced to `a-z`, `0-9` and single dashes, capped in length,
  and never overwriting an existing file.
- **Tapes are untrusted input.** A tape from someone else is read like the sim's shared memory:
  every length is bounds-checked and every size capped, and a corrupt or truncated file gives an
  error, never a panic.
- **Recordings are private.** `.reo-tape`, `.irdt` and `.lmudt` tapes hold iRacing's raw data:
  other drivers' names and customer IDs, the recorder's own customer ID, the session's IDs
  (enough to look the race up on iRacing's members site) and the recorder's car setup. Nothing
  is redacted. `.gitignore` keeps them out of the repository, they are never attached to issues,
  and every `reo record` run says so before it records.
- **No elevation, no network.** The core needs no administrator rights and opens no sockets.

## Known gaps

- Release binaries aren't signed yet.

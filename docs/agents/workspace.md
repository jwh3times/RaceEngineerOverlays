# Workspace

## Private companion

none

## Safe-to-remove paths

- `target/` (Cargo's build output)
- `dist/` (a local release package, when one was built by hand)
- `site/.wrangler/` (Wrangler's local state from `npx wrangler dev`)

## Never-remove paths

- `tapes/` — the local telemetry recordings; git ignores it, so nothing restores it.
- `*.reo-tape`, `*.irdt` and `*.lmudt` recordings — captured from a real session, not regenerable.

## Dev stack

none

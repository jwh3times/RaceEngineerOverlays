# The brand kit is committed whole, in plain git

reo's identity (Race Engineer Overlays identity 1.0) lives in the repository in full under
`assets/brand/`. That covers the icon set, the identity lockups, the UI icons, the brand guide and
one-sheet PDFs, and the campaign art. The campaign art includes six layered SVGs of about 2.4 MB
each with the photo embedded, plus their PNGs. The kit is about 30 MB in all. These files are
ordinary git objects, not Git LFS pointers. The kit then travels with the source it brands, and
nothing that builds from the repository needs extra setup to read it.

## Considered options

- **Git LFS for the images and PDFs.** Clones stay small, but every machine, the CI runners and
  Cloudflare's builds of the landing site would all need `git lfs` to read the files. A checkout
  without it gets pointer files that look like broken images. GitHub also meters LFS storage and
  bandwidth, and a public repository's clones spend that allowance.
- **Committing only what the app and site use** (the icon set, the identity SVGs and one
  compressed hero image), with the rest of the kit kept outside the repository. Clones stay small,
  but the kit's source files are separated from the code they describe, and there's no single
  record of the identity a release shipped with.

## Consequences

- Every clone is about 30 MB larger for good. Deleting the files later doesn't shrink history;
  only a history rewrite would.
- The kit's `rebuild.py` and `theme/theme.toml` are left out. `assets/brand/render-icon.mjs`
  stays the one generator of the icon set, and `data/theme.toml` the one default theme.
- A new revision of the identity replaces the files in place and adds its own weight to history.
  Before committing a large revision, weigh LFS again.

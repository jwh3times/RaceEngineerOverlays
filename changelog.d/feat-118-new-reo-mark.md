### Added

- The whole brand kit, Race Engineer Overlays identity 1.0, in `assets/brand/`: the lockups, the palette, web CSS and UI icons, the campaign art and copy, the brand guide, the one-sheet and an overview. It is plain git, not Git LFS (ADR 0004, `docs/adr/0004-brand-kit-in-plain-git.md`), and adds about 30 MB to a clone

### Changed

- reo's tray icon shows the new mark: three slanted timing rows, a lime row between two ice rows, on a dark carbon tile. It replaces the amber stacked panes. The icon file now has a frame drawn for each tray size, 16, 20, 24, 28 and 32 px, so Windows never scales the icon at 100 % to 200 % display scaling, and the rows stay sharp at 16 px
- `assets/brand/render-icon.mjs` draws the new mark, in a small design up to 32 px and a detailed one above, and writes the brand kit's full icon set: favicon PNGs at 16 to 32 and 512 px, icon PNGs at 36 to 1024 px, and `favicon.ico` with eleven frames. It still needs only Node. A script test fails when a committed icon differs by one pixel from what it draws
- The README opens with the "Know the gap." campaign banner

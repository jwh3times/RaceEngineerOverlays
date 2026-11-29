### Added

- The reo icon, in `assets/brand/`: two stacked panes, an outlined one behind a filled amber one,
  on a dark rounded tile. `icon.svg` is the detailed design for large sizes and `favicon.svg` a
  pixel-snapped version that stays sharp in a 16 px browser tab. The PNG sizes up to 1024 px and a
  `favicon.ico` for the browser, the Windows executable and the tray are generated from them by
  `assets/brand/render-icon.mjs`, which needs only Node. Nothing uses the icon yet; it is ready for
  the settings app.

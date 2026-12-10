### Added

- `reo-app` reads its look from a theme file, `%APPDATA%\reo\theme.toml`, copied from the shipped default the first time it runs: the font, sizes, colours and Relative's columns, in versioned TOML with every setting present. Saving a change to it, or to the layout file, shows within about half a second with no restart: the layout's widgets are placed again and the theme's look redrawn. A file reo can't read, that doesn't parse or that is from another version keeps the last good layout or theme on screen, and the log says why; with no good theme ever read, the built-in default is used. When the theme's font isn't installed, text is drawn in Segoe UI and the log says so (#87)

### Fixed

- A layout file that didn't parse logged its error twice in the same line; it is logged once (#87)

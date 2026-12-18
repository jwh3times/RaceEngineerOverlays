### Added

- The release zip carries the overlay, `reo-app.exe`, beside the `reo` CLI, so a driver can run reo from a download with no build. The release fails, and uploads nothing, if `reo-app` doesn't report the release's version or the zip lacks any of its files

### Changed

- The README's install section installs reo from the release zip: download it from the latest release, unzip it and run `reo-app.exe`. It says what to expect from the unsigned alpha: SmartScreen asks for "More info", then "Run anyway"; Smart App Control, where it is on, blocks reo; and `SHA256SUMS.txt` verifies the download. Building from source is now for contributors

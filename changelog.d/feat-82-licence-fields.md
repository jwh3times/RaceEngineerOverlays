### Changed

- The sim model splits a driver's licence into its class, safety rating and colour, ready for Relative's licence chip, and marks the cars the sim's AI drives. `reo session` shows them in place of iRacing's raw licence string; a licence that doesn't parse shows as missing rather than guessed, and an AI car keeps the placeholder licence iRacing gives it (#82)

### Fixed

- A car class colour outside 0xRRGGBB is now treated as missing, like the licence colour, instead of being passed on as an impossible colour (#82)

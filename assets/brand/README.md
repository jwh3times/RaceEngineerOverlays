# Brand assets

The reo icon: two stacked panes, an outlined one behind a filled amber one, on a dark rounded
tile. It stands for overlays on top of the sim.

| File | Design | Use |
| --- | --- | --- |
| `favicon.svg` | small (16-unit grid) | browser tab icon |
| `favicon.ico` | small at 16 and 32 px, detailed at 48 and 256 px | older browsers; `reo-app`'s tray icon, embedded at build (`apps/reo-app/src/tray.rs`) |
| `favicon-16.png`, `favicon-32.png`, `favicon-512.png` | small | single sizes |
| `icon.svg` | detailed (32-unit grid) | the master for large sizes |
| `icon-48.png` to `icon-1024.png` | detailed | touch and manifest icons; `icon-1024.png` is the 1024 px source for building an app's icon set |

The small design exists because the detailed one blurs at 16 px and reads as a padlock: every edge
sits on a whole pixel, the outline is a solid 2 px, and the line inside the amber pane is gone.

Colours: tile `#12161B`, outline `#F4F6F8`, accent `#FFB020`.

## Regenerating

The PNG and ICO files are generated; edit the SVGs, then mirror the change in the matching sampler
in `render-icon.mjs` (`sampleLarge` for `icon.svg`, `sampleSmall` for `favicon.svg`) and run:

```bash
node assets/brand/render-icon.mjs
```

It needs only Node, and writes the files into this folder.

## Linking them from a page

```html
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="icon" href="/favicon.ico" sizes="16x16 32x32 48x48">
<link rel="apple-touch-icon" href="/icon-180.png">
```

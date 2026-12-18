# Brand

Race Engineer Overlays identity 1.0: the mark, the wordmark and lockups, the palette, the UI
icons, the campaign art, and the guides that explain them. This folder is the brand's source of
record, committed in plain git ([ADR 0004](../../docs/adr/0004-brand-kit-in-plain-git.md)). Only
the kit's Python rebuild script and its theme preset are left out: `render-icon.mjs` is the one
generator of the icon set, and `data/theme.toml` the one default theme.

Open the overview first, `REO-Overview.png`. The nine-page guide, `REO-Brand-Guide.pdf`, covers the
mark, contrast, typography, spacing, voice and an example of Relative. The one-sheet,
`REO-One-Sheet.pdf`, is for sharing with drivers. The campaign scenes are generated art, and every
timing and identity in the examples is illustrative.

## The mark

Three slanted timing rows on a rounded carbon tile: an ice row at the top and the bottom, and a
lime row between them, split into a short leading chip and a long bar.

It has two designs on the same 16-unit grid. They differ only in where the slanted rows' edges
fall:

- **The optical cut**, `favicon.svg`, draws every size up to 32 px. Its rows sit half a unit over,
  so that every flat edge and every corner of a row lands on a pixel boundary at 16 px, and the
  rows stay sharp in the notification area.
- **The detailed design**, `icon.svg`, draws every size above 32 px.

| File | Design | Use |
| --- | --- | --- |
| `favicon.svg` | optical cut | browser tab icon; the master for small sizes |
| `favicon.ico` | optical cut at 16, 20, 24, 28 and 32 px; detailed at 40, 48, 64, 96, 128 and 256 px | older browsers; `reo-app`'s tray icon, embedded at build (`apps/reo-app/src/tray.rs`), which takes the frame for Windows' small-icon size: 16 px at 100 %, 20 at 125 %, 24 at 150 %, 28 at 175 % and 32 at 200 % |
| `favicon-16.png` to `favicon-32.png` | optical cut | single small sizes |
| `favicon-512.png` | optical cut | the small design at 512 px, for a tool that scales it down itself |
| `icon.svg` | detailed | the master for large sizes |
| `icon-36.png` to `icon-1024.png` | detailed | touch and manifest icons; `icon-1024.png` is the 1024 px source for building an app's icon set |

The PNG sizes are 16, 20, 24, 28, 32 and 512 for `favicon-`, and 36, 40, 48, 64, 72, 96, 120, 128,
144, 152, 167, 180, 192, 256, 384, 512 and 1024 for `icon-`.

## Palette

| Name | Colour | In the mark and the identity's theme |
| --- | --- | --- |
| carbon | `#090F15` | the tile; Relative's slab |
| pulse | `#D1FF38` | the lime row; the driver's row |
| ice | `#F4F8FC` | the ice rows; names and primary text |
| alloy | `#B8C6D2` | secondary figures |
| lapping | `#FF897A` | a car lapping the driver |
| lapped | `#78C8FF` | a car the driver is lapping |
| panel | `#16212C` | |
| rule | `#354452` | |

`system/tokens.json` holds the palette and the identity's full native theme, and
`system/reo.css` the same colours for web pages. The theme reo ships, `data/theme.toml`, draws
Relative in these colours, and the style table's built-in default matches it.

## The rest of the kit

- **`identity/`**: the symbol, the wordmark (`word-`), the short lockup (`reo-`) and the full lockup
  (`full-`), as transparent SVG paths with PNG exports. Use `night` on dark backgrounds, `day` on
  light ones, and `black` or `white` for a single ink. Use `full` to introduce reo and `reo` where
  it is already known. They need no fonts.
- **`system/`**: sixteen inline SVG icons for controls (`icons/`), CSS for web pages and the JSON
  palette. Insert an icon's SVG inline so it inherits `currentColor`. Label icon-only buttons, and
  hide decorative glyphs from assistive technology. The set includes icons for controls reo
  doesn't have yet.
- **`campaign/`**: the "Know the gap." campaign. Each layout is an SVG with its art embedded and its
  type outlined, with a matching PNG; `chase.png` is the clean image plate. `copy.md` holds the
  editable text and the image descriptions, which give the alt text. The layouts and their sizes:

  | Layout | Size |
  | --- | --- |
  | `github-preview` | 1280 × 640 |
  | `social-card` | 1200 × 630 |
  | `readme` | 1600 × 420 |
  | `square` | 1080 × 1080 |
  | `story` | 1080 × 1920 |
  | `cockpit` | 1920 × 1080 |

  New artwork uses Barlow Condensed Bold Italic, DM Mono Regular and Inter Regular and Bold. The
  kit includes no font files; the landing site ships their latin subsets, each with its
  `OFL.txt`, in `site/public/fonts/` (`site/README.md`).

Naming: "Race Engineer Overlays" on first mention, reo in prose, and the exact `reo-app` and `reo`
in commands.

## Regenerating the icon set

The icon set's PNG and ICO files are generated, and only by `render-icon.mjs`. It needs only Node.
To change the mark, edit the SVGs, mirror the change in the rows of `DESIGNS` in
`render-icon.mjs` (`optical` for `favicon.svg`, `detailed` for `icon.svg`), and run:

```bash
node assets/brand/render-icon.mjs
```

It writes the whole set into this folder. `scripts/brand-icons.test.mjs`, which CI runs, fails
when a committed PNG or ICO frame differs by one pixel from what the renderer draws, or when the
folder's `favicon-N.png` and `icon-N.png` files are not exactly the ones the set lists.

The renderer averages 256 samples a pixel against the SVGs' shapes. Checked against the kit's own
Inkscape renders, the mean difference per channel was at most 0.62 of 255 at every size, and no
channel differed by more than 8 outside the tile's rounded corners, where the two anti-aliasing
methods round the arc differently (up to 15 at 32 px and below, 66 at 1024 px).

After a change to the mark, rebuild `reo-app` to embed the new ICO, and check the tray icon in the
notification area at 100 %, 125 %, 150 %, 175 % and 200 % scaling, on a light and a dark taskbar.

## Linking them from a page

```html
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="icon" href="/favicon.ico" sizes="16x16 20x20 24x24 28x28 32x32 40x40 48x48 64x64 96x96 128x128 256x256">
<link rel="apple-touch-icon" href="/icon-180.png">
```

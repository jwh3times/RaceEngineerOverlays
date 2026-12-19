# The landing site

One static page where a driver finds Race Engineer Overlays (reo) and downloads it: what reo does,
the latest release, an example of Relative and the install steps for the alpha. Cloudflare serves
it as a Worker with static assets and no script, at <https://fennecracing.com> and
`www.fennecracing.com`; its `workers.dev` address,
<https://race-engineer-overlays.jerryholland00.workers.dev>, serves it too. Plain HTML, CSS and a
few lines of JavaScript: no build step, no dependencies, no analytics.

## What's here

- `wrangler.jsonc`: the Worker, `race-engineer-overlays`, serving `public/`. It sits outside
  `public/`, so it is never served.
- `public/index.html`: the page, in four parts: the hero with the download, the Relative example,
  the install steps, and the footer.
- `public/release.js`: the download picker, a pure function from GitHub's latest-release JSON to
  the version, the zip's address and size, and the address of `SHA256SUMS.txt`, or `null` when the
  release lacks either file or the response isn't a release. `scripts/site-release.test.mjs` tests
  it.
- `public/main.js`: calls GitHub's latest-release API on load and points the download button and
  the checksums link at what the picker returns. Both links start at the repository's latest
  release page, and stay there when the script doesn't run, the API fails, or the picker returns
  `null`.
- `public/reo.css`: the brand kit's web CSS, copied unchanged from `assets/brand/system/reo.css`.
  `public/site.css` builds the page on it.
- `public/_headers`: the response headers Cloudflare adds, a strict content security policy
  among them. The policy allows scripts, styles, fonts and images from the site only, and
  connections to `api.github.com` only. Cloudflare reads this file and never serves it.
- `public/fonts/`: Barlow Condensed Bold Italic, Inter (Regular and Bold, one variable file) and
  DM Mono Regular, the latin subsets Google Fonts serves, each in its own folder beside its
  `OFL.txt`. Bahnschrift, the slab's font, is never shipped: the slab uses it where Windows has it.
- `public/images/`: the full lockup from `assets/brand/identity/`, and `hero.webp`, the hero made
  from the kit's clean plate.
- The favicons, copied from `assets/brand/`.

## Checks

```bash
node scripts/check-site.mjs                 # local links resolve, fonts are licensed, config not served
node --test scripts/site-release.test.mjs   # the download picker
```

CI's `agents` job runs both. `check-site.mjs` fails when:

- a local reference names a file outside `public/`, one that doesn't exist, or one whose name
  differs in case (Cloudflare's names are case-sensitive, Windows' aren't). It reads `href` and
  `src` attributes and `url()` in HTML, `url()` and `@import` in CSS, and module imports in
  JavaScript, which must start with `./`, `../` or `/`. It doesn't read `srcset`;
- a malformed `%` escape in a reference, or a `wrangler.jsonc` it can't read;
- a font in `public/` has no `OFL.txt` beside it holding the SIL Open Font License;
- the config's assets directory is missing, outside `site/`, or contains the config.

## Seeing it locally

Open it through a server rather than as a file: a browser won't load the page's module scripts from
`file://`. `npx wrangler dev`, run in `site/`, serves it as Cloudflare will, `_headers` included,
at `http://127.0.0.1:8787/`. `npx wrangler deploy --dry-run` checks the config without deploying.

## The images

`node assets/social/render.mjs` renders, with headless Microsoft Edge:

- `public/images/hero.webp`, from the kit's clean plate;
- `assets/social/github-preview.png` (1280×640), the repository's social preview;
- `assets/social/og-image.png` (1200×630), which the page's `og:image` and `twitter:image` name.

The cards are `assets/social/card.html`, in the campaign's layout, saying "alpha" where the kit's
own card says "developer preview". The kit's campaign files stay as they are. The `og:image`
address points at the committed file on `main` in this repository, because the site's own
address depends on the Cloudflare account.

## Deploying

Workers Builds, Cloudflare's GitHub integration, deploys the site. No Cloudflare token is stored
in GitHub. It is connected in the Cloudflare dashboard:

- **Root directory:** `site`.
- **Custom domains:** `fennecracing.com` and `www.fennecracing.com`, registered with Cloudflare and
  added on the Worker's **Domains** tab. `wrangler.jsonc` lists no `routes`, so a deploy leaves them
  as they are; a config that did list custom domains would replace the dashboard's set with its own.
- **Production branch:** `main`, deployed with `npx wrangler deploy`. The build watch path is
  `*`, so every push to `main` deploys, and `/land` watches the deploy's check
  (`docs/agents/merging.md`, "Deploys").
- **Preview builds:** on, for every other branch, with the preview command `npx wrangler preview`.
  Cloudflare comments each pull request's preview address on it. The command needs the `previews`
  block in `wrangler.jsonc`, even empty, and fails the build without it.

import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, test } from "node:test";

import { checkSite } from "./check-site.mjs";

const OFL = `Copyright 2020 The Example Project Authors

This Font Software is licensed under the SIL Open Font License, Version 1.1.
`;

// A small site that passes every check: a page, its stylesheet, a script, an image and a font.
const GOOD = {
  "wrangler.jsonc": `{
  // The Worker serves only public/.
  "name": "race-engineer-overlays",
  "compatibility_date": "2026-12-18",
  "assets": { "directory": "./public" }
}
`,
  "public/index.html": `<!doctype html>
<link rel="stylesheet" href="styles.css">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<script type="module" src="./main.js"></script>
<img src="images/hero.webp" alt="">
<a href="https://github.com/jwh3times/RaceEngineerOverlays">Source</a>
<a href="#install">Install</a>
<a href="mailto:someone@example.com">Mail</a>
`,
  "public/styles.css": `@font-face { font-family: Inter; src: url("fonts/inter/inter.woff2") format("woff2"); }
.hero { background: url(images/hero.webp) center / cover; }
.x { background: url("data:image/png;base64,AAAA"); }
`,
  "public/main.js": "",
  "public/favicon.svg": "<svg/>",
  "public/images/hero.webp": "RIFF",
  "public/fonts/inter/inter.woff2": "wOF2",
  "public/fonts/inter/OFL.txt": OFL,
};

let root;

function site(files) {
  for (const [name, text] of Object.entries(files)) {
    if (text === undefined) continue;
    const file = path.join(root, name);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, text);
  }
  return root;
}

beforeEach(() => {
  root = mkdtempSync(path.join(tmpdir(), "check-site-"));
});

afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

describe("checkSite", () => {
  test("a site whose links resolve, whose fonts are licensed and whose config is outside its assets passes", () => {
    assert.deepEqual(checkSite(site(GOOD)), []);
  });

  test("an href to a missing file fails", () => {
    const html = GOOD["public/index.html"].replace('href="styles.css"', 'href="style.css"');
    const problems = checkSite(site({ ...GOOD, "public/index.html": html }));
    assert.equal(problems.length, 1);
    assert.match(problems[0], /index\.html/);
    assert.match(problems[0], /style\.css/);
  });

  test("a src, a root-relative link and a CSS url() to a missing file each fail", () => {
    const cases = {
      src: ["public/index.html", 'src="./main.js"', 'src="./app.js"', /app\.js/],
      "root-relative": ["public/index.html", 'href="/favicon.svg"', 'href="/favicon.ico"', /favicon\.ico/],
      "CSS url()": ["public/styles.css", "url(images/hero.webp)", "url(images/hero.jpg)", /hero\.jpg/],
      "font url()": ["public/styles.css", "inter/inter.woff2", "inter/inter-bold.woff2", /inter-bold/],
    };
    for (const [what, [file, from, to, named]] of Object.entries(cases)) {
      rmSync(root, { recursive: true, force: true });
      mkdirSync(root);
      const problems = checkSite(site({ ...GOOD, [file]: GOOD[file].replace(from, to) }));
      assert.equal(problems.length, 1, `${what}: ${problems.join("; ")}`);
      assert.match(problems[0], named, what);
    }
  });

  test("a link out of the assets directory fails, even to a file that exists", () => {
    const html = GOOD["public/index.html"].replace('href="styles.css"', 'href="../wrangler.jsonc"');
    const problems = checkSite(site({ ...GOOD, "public/index.html": html }));
    assert.equal(problems.length, 1);
    assert.match(problems[0], /wrangler\.jsonc/);
  });

  test("a font with no OFL.txt beside it fails", () => {
    const problems = checkSite(
      site({ ...GOOD, "public/fonts/inter/OFL.txt": undefined, "public/fonts/dm-mono/dm-mono.woff2": "wOF2", "public/fonts/dm-mono/LICENSE.txt": OFL }),
    );
    assert.equal(problems.length, 2, problems.join("; "));
    assert.match(problems.join("\n"), /inter\.woff2/);
    assert.match(problems.join("\n"), /dm-mono\.woff2/);
  });

  test("an OFL.txt that isn't the SIL Open Font License fails", () => {
    const problems = checkSite(site({ ...GOOD, "public/fonts/inter/OFL.txt": "All rights reserved.\n" }));
    assert.equal(problems.length, 1);
    assert.match(problems[0], /inter\.woff2/);
  });

  test("an assets directory that contains the Wrangler config fails", () => {
    for (const directory of [".", "./", "../" + "SITE"]) {
      rmSync(root, { recursive: true, force: true });
      mkdirSync(root);
      const config = GOOD["wrangler.jsonc"].replace('"./public"', JSON.stringify(directory.replace("SITE", path.basename(root))));
      const problems = checkSite(site({ ...GOOD, "wrangler.jsonc": config }));
      assert.ok(
        problems.some((p) => /wrangler\.jsonc/.test(p) && /assets directory/.test(p)),
        `${directory}: ${problems.join("; ")}`,
      );
    }
  });

  test("a missing or absent assets directory fails, without throwing", () => {
    const missing = GOOD["wrangler.jsonc"].replace('"./public"', '"./dist"');
    assert.match(checkSite(site({ ...GOOD, "wrangler.jsonc": missing })).join("\n"), /dist/);
    const absent = '{ "name": "race-engineer-overlays", "compatibility_date": "2026-12-18" }';
    assert.match(checkSite(site({ ...GOOD, "wrangler.jsonc": absent })).join("\n"), /assets/);
  });

  test("an assets directory outside the site fails, without reading it", () => {
    const outside = mkdtempSync(path.join(tmpdir(), "check-site-outside-"));
    try {
      writeFileSync(path.join(outside, "index.html"), '<a href="missing.html">x</a>');
      const directory = path.relative(root, outside).replaceAll("\\", "/");
      const config = GOOD["wrangler.jsonc"].replace('"./public"', JSON.stringify(directory));
      const problems = checkSite(site({ ...GOOD, "wrangler.jsonc": config }));
      assert.equal(problems.length, 1, problems.join("; "));
      assert.match(problems[0], /not a folder in the site/);
    } finally {
      rmSync(outside, { recursive: true, force: true });
    }
  });

  test("a folder beside the site whose name starts with the site's is outside it", () => {
    const sibling = `${root}-public`;
    mkdirSync(sibling);
    try {
      writeFileSync(path.join(sibling, "index.html"), "<p>x</p>");
      const directory = `../${path.basename(sibling)}`;
      const config = GOOD["wrangler.jsonc"].replace('"./public"', JSON.stringify(directory));
      const problems = checkSite(site({ ...GOOD, "wrangler.jsonc": config }));
      assert.equal(problems.length, 1, problems.join("; "));
      assert.match(problems[0], /not a folder in the site/);
    } finally {
      rmSync(sibling, { recursive: true, force: true });
    }
  });

  test("an empty href and a protocol-relative URL name no local file", () => {
    const html = `${GOOD["public/index.html"]}<a href="">this page</a>\n<script src="//cdn.example.com/x.js"></script>\n`;
    assert.deepEqual(checkSite(site({ ...GOOD, "public/index.html": html })), []);
  });

  test("an OFL.txt holding another licence fails", () => {
    const mit = "MIT License\n\nPermission is hereby granted, free of charge, to any person.\n";
    const problems = checkSite(site({ ...GOOD, "public/fonts/inter/OFL.txt": mit }));
    assert.equal(problems.length, 1, problems.join("; "));
    assert.match(problems[0], /inter\.woff2/);
  });

  test("a config that is missing or isn't JSON, or a malformed escape in a link, is a problem, not a crash", () => {
    const broken = {
      "a config that isn't JSON": { ...GOOD, "wrangler.jsonc": '{ "assets": { "directory": "./public" ' },
      "a missing config": { ...GOOD, "wrangler.jsonc": undefined },
      "a malformed escape": { ...GOOD, "public/index.html": GOOD["public/index.html"].replace('href="styles.css"', 'href="100%.css"') },
    };
    for (const [what, files] of Object.entries(broken)) {
      rmSync(root, { recursive: true, force: true });
      mkdirSync(root);
      let problems;
      assert.doesNotThrow(() => {
        problems = checkSite(site(files));
      }, what);
      assert.equal(problems.length, 1, `${what}: ${problems.join("; ")}`);
    }
  });

  test("a config whose strings hold //, /*, escaped quotes and commas reads as written", () => {
    const config = `{
  // A string may hold what looks like a comment, an escaped quote, or a trailing comma.
  "name": "race-engineer-overlays",
  "routes": ["https://example.com/*", "a 5\\" wheel, ]", "say \\"hi\\" // not a comment",],
  "compatibility_date": "2026-12-18", /* a real comment */
  "assets": { "directory": "./public", },
}
`;
    assert.deepEqual(checkSite(site({ ...GOOD, "wrangler.jsonc": config })), []);
  });

  test("a comma before a bracket inside a config string is kept", () => {
    const files = Object.fromEntries(
      Object.entries(GOOD).map(([name, text]) => [name.replace(/^public\//, "pub,]lic/"), text]),
    );
    files["wrangler.jsonc"] = GOOD["wrangler.jsonc"].replace('"./public"', '"./pub,]lic",');
    assert.deepEqual(checkSite(site(files)), []);
  });

  test("other ways of naming a missing file each fail", () => {
    const cases = {
      "a JS module import": ["public/main.js", "", 'import { pick } from "./release.js";\n', /release\.js/],
      "a bare JS module specifier": ["public/main.js", "", 'import "release.js";\n', /release\.js/],
      "an unquoted attribute": ["public/index.html", 'href="styles.css"', "href=style.css", /style\.css/],
      "a value holding an apostrophe": ["public/index.html", 'href="styles.css"', `href="it's.css"`, /it's\.css/],
      "a CSS @import": ["public/styles.css", "@font-face", '@import "base.css";\n@font-face', /base\.css/],
      "a name in the wrong case": ["public/index.html", 'href="styles.css"', 'href="Styles.css"', /Styles\.css/],
    };
    for (const [what, [file, from, to, named]] of Object.entries(cases)) {
      rmSync(root, { recursive: true, force: true });
      mkdirSync(root);
      const text = from === "" ? to + GOOD[file] : GOOD[file].replace(from, to);
      const problems = checkSite(site({ ...GOOD, [file]: text }));
      assert.equal(problems.length, 1, `${what}: ${problems.join("; ")}`);
      assert.match(problems[0], named, what);
    }
  });

  test("a JS module import of a file that exists passes", () => {
    const files = { ...GOOD, "public/main.js": 'import { pick } from "./release.js";\nimport "/lib/x.js";\n', "public/release.js": "", "public/lib/x.js": "" };
    assert.deepEqual(checkSite(site(files)), []);
  });

  test("a font outside the assets directory isn't served, so it needs no licence", () => {
    assert.deepEqual(checkSite(site({ ...GOOD, ".wrangler/tmp/font.woff2": "wOF2", "node_modules/x/x.ttf": "" })), []);
  });

  test("a query or fragment on a local link is ignored, and a folder isn't a file", () => {
    const ok = GOOD["public/index.html"].replace('href="styles.css"', 'href="styles.css?v=2#top"');
    assert.deepEqual(checkSite(site({ ...GOOD, "public/index.html": ok })), []);
    const folder = ok.replace('src="images/hero.webp"', 'src="images/"');
    assert.equal(checkSite(site({ ...GOOD, "public/index.html": folder })).length, 1);
  });
});

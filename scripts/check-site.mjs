#!/usr/bin/env node
// Checks the landing site in `site/` (`site/README.md`) before Cloudflare serves it:
//
//   - every local `href` and `src` in its HTML, and every `url()` in its HTML and CSS, names a file
//     inside the assets directory;
//   - every font file in the site has an `OFL.txt` beside it holding the SIL Open Font License;
//   - `wrangler.jsonc`'s assets directory exists and does not contain the config, so the config is
//     never served.
//
//   node scripts/check-site.mjs [site folder]     # defaults to site/; CI's `agents` job runs it
//
// This script belongs to this repository; it is not one of the canonical jwh3times/skills scripts.

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const siteRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "site");

// The JSON in a `.jsonc` file: comments removed, strings (which may hold `//`) kept whole.
function parseJsonc(text) {
  let out = "";
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === '"') {
      const start = i;
      for (i++; i < text.length && text[i] !== '"'; i++) if (text[i] === "\\") i++;
      out += text.slice(start, i + 1);
    } else if (c === "/" && text[i + 1] === "/") {
      while (i < text.length && text[i] !== "\n") i++;
      out += "\n";
    } else if (c === "/" && text[i + 1] === "*") {
      i = text.indexOf("*/", i + 2);
      if (i === -1) throw new Error("an unclosed /* comment");
      i++;
    } else {
      out += c;
    }
  }
  return JSON.parse(out.replace(/,(\s*[}\]])/g, "$1"));
}

// Every file under `dir`.
function walk(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name);
    return entry.isDirectory() ? walk(file) : [file];
  });
}

// The local references in an HTML or CSS file: `href` and `src` attributes, and CSS `url()`.
function references(file) {
  const text = readFileSync(file, "utf8");
  const found = [];
  const patterns = file.endsWith(".css")
    ? [/url\(\s*(["']?)([^"')]+)\1\s*\)/g]
    : [/\s(?:href|src)\s*=\s*(["'])([^"']*)\1/gi, /url\(\s*(["']?)([^"')]+)\1\s*\)/g];
  for (const pattern of patterns) for (const match of text.matchAll(pattern)) found.push(match[2]);
  // A scheme (https:, mailto:, data:), a protocol-relative URL or a fragment isn't a local file.
  return found.filter((ref) => ref !== "" && !/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(ref));
}

// The problems with the site in `siteDir`, as lines to print; empty when it passes.
export function checkSite(siteDir) {
  const problems = [];
  const configFile = path.join(siteDir, "wrangler.jsonc");
  const config = parseJsonc(readFileSync(configFile, "utf8"));
  const directory = config.assets?.directory;
  if (typeof directory !== "string") {
    return [`wrangler.jsonc: no assets directory (assets.directory)`];
  }
  const assets = path.resolve(siteDir, directory);
  if (!existsSync(assets) || !statSync(assets).isDirectory()) {
    return [`wrangler.jsonc: the assets directory "${directory}" is not a folder in the site`];
  }
  // Everything in the assets directory is served, so the config must sit outside it.
  if (!path.relative(assets, path.resolve(configFile)).startsWith("..")) {
    problems.push(`wrangler.jsonc: the assets directory "${directory}" contains the config, which it would serve`);
  }

  for (const file of walk(assets).filter((f) => /\.(html|css)$/.test(f))) {
    for (const ref of references(file)) {
      const local = decodeURI(ref.split(/[?#]/)[0]);
      const target = local.startsWith("/")
        ? path.join(assets, local)
        : path.resolve(path.dirname(file), local);
      const inside = target === assets || target.startsWith(assets + path.sep);
      if (!inside || !existsSync(target) || !statSync(target).isFile()) {
        problems.push(`${path.relative(siteDir, file)}: "${ref}" is not a file in the site`);
      }
    }
  }
  // The fonts are OFL-licensed, and the licence must travel with each one.
  for (const font of walk(siteDir).filter((f) => /\.(woff2?|ttf|otf)$/i.test(f))) {
    const licence = path.join(path.dirname(font), "OFL.txt");
    const licensed =
      existsSync(licence) && /SIL Open Font License/i.test(readFileSync(licence, "utf8"));
    if (!licensed) {
      problems.push(`${path.relative(siteDir, font)}: no OFL.txt with the SIL Open Font License beside it`);
    }
  }
  return problems;
}

export function main(argv) {
  const siteDir = argv[0] ? path.resolve(argv[0]) : siteRoot;
  const problems = checkSite(siteDir);
  for (const problem of problems) console.error(problem);
  if (problems.length > 0) {
    console.error(`${problems.length} site problem(s) in ${siteDir}.`);
    return 1;
  }
  console.log(`The site in ${siteDir} passes: its links resolve, its fonts are licensed, and its config is not served.`);
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  process.exitCode = main(process.argv.slice(2));
}

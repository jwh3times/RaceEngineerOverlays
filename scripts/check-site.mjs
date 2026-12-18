#!/usr/bin/env node
// Checks the landing site in `site/` (`site/README.md`) before Cloudflare serves it:
//
//   - every local reference in its assets names a file inside the assets directory, with its name
//     in the same case: `href` and `src` attributes and `url()` in HTML, `url()` and `@import` in
//     CSS, and module imports in JavaScript (which must be paths, not bare specifiers);
//   - every font file it serves has an `OFL.txt` beside it holding the SIL Open Font License;
//   - `wrangler.jsonc`'s assets directory is a folder in the site that does not contain the config,
//     so the config is never served.
//
//   node scripts/check-site.mjs [site folder]     # defaults to site/; CI's `agents` job runs it
//
// This script belongs to this repository; it is not one of the canonical jwh3times/skills scripts.

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const siteRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "site");

// `text` with each run outside a string passed through `outside`; strings, which may hold `//`
// or `,]`, are kept whole.
function outsideStrings(text, outside) {
  let out = "";
  let plain = "";
  for (let i = 0; i < text.length; i++) {
    if (text[i] !== '"') {
      plain += text[i];
      continue;
    }
    const start = i;
    for (i++; i < text.length && text[i] !== '"'; i++) if (text[i] === "\\") i++;
    out += outside(plain) + text.slice(start, i + 1);
    plain = "";
  }
  return out + outside(plain);
}

// The JSON in a `.jsonc` file: comments and trailing commas removed.
function parseJsonc(text) {
  let json = "";
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === '"') {
      const start = i;
      for (i++; i < text.length && text[i] !== '"'; i++) if (text[i] === "\\") i++;
      json += text.slice(start, i + 1);
    } else if (c === "/" && text[i + 1] === "/") {
      while (i < text.length && text[i] !== "\n") i++;
      json += "\n";
    } else if (c === "/" && text[i + 1] === "*") {
      i = text.indexOf("*/", i + 2);
      if (i === -1) throw new SyntaxError("an unclosed /* comment");
      i++;
    } else {
      json += c;
    }
  }
  return JSON.parse(outsideStrings(json, (plain) => plain.replace(/,(\s*[}\]])/g, "$1")));
}

// Every file under `dir`.
function walk(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name);
    return entry.isDirectory() ? walk(file) : [file];
  });
}

const CSS_URL = /url\(\s*(["']?)([^"')]+)\1\s*\)/g;
// An attribute's value, double-quoted, single-quoted or bare: one of groups 1 to 3.
const ATTRIBUTE = /\s(?:href|src)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/gi;
const CSS_IMPORT = /@import\s+(["'])([^"']+)\1/g;
const JS_IMPORT = /(?:\bfrom|\bimport)\s*(["'])([^"']+)\1/g;

// The references in an HTML, CSS or JavaScript file that may name a file of the site.
function references(file) {
  const text = readFileSync(file, "utf8");
  const values = (pattern) => [...text.matchAll(pattern)].map((m) => m[1] ?? m[2] ?? m[3]);
  const quoted = (pattern) => [...text.matchAll(pattern)].map((m) => m[2]);
  const found = file.endsWith(".js")
    ? quoted(JS_IMPORT)
    : file.endsWith(".css")
      ? [...quoted(CSS_URL), ...quoted(CSS_IMPORT)]
      : [...values(ATTRIBUTE), ...quoted(CSS_URL)];
  // A scheme (https:, mailto:, data:), a protocol-relative URL or a fragment isn't a local file.
  return found.filter((ref) => ref !== "" && !/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(ref));
}

// Whether `target`, inside `root`, is a file whose every name matches the disk's case: Windows and
// macOS find `Styles.css` for `styles.css`, Cloudflare doesn't.
function isFileExactly(root, target) {
  let dir = root;
  for (const name of path.relative(root, target).split(path.sep)) {
    if (!existsSync(dir) || !statSync(dir).isDirectory() || !readdirSync(dir).includes(name)) {
      return false;
    }
    dir = path.join(dir, name);
  }
  return statSync(dir).isFile();
}

// The problem with one reference in `file`, or null when it names a file of the site.
function referenceProblem(assets, file, ref) {
  const named = `"${ref}" is not a file in the site`;
  if (file.endsWith(".js") && !/^(?:\.{1,2})?\//.test(ref)) {
    return `"${ref}" is a bare module specifier, which a browser can't load: start it with ./ or /`;
  }
  let local;
  try {
    local = decodeURI(ref.split(/[?#]/)[0]);
  } catch {
    return `"${ref}" has a malformed % escape`;
  }
  const target = local.startsWith("/") ? path.join(assets, local) : path.resolve(path.dirname(file), local);
  const inside = target.startsWith(assets + path.sep);
  return inside && isFileExactly(assets, target) ? null : named;
}

// The problems with the site in `siteDir`, as lines to print; empty when it passes.
export function checkSite(siteDir) {
  const configFile = path.join(siteDir, "wrangler.jsonc");
  let config;
  try {
    config = parseJsonc(readFileSync(configFile, "utf8"));
  } catch (error) {
    return [`wrangler.jsonc: can't be read as JSON with comments: ${error.message}`];
  }
  const directory = config?.assets?.directory;
  if (typeof directory !== "string") {
    return [`wrangler.jsonc: no assets directory (assets.directory)`];
  }
  const site = path.resolve(siteDir);
  const assets = path.resolve(siteDir, directory);
  const inSite = assets === site || assets.startsWith(site + path.sep);
  if (!inSite || !existsSync(assets) || !statSync(assets).isDirectory()) {
    return [`wrangler.jsonc: the assets directory "${directory}" is not a folder in the site`];
  }
  const problems = [];
  // Everything in the assets directory is served, so the config must sit outside it.
  if (!path.relative(assets, path.resolve(configFile)).startsWith("..")) {
    problems.push(`wrangler.jsonc: the assets directory "${directory}" contains the config, which it would serve`);
  }

  const served = walk(assets);
  for (const file of served.filter((f) => /\.(html|css|js)$/.test(f))) {
    for (const ref of references(file)) {
      const problem = referenceProblem(assets, file, ref);
      if (problem) problems.push(`${path.relative(siteDir, file)}: ${problem}`);
    }
  }
  // The fonts are OFL-licensed, and the licence must travel with each one served.
  for (const font of served.filter((f) => /\.(woff2?|ttf|otf)$/i.test(f))) {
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

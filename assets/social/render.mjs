#!/usr/bin/env node
// Renders the images made from the brand kit with headless Microsoft Edge, and writes them:
//
//   - assets/social/github-preview.png   1280×640, the repository's social preview
//   - assets/social/og-image.png         1200×630, the landing site's og:image
//   - site/public/images/hero.webp       the landing page's hero, from the kit's clean plate
//
//   node assets/social/render.mjs
//
// The cards are `card.html`, screenshotted at each size; the WebP is encoded by `webp.html` on a
// canvas. Both load the kit and the site's fonts from a server this script runs on 127.0.0.1, so
// the canvas is never tainted by a file:// image. Set EDGE to Edge's path when it isn't the default.
// Needs only Node and Edge.

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const edge = process.env.EDGE ?? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css",
  ".js": "text/javascript",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
};

const CARDS = [
  { out: "assets/social/github-preview.png", width: 1280, height: 640 },
  { out: "assets/social/og-image.png", width: 1200, height: 630 },
];

const HERO = { out: "site/public/images/hero.webp", src: "/assets/brand/campaign/chase.png", width: 1600, quality: 0.72 };

// The folders the pages load from. Nothing else in the repository is served: the server is open to
// every local process while it runs, and tapes/ holds driver names.
const SERVED = ["assets", "site/public"].map((folder) => path.join(root, folder) + path.sep);

// The file a request names, or null when it isn't a file in a served folder.
function servedFile(url) {
  let local;
  try {
    local = path.join(root, decodeURIComponent(new URL(url, "http://x").pathname));
  } catch {
    return null;
  }
  const inside = SERVED.some((folder) => local.startsWith(folder));
  return inside && existsSync(local) && statSync(local).isFile() ? local : null;
}

// Serves the pages' files, read-only, to Edge.
function serve() {
  const server = createServer((request, response) => {
    const local = servedFile(request.url);
    if (!local) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { "Content-Type": TYPES[path.extname(local)] ?? "application/octet-stream" });
    response.end(readFileSync(local));
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server)));
}

// How long one Edge run may take before it is stopped: `--virtual-time-budget` asks for 8 s.
const EDGE_TIMEOUT_MS = 60_000;

// Edge, headless, in a throwaway profile; returns its stdout.
async function runEdge(args) {
  const profile = mkdtempSync(path.join(tmpdir(), "reo-edge-"));
  try {
    // spawnSync would block the event loop, and with it the server Edge is loading from.
    return await new Promise((resolve, reject) => {
      const child = spawn(edge, [
        "--headless=new",
        "--disable-gpu",
        "--hide-scrollbars",
        "--no-first-run",
        "--force-device-scale-factor=1",
        `--user-data-dir=${profile}`,
        "--virtual-time-budget=8000",
        ...args,
      ], { stdio: ["ignore", "pipe", "ignore"] }); // Edge's stderr is chatty; an unread pipe stalls it.
      let out = "";
      const timer = setTimeout(() => {
        child.kill();
        reject(new Error(`Edge took more than ${EDGE_TIMEOUT_MS / 1000} s: ${args.at(-1)}`));
      }, EDGE_TIMEOUT_MS);
      child.stdout.on("data", (chunk) => (out += chunk));
      child.on("error", (error) => {
        clearTimeout(timer);
        reject(error);
      });
      child.on("close", (code) => {
        clearTimeout(timer);
        if (code === 0) resolve(out);
        else reject(new Error(`Edge exited with ${code}`));
      });
    });
  } finally {
    // Edge's helper processes can hold the profile for a moment after it exits.
    rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
}

// The width and height in a PNG's IHDR chunk.
function pngSize(file) {
  const bytes = readFileSync(file);
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

async function main() {
  if (!existsSync(edge)) throw new Error(`Edge not found at ${edge}; set EDGE to its path.`);
  const server = await serve();
  const base = `http://127.0.0.1:${server.address().port}`;
  try {
    for (const card of CARDS) {
      const out = path.join(root, card.out);
      await runEdge([`--window-size=${card.width},${card.height}`, `--screenshot=${out}`, `${base}/assets/social/card.html`]);
      const size = pngSize(out);
      if (size.width !== card.width || size.height !== card.height) {
        throw new Error(`${card.out} is ${size.width}×${size.height}, not ${card.width}×${card.height}`);
      }
      console.log(`${card.out}: ${card.width}×${card.height}, ${readFileSync(out).length} bytes`);
    }

    const query = new URLSearchParams({ src: HERO.src, width: String(HERO.width), quality: String(HERO.quality) });
    const dom = await runEdge(["--dump-dom", `${base}/assets/social/webp.html?${query}`]);
    const match = /data:image\/webp;base64,([A-Za-z0-9+/=]+)/.exec(dom);
    if (!match) throw new Error(`no WebP from webp.html: ${/<pre id="out">([^<]*)/.exec(dom)?.[1] ?? dom.slice(0, 200)}`);
    const webp = Buffer.from(match[1], "base64");
    if (webp.toString("latin1", 0, 4) !== "RIFF" || webp.toString("latin1", 8, 12) !== "WEBP") {
      throw new Error("webp.html returned something that is not a WebP");
    }
    writeFileSync(path.join(root, HERO.out), webp);
    console.log(`${HERO.out}: ${HERO.width} px wide, ${webp.length} bytes`);
  } finally {
    server.close();
  }
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});

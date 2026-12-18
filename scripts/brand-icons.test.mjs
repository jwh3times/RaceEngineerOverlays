// The committed icon set in assets/brand/ is exactly what render-icon.mjs draws: every PNG, and
// every frame of favicon.ico, pixel for pixel. Regenerate with `node assets/brand/render-icon.mjs`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { inflateSync } from "node:zlib";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import {
  render,
  designFor,
  FILES,
  ICO_FRAMES,
} from "../assets/brand/render-icon.mjs";

const brand = join(dirname(fileURLToPath(import.meta.url)), "..", "assets", "brand");

// Decodes an 8-bit RGBA, non-interlaced PNG to its width, height and pixels.
function decodePng(buf) {
  assert.ok(buf.subarray(0, 8).equals(Buffer.from("\x89PNG\r\n\x1a\n", "latin1")), "PNG signature");
  let width;
  let height;
  const idat = [];
  for (let p = 8; p < buf.length; ) {
    const len = buf.readUInt32BE(p);
    const type = buf.toString("ascii", p + 4, p + 8);
    const data = buf.subarray(p + 8, p + 8 + len);
    if (type === "IHDR") {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      assert.deepEqual([...data.subarray(8, 13)], [8, 6, 0, 0, 0], "8-bit RGBA, not interlaced");
    } else if (type === "IDAT") {
      idat.push(data);
    }
    p += 12 + len;
  }
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * 4;
  const out = Buffer.alloc(height * stride);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const o = y * stride + x;
      const a = x >= 4 ? out[o - 4] : 0;
      const b = y > 0 ? out[o - stride] : 0;
      const c = x >= 4 && y > 0 ? out[o - stride - 4] : 0;
      let v = line[x];
      if (filter === 1) v += a;
      else if (filter === 2) v += b;
      else if (filter === 3) v += (a + b) >> 1;
      else if (filter === 4) {
        const p = a + b - c;
        const pa = Math.abs(p - a);
        const pb = Math.abs(p - b);
        const pc = Math.abs(p - c);
        v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      } else assert.equal(filter, 0, `filter type ${filter}`);
      out[o] = v & 0xff;
    }
  }
  return { width, height, pixels: out };
}

// The first pixel where `actual` differs from `expected`, for a readable failure.
function firstDifference(actual, expected, size) {
  for (let i = 0; i < expected.length; i += 4) {
    if (!actual.subarray(i, i + 4).equals(expected.subarray(i, i + 4))) {
      const at = i / 4;
      return `pixel (${at % size}, ${Math.floor(at / size)}) is ${[...actual.subarray(i, i + 4)]}, the renderer draws ${[...expected.subarray(i, i + 4)]}`;
    }
  }
  return null;
}

const drawn = new Map();
function drawnAt(size, design) {
  const key = `${design}-${size}`;
  if (!drawn.has(key)) drawn.set(key, render(size, design));
  return drawn.get(key);
}

function assertDrawn(label, png, size, design) {
  const { width, height, pixels } = decodePng(png);
  assert.deepEqual([width, height], [size, size], `${label} is ${size} px square`);
  const diff = firstDifference(pixels, drawnAt(size, design), size);
  assert.equal(diff, null, `${label}: ${diff}; regenerate with node assets/brand/render-icon.mjs`);
}

test("the set holds the kit's sizes, the optical cut up to 32 px", () => {
  const sizes = (prefix) =>
    FILES.filter((f) => f.name.startsWith(prefix)).map((f) => f.size);
  assert.deepEqual(sizes("favicon-"), [16, 20, 24, 28, 32, 512]);
  assert.deepEqual(
    sizes("icon-"),
    [36, 40, 48, 64, 72, 96, 120, 128, 144, 152, 167, 180, 192, 256, 384, 512, 1024],
  );
  assert.deepEqual(ICO_FRAMES, [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256]);
  assert.equal(designFor(32), "optical");
  assert.equal(designFor(36), "detailed");
});

test("the brand folder holds exactly the set's PNGs", () => {
  const committed = readdirSync(brand)
    .filter((name) => /^(favicon|icon)-\d+\.png$/.test(name))
    .sort();
  assert.deepEqual(committed, FILES.map((f) => f.name).sort());
});

for (const { name, size, design } of FILES) {
  test(`${name} is what the renderer draws`, () => {
    assertDrawn(name, readFileSync(join(brand, name)), size, design);
  });
}

test("every frame of favicon.ico is what the renderer draws", () => {
  const ico = readFileSync(join(brand, "favicon.ico"));
  assert.equal(ico.readUInt16LE(0), 0, "reserved");
  assert.equal(ico.readUInt16LE(2), 1, "type: icon");
  const count = ico.readUInt16LE(4);
  const sizes = [];
  for (let i = 0; i < count; i++) {
    const entry = 6 + 16 * i;
    const size = ico[entry] || 256;
    assert.equal(ico[entry + 1] || 256, size, `frame ${i} is square`);
    const len = ico.readUInt32LE(entry + 8);
    const offset = ico.readUInt32LE(entry + 12);
    assertDrawn(`favicon.ico frame ${size}`, ico.subarray(offset, offset + len), size, designFor(size));
    sizes.push(size);
  }
  assert.deepEqual(sizes, ICO_FRAMES);
});

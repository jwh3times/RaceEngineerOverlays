// Renders the reo icon set (the PNG and ICO files beside it), with no dependencies.
//
//   node assets/brand/render-icon.mjs [out-dir]   # default: this folder
//
// The mark is identity 1.0's three timing rows: two ice rows and a lime row of a leading chip and
// a bar, slanted, on a rounded carbon tile. Two designs share one 16-unit grid and differ only in
// where the slanted edges fall. The optical cut (favicon.svg) moves them half a unit so that every
// edge lands on a pixel boundary at 16 px, and draws every size up to 32 px. The detailed design
// (icon.svg) draws every size above. Change an SVG, change its shapes here.
//
// Imported, it draws in memory: `render(size, design)` gives a size's RGBA pixels, and `FILES` and
// `ICO_FRAMES` say what the set holds. `scripts/brand-icons.test.mjs` checks the committed files
// against it.
import { deflateSync, crc32 } from "node:zlib";
import { writeFileSync, mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const CARBON = [0x09, 0x0f, 0x15];
const ICE = [0xf4, 0xf8, 0xfc];
const PULSE = [0xd1, 0xff, 0x38];

// The tile: the whole 16-unit grid with corners of radius 3.5.
const TILE = 16;
const TILE_RADIUS = 3.5;

// The rows, in the SVGs' coordinates: each design's paths sit in a group translated by (1.5, 3).
// A row is a parallelogram with a flat top and bottom, given by its top-left and top-right x, the
// top and bottom y, and how far its bottom edge sits left of its top edge.
const OFFSET = [1.5, 3];
function row(x0, x1, y0, y1, lean) {
  return [
    [x0, y0],
    [x1, y0],
    [x1 - lean, y1],
    [x0 - lean, y1],
  ].map(([x, y]) => [x + OFFSET[0], y + OFFSET[1]]);
}

// favicon.svg: M5.5 0H13.5L12.5 2H4.5Z M.5 8H8.5L7.5 10H-.5Z, then M2.5 3H5.5L3.5 7H.5Z
// M6.5 3H13.5L11.5 7H4.5Z.
// icon.svg: M5 0H13L12 2H4Z M1 8H9L8 10H0Z, then M2 3H5L3 7H0Z M6 3H13L11 7H4Z.
const DESIGNS = {
  optical: [
    { color: ICE, shape: row(5.5, 13.5, 0, 2, 1) },
    { color: ICE, shape: row(0.5, 8.5, 8, 10, 1) },
    { color: PULSE, shape: row(2.5, 5.5, 3, 7, 2) },
    { color: PULSE, shape: row(6.5, 13.5, 3, 7, 2) },
  ],
  detailed: [
    { color: ICE, shape: row(5, 13, 0, 2, 1) },
    { color: ICE, shape: row(1, 9, 8, 10, 1) },
    { color: PULSE, shape: row(2, 5, 3, 7, 2) },
    { color: PULSE, shape: row(6, 13, 3, 7, 2) },
  ],
};

/** The design that draws `size` px: the optical cut up to 32 px, the detailed design above. */
export function designFor(size) {
  return size <= 32 ? "optical" : "detailed";
}

// Signed distance to a rounded rectangle given by its top-left corner, size and radius.
function sdRoundRect(x, y, rx, ry, w, h, r) {
  const qx = Math.abs(x - (rx + w / 2)) - w / 2 + r;
  const qy = Math.abs(y - (ry + h / 2)) - h / 2 + r;
  const ox = Math.max(qx, 0);
  const oy = Math.max(qy, 0);
  return Math.hypot(ox, oy) + Math.min(Math.max(qx, qy), 0) - r;
}

// Whether (x, y) is inside the polygon, by the even-odd rule the SVGs fill with.
function inside(x, y, polygon) {
  let hit = false;
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const [xi, yi] = polygon[i];
    const [xj, yj] = polygon[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
}

// The colour at one point of the grid, or null outside the tile (transparent).
function sample(shapes, x, y) {
  if (sdRoundRect(x, y, 0, 0, TILE, TILE, TILE_RADIUS) > 0) return null;
  for (const { color, shape } of shapes) {
    if (inside(x, y, shape)) return color;
  }
  return CARBON;
}

// A row's edges as half-planes: unit normal (nx, ny) pointing out and offset c, so that
// nx * x + ny * y - c is the signed distance to the edge's line, positive outside.
function halfPlanes(polygon) {
  const cx = polygon.reduce((s, [x]) => s + x, 0) / polygon.length;
  const cy = polygon.reduce((s, [, y]) => s + y, 0) / polygon.length;
  return polygon.map(([ax, ay], i) => {
    const [bx, by] = polygon[(i + 1) % polygon.length];
    const len = Math.hypot(bx - ax, by - ay);
    let nx = (by - ay) / len;
    let ny = -(bx - ax) / len;
    if (nx * (cx - ax) + ny * (cy - ay) > 0) [nx, ny] = [-nx, -ny];
    return [nx, ny, nx * ax + ny * ay];
  });
}

// The colour of every point within `h` of (x, y) when they all share one (null for transparent),
// or undefined when they may not. A row is convex, so its farthest edge line bounds the distance.
function uniform(shapes, planes, x, y, h) {
  const tile = sdRoundRect(x, y, 0, 0, TILE, TILE, TILE_RADIUS);
  if (tile > h) return null;
  if (tile >= -h) return undefined;
  for (let s = 0; s < shapes.length; s++) {
    let d = -Infinity;
    for (const [nx, ny, c] of planes[s]) d = Math.max(d, nx * x + ny * y - c);
    if (d < -h) return shapes[s].color;
    if (d <= h) return undefined;
  }
  return CARBON;
}

/**
 * The icon at `size` px in `design` ("optical" or "detailed", default the one `designFor` picks):
 * RGBA pixels, row by row. Each pixel is the average of a 16-by-16 grid of samples; a pixel that
 * lies wholly in one colour takes it without sampling, which gives the same result.
 */
export function render(size, design = designFor(size)) {
  const shapes = DESIGNS[design];
  if (!shapes) throw new Error(`unknown design ${design}`);
  const planes = shapes.map(({ shape }) => halfPlanes(shape));
  const n = 16;
  const px = Buffer.alloc(size * size * 4);
  const k = TILE / size;
  const h = (k * Math.SQRT2) / 2; // from a pixel's centre to its corner
  for (let py = 0; py < size; py++) {
    for (let pxi = 0; pxi < size; pxi++) {
      const o = (py * size + pxi) * 4;
      const whole = uniform(shapes, planes, (pxi + 0.5) * k, (py + 0.5) * k, h);
      if (whole !== undefined) {
        if (whole) {
          px[o] = whole[0];
          px[o + 1] = whole[1];
          px[o + 2] = whole[2];
          px[o + 3] = 255;
        }
        continue;
      }
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let j = 0; j < n; j++) {
        for (let i = 0; i < n; i++) {
          const c = sample(shapes, (pxi + (i + 0.5) / n) * k, (py + (j + 0.5) / n) * k);
          if (c) {
            r += c[0];
            g += c[1];
            b += c[2];
            a++;
          }
        }
      }
      if (a) {
        px[o] = Math.round(r / a);
        px[o + 1] = Math.round(g / a);
        px[o + 2] = Math.round(b / a);
      }
      px[o + 3] = Math.round((255 * a) / (n * n));
    }
  }
  return px;
}

/** Every PNG in the set: its file name, size and design. */
export const FILES = [
  ...[16, 20, 24, 28, 32].map((size) => ({ name: `favicon-${size}.png`, size, design: "optical" })),
  // The optical cut at 512 px, for a page or tool that scales the small icon itself.
  { name: "favicon-512.png", size: 512, design: "optical" },
  ...[36, 40, 48, 64, 72, 96, 120, 128, 144, 152, 167, 180, 192, 256, 384, 512, 1024].map(
    (size) => ({ name: `icon-${size}.png`, size, design: "detailed" }),
  ),
];

/** The sizes in `favicon.ico`, each drawn by the design `designFor` picks. */
export const ICO_FRAMES = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td) >>> 0);
  return Buffer.concat([len, td, crc]);
}

/** A PNG file of `size`-by-`size` RGBA pixels. */
export function png(size, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // colour type: RGBA
  const stride = size * 4 + 1;
  const raw = Buffer.alloc(size * stride);
  for (let y = 0; y < size; y++) {
    raw[y * stride] = 0; // filter: none
    rgba.copy(raw, y * stride + 1, y * size * 4, (y + 1) * size * 4);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

// ICO with PNG-compressed entries (supported since Windows Vista).
function ico(entries) {
  const head = Buffer.alloc(6 + 16 * entries.length);
  head.writeUInt16LE(0, 0);
  head.writeUInt16LE(1, 2); // type: icon
  head.writeUInt16LE(entries.length, 4);
  let offset = head.length;
  entries.forEach(({ size, data }, i) => {
    const e = 6 + 16 * i;
    head[e] = size >= 256 ? 0 : size;
    head[e + 1] = size >= 256 ? 0 : size;
    head.writeUInt16LE(1, e + 4); // planes
    head.writeUInt16LE(32, e + 6); // bits per pixel
    head.writeUInt32LE(data.length, e + 8);
    head.writeUInt32LE(offset, e + 12);
    offset += data.length;
  });
  return Buffer.concat([head, ...entries.map((x) => x.data)]);
}

/** Writes the whole set into `out`, and returns the names written. */
export function writeSet(out) {
  mkdirSync(out, { recursive: true });
  const cache = new Map();
  const draw = (size, design) => {
    const key = `${design}-${size}`;
    if (!cache.has(key)) cache.set(key, png(size, render(size, design)));
    return cache.get(key);
  };
  const written = [];
  for (const { name, size, design } of FILES) {
    writeFileSync(join(out, name), draw(size, design));
    written.push(name);
  }
  const frames = ICO_FRAMES.map((size) => ({ size, data: draw(size, designFor(size)) }));
  writeFileSync(join(out, "favicon.ico"), ico(frames));
  written.push("favicon.ico");
  return written;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const out = process.argv[2] ?? dirname(fileURLToPath(import.meta.url));
  console.log(`wrote ${writeSet(out).join(", ")} to ${out}`);
}

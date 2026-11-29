// Renders the reo icon to the PNG and ICO files beside it, with no dependencies.
//
//   node assets/brand/render-icon.mjs [out-dir]   # default: this folder
//
// The shapes here mirror the two SVGs: sampleLarge is icon.svg (32-unit grid) and sampleSmall is
// favicon.svg (16-unit grid, every edge on a whole pixel). Change an SVG, change its sampler.
import { deflateSync, crc32 } from "node:zlib";
import { writeFileSync, mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const out = process.argv[2] ?? dirname(fileURLToPath(import.meta.url));
mkdirSync(out, { recursive: true });

const GROUND = [0x12, 0x16, 0x1b];
const WHITE = [0xf4, 0xf6, 0xf8];
const ACCENT = [0xff, 0xb0, 0x20];

// Signed distance to a rounded rectangle given by its top-left corner, size and radius.
function sdRoundRect(x, y, rx, ry, w, h, r) {
  const qx = Math.abs(x - (rx + w / 2)) - w / 2 + r;
  const qy = Math.abs(y - (ry + h / 2)) - h / 2 + r;
  const ox = Math.max(qx, 0);
  const oy = Math.max(qy, 0);
  return Math.hypot(ox, oy) + Math.min(Math.max(qx, qy), 0) - r;
}

// Distance to the horizontal segment (x0..x1, y0), for a round-capped stroke.
function dSegH(x, y, x0, x1, y0) {
  const cx = Math.min(Math.max(x, x0), x1);
  return Math.hypot(x - cx, y - y0);
}

// icon.svg: the colour at one sample point, or null outside the tile (transparent).
function sampleLarge(x, y) {
  if (sdRoundRect(x, y, 0, 0, 32, 32, 7) > 0) return null;
  let c = GROUND;
  if (Math.abs(sdRoundRect(x, y, 5, 6.5, 15, 12, 2.5)) <= 1.3) c = WHITE; // back pane outline
  const front = sdRoundRect(x, y, 11, 12.5, 16, 13, 2.5);
  if (front <= 0) c = ACCENT; // front pane fill
  if (Math.abs(front) <= 1) c = GROUND; // front pane knockout stroke
  if (dSegH(x, y, 14.5, 23.5, 19) <= 1.2) c = GROUND; // row line
  return c;
}

// favicon.svg: heavier back-pane outline, a 1 px knockout, and no row line in the front pane.
function sampleSmall(x, y) {
  if (sdRoundRect(x, y, 0, 0, 16, 16, 3.5) > 0) return null;
  let c = GROUND;
  if (Math.abs(sdRoundRect(x, y, 2, 3, 8, 7, 1.5)) <= 1) c = WHITE; // back pane, 2 px outline
  if (sdRoundRect(x, y, 5, 6, 10, 9, 2) <= 0) c = GROUND; // knockout
  if (sdRoundRect(x, y, 6, 7, 8, 7, 1.5) <= 0) c = ACCENT; // front pane
  return c;
}

// RGBA pixels at `size`, each pixel the average of an n-by-n grid of samples.
function render(size, small) {
  const n = size <= 64 ? 8 : size <= 256 ? 4 : 2;
  const px = Buffer.alloc(size * size * 4);
  const k = (small ? 16 : 32) / size;
  const sample = small ? sampleSmall : sampleLarge;
  for (let py = 0; py < size; py++) {
    for (let pxi = 0; pxi < size; pxi++) {
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let j = 0; j < n; j++) {
        for (let i = 0; i < n; i++) {
          const c = sample((pxi + (i + 0.5) / n) * k, (py + (j + 0.5) / n) * k);
          if (c) {
            r += c[0];
            g += c[1];
            b += c[2];
            a++;
          }
        }
      }
      const o = (py * size + pxi) * 4;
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

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td) >>> 0);
  return Buffer.concat([len, td, crc]);
}

function png(size, rgba) {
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

const written = [];
function emit(name, data) {
  writeFileSync(join(out, name), data);
  written.push(name);
}

const large = {};
for (const size of [48, 180, 192, 256, 512, 1024]) {
  large[size] = png(size, render(size, false));
  emit(`icon-${size}.png`, large[size]);
}
const small = {};
for (const size of [16, 32, 512]) {
  small[size] = png(size, render(size, true));
  emit(`favicon-${size}.png`, small[size]);
}
// 16 and 32 (a 16 px icon at 200% scaling) use the small version; 48 and 256 the detailed one.
emit(
  "favicon.ico",
  ico([
    { size: 16, data: small[16] },
    { size: 32, data: small[32] },
    { size: 48, data: large[48] },
    { size: 256, data: large[256] },
  ]),
);
console.log(`wrote ${written.join(", ")} to ${out}`);

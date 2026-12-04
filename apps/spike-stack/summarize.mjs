// PROTOTYPE (wayfinder ticket #28): summarize measure-live.ps1 runs.
//   node apps/spike-stack/summarize.mjs <results dir> [<results dir> ...]
//
// Reports each configuration against the no-overlay baselines and against the budget targets in
// map #21 (unvalidated: frame time indistinguishable from the baselines, CPU under 10 % of one
// core, a soft target of about 500 MB private). It gives no verdict: the targets are guesses until
// these numbers say what is attainable.
//
// Runs whose files are numbered in run order (01-baseline, 02-native-per-widget, ...) compare each
// configuration with the baselines either side of it: "+0.31" is the frame-time difference from
// their mean, marked "^" when above both or "v" when below both. Older runs, unnumbered, compare
// with the range of all their baselines. A configuration whose widgets changed fewer than
// MIN_UPDATES times is marked INVALID: it measured idle overlays.
//
// "shown/s" is the spike's own count of frames with new content that went to the screen (native:
// ticks presented; WebView2: frames each page painted an update in), against the sim's ticks/s.
// "overlay presents" is PresentMon's view of the overlay processes' own presents, when the run
// recorded them: per process, the swap chains seen and the frames displayed per second per chain.
import { readFileSync, readdirSync, existsSync } from "node:fs";
import { join, basename } from "node:path";

const CPU_TARGET_PCT = 10;
const MEMORY_TARGET_MB = 500;
const MIN_UPDATES = 100;
const SIM = "iracingsim64dx11.exe";

const dirs = process.argv.slice(2);
if (!dirs.length) throw new Error("usage: node summarize.mjs <results dir> [<results dir> ...]");

const pct = (sorted, p) => sorted[Math.min(sorted.length - 1, Math.floor((sorted.length - 1) * p))];
const avg = (xs) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : NaN);

function frames(csvPath) {
  const lines = readFileSync(csvPath, "utf8").replace(/^﻿/, "").split(/\r?\n/).filter(Boolean);
  const head = lines[0].split(",");
  const col = (n) => head.indexOf(n);
  const first = (...names) => names.map(col).find((i) => i >= 0) ?? -1;
  // PresentMon 2.5+ writes MsBetweenPresents and MsGPUBusy; earlier 2.x wrote FrameTime and
  // GPUBusy; 1.x wrote MsBetweenPresents and MsGPUActive.
  const ft = first("FrameTime", "MsBetweenPresents");
  const gpu = first("MsGPUBusy", "GPUBusy", "MsGPUActive");
  const mode = col("PresentMode");
  const app = col("Application");
  const chain = col("SwapChainAddress");
  const at = first("TimeInMs", "TimeInSeconds");
  const shownCol = col("MsUntilDisplayed");
  if (ft < 0) throw new Error(`no frame-time column in ${csvPath}`);
  const times = [], gpus = [], modes = new Map(), others = new Map();
  let t0 = Infinity, t1 = -Infinity;
  for (const l of lines.slice(1)) {
    const f = l.split(",");
    const when = Number(f[at]);
    if (Number.isFinite(when)) {
      t0 = Math.min(t0, when);
      t1 = Math.max(t1, when);
    }
    const name = app >= 0 ? f[app].toLowerCase() : SIM;
    if (name !== SIM) {
      const o = others.get(name) ?? { chains: new Set(), presents: 0, displayed: 0 };
      o.chains.add(f[chain]);
      o.presents++;
      if (shownCol >= 0 && f[shownCol] !== "NA") o.displayed++;
      others.set(name, o);
      continue;
    }
    const t = Number(f[ft]);
    if (!Number.isFinite(t) || t <= 0) continue;
    times.push(t);
    if (gpu >= 0 && Number.isFinite(Number(f[gpu]))) gpus.push(Number(f[gpu]));
    if (mode >= 0) modes.set(f[mode], (modes.get(f[mode]) ?? 0) + 1);
  }
  const secs = (t1 - t0) / (head[at] === "TimeInMs" ? 1000 : 1);
  const s = [...times].sort((a, b) => a - b);
  const mean = avg(times);
  const top = [...modes].sort((a, b) => b[1] - a[1]).map(([m, n]) => `${m} ${((100 * n) / times.length).toFixed(0)}%`).join("; ");
  const overlay = [...others]
    .map(([name, o]) => `${name.replace(/\.exe$/, "")}: ${o.chains.size} chains, ${(o.displayed / o.chains.size / secs).toFixed(1)}/s shown per chain`)
    .join("; ");
  return { n: times.length, fps: 1000 / mean, mean, p99: pct(s, 0.99), p999: pct(s, 0.999), gpu: avg(gpus), modes: top, overlay };
}

function spike(txtPath) {
  if (!existsSync(txtPath)) return null;
  const t = readFileSync(txtPath, "utf8");
  const num = (re, i = 1) => {
    const m = t.match(re);
    return m ? Number(m[i]) : NaN;
  };
  const prio = t.match(/highest class in tree (\S+), processes outside the job (.+?)\r?$/m);
  const pages = t.match(/pages ready (\d+) of (\d+)/);
  return {
    workload: t.match(/workload=(\w+)/)?.[1] ?? "?",
    cpu: num(/cpu \(whole tree\)\s+([\d.]+)%/),
    priv: num(/private [\d.]+ MB \(peak ([\d.]+)\)/),
    ws: num(/working set [\d.]+ MB \(peak ([\d.]+)\)/),
    procs: num(/(\d+) processes\r?\n/),
    updates: num(/updates\/widget\s+(\d+)/),
    shown: num(/shown\s+([\d.]+) frames\/s/),
    ticks: num(/sim ticks ([\d.]+)\/s/),
    freshP99: num(/tick->drawn\s+mean \d+ us\s+p50 \d+\s+p99 (\d+)/),
    offTrack: num(/ticks (\d+), with no Relative rows (\d+)/, 2) / num(/ticks (\d+), with no Relative rows/),
    prio: prio?.[1] ?? "?",
    outside: prio?.[2] ?? "?",
    pages: pages ? `${pages[1]}/${pages[2]}` : "",
  };
}

const fmt = (v, d = 1) => (Number.isFinite(v) ? v.toFixed(d) : "n/a");
const signed = (v) => (Number.isFinite(v) ? `${v >= 0 ? "+" : ""}${v.toFixed(2)}` : "n/a");

for (const dir of dirs) {
  const csvs = readdirSync(dir).filter((f) => f.endsWith(".csv")).sort();
  const runs = csvs.map((f) => ({ name: f.replace(/\.csv$/, ""), ...frames(join(dir, f)) }));
  const isBase = (r) => /(^|-)baseline/.test(r.name);
  const ordered = runs.every((r) => /^\d+-/.test(r.name));
  const base = runs.filter(isBase);

  // The baselines a configuration is compared with: either side of it, or all of them.
  const around = (i) => {
    if (!ordered) return base;
    const before = runs.slice(0, i).reverse().find(isBase);
    const after = runs.slice(i + 1).find(isBase);
    return [before, after].filter(Boolean);
  };
  const versus = (v, bs, key) => {
    const xs = bs.map((b) => b[key]);
    const d = v - avg(xs);
    const m = v > Math.max(...xs) ? " ^" : v < Math.min(...xs) ? " v" : "";
    return `${v.toFixed(2)} (${signed(d)}${m})`;
  };

  console.log(`\n### ${basename(dir)}\n`);
  console.log(
    `${ordered ? "Each configuration against the baselines either side of it" : "Each configuration against the range of all baselines"}. ` +
      `Baselines: mean ${base.map((b) => b.mean.toFixed(2)).join(", ")} ms. Targets: CPU ${CPU_TARGET_PCT} % of one core, memory ${MEMORY_TARGET_MB} MB private.\n`,
  );
  console.log(
    "| config | workload | updates/widget | shown/s of ticks/s | overlay presents (PresentMon) | sim fps | frame ms mean | p99 | p99.9 | sim GPU busy ms | CPU % of a core (of target) | private MB (of target) | working set MB | procs | highest priority | outside job | pages ready | tick->drawn p99 us | off track | sim present mode |",
  );
  console.log("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
  runs.forEach((r, i) => {
    const s = spike(join(dir, r.name + ".txt"));
    if (isBase(r) || !s) {
      console.log(
        `| ${r.name} | | | | ${r.overlay} | ${r.fps.toFixed(1)} | ${r.mean.toFixed(2)} | ${r.p99.toFixed(2)} | ${r.p999.toFixed(2)} | ${fmt(r.gpu, 2)} | | | | | | | | | | ${r.modes} |`,
      );
      return;
    }
    const bs = around(i);
    const updates = Number.isFinite(s.updates) ? (s.updates < MIN_UPDATES ? `${s.updates} INVALID` : `${s.updates}`) : "n/a";
    console.log(
      `| ${r.name} | ${s.workload} | ${updates} | ${fmt(s.shown)} of ${fmt(s.ticks)} | ${r.overlay} | ${r.fps.toFixed(1)} | ` +
        `${versus(r.mean, bs, "mean")} | ${versus(r.p99, bs, "p99")} | ${versus(r.p999, bs, "p999")} | ${versus(r.gpu, bs, "gpu")} | ` +
        `${fmt(s.cpu, 2)} (${fmt((100 * s.cpu) / CPU_TARGET_PCT, 0)} %) | ${fmt(s.priv)} (${fmt((100 * s.priv) / MEMORY_TARGET_MB, 0)} %) | ` +
        `${fmt(s.ws)} | ${fmt(s.procs, 0)} | ${s.prio} | ${s.outside} | ${s.pages} | ${fmt(s.freshP99, 0)} | ${fmt(100 * s.offTrack, 1)} % | ${r.modes} |`,
    );
  });
}

// PROTOTYPE (wayfinder ticket #28): summarize measure-live.ps1 runs.
//   node apps/spike-stack/summarize.mjs <results dir> [<results dir> ...]
//
// Reports each configuration against its run's no-overlay baselines and against the budget
// targets in map #21 (unvalidated: frame time indistinguishable from the baselines, CPU under 10 %
// of one core, a soft target of about 500 MB private). It gives no verdict: the targets are guesses
// until these numbers say what is attainable. A frame-time figure outside the baselines' range is
// marked "^" (above) or "v" (below). A run whose widgets changed fewer than MIN_UPDATES times is
// marked INVALID: it measured idle overlays.
import { readFileSync, readdirSync, existsSync } from "node:fs";
import { join, basename } from "node:path";

const CPU_TARGET_PCT = 10;
const MEMORY_TARGET_MB = 500;
const MIN_UPDATES = 100;

const dirs = process.argv.slice(2);
if (!dirs.length) throw new Error("usage: node summarize.mjs <results dir> [<results dir> ...]");

const pct = (sorted, p) => sorted[Math.min(sorted.length - 1, Math.floor((sorted.length - 1) * p))];

function frames(csvPath) {
  const lines = readFileSync(csvPath, "utf8").split(/\r?\n/).filter(Boolean);
  const head = lines[0].split(",");
  const col = (n) => head.indexOf(n);
  const first = (...names) => names.map(col).find((i) => i >= 0) ?? -1;
  // PresentMon 2.5+ writes MsBetweenPresents and MsGPUBusy; earlier 2.x wrote FrameTime and
  // GPUBusy; 1.x wrote MsBetweenPresents and MsGPUActive.
  const ft = first("FrameTime", "MsBetweenPresents");
  const gpu = first("MsGPUBusy", "GPUBusy", "MsGPUActive");
  const mode = col("PresentMode");
  if (ft < 0) throw new Error(`no frame-time column in ${csvPath}`);
  const times = [], gpus = [], modes = new Map();
  for (const l of lines.slice(1)) {
    const f = l.split(",");
    const t = Number(f[ft]);
    if (!Number.isFinite(t) || t <= 0) continue;
    times.push(t);
    if (gpu >= 0 && Number.isFinite(Number(f[gpu]))) gpus.push(Number(f[gpu]));
    if (mode >= 0) modes.set(f[mode], (modes.get(f[mode]) ?? 0) + 1);
  }
  const s = [...times].sort((a, b) => a - b);
  const mean = times.reduce((a, b) => a + b, 0) / times.length;
  const g = gpus.length ? gpus.reduce((a, b) => a + b, 0) / gpus.length : NaN;
  const top = [...modes].sort((a, b) => b[1] - a[1]).map(([m, n]) => `${m} ${((100 * n) / times.length).toFixed(0)}%`).join("; ");
  return { n: times.length, fps: 1000 / mean, mean, p99: pct(s, 0.99), p999: pct(s, 0.999), gpu: g, modes: top };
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
    freshP99: num(/tick->drawn\s+mean \d+ us\s+p50 \d+\s+p99 (\d+)/),
    prio: prio?.[1] ?? "?",
    outside: prio?.[2] ?? "?",
    pages: pages ? `${pages[1]}/${pages[2]}` : "",
  };
}

const range = (xs) => [Math.min(...xs), Math.max(...xs)];
const mark = (v, [lo, hi]) => `${v.toFixed(2)}${v > hi ? " ^" : v < lo ? " v" : ""}`;
const fmt = (v, d = 1) => (Number.isFinite(v) ? v.toFixed(d) : "n/a");

for (const dir of dirs) {
  const csvs = readdirSync(dir).filter((f) => f.endsWith(".csv")).sort();
  const runs = csvs.map((f) => ({ name: f.replace(/\.csv$/, ""), ...frames(join(dir, f)) }));
  const base = runs.filter((r) => r.name.startsWith("baseline"));
  const meanR = range(base.map((r) => r.mean));
  const p99R = range(base.map((r) => r.p99));
  const p999R = range(base.map((r) => r.p999));

  console.log(`\n### ${basename(dir)}\n`);
  console.log(
    `Baselines (no overlay): mean ${meanR[0].toFixed(2)}-${meanR[1].toFixed(2)} ms, p99 ${p99R[0].toFixed(2)}-${p99R[1].toFixed(2)} ms, ` +
      `p99.9 ${p999R[0].toFixed(2)}-${p999R[1].toFixed(2)} ms. Targets: CPU ${CPU_TARGET_PCT} % of one core, memory ${MEMORY_TARGET_MB} MB private.\n`,
  );
  console.log(
    "| config | workload | updates/widget | sim fps | frame ms mean | p99 | p99.9 | sim GPU busy ms | present mode | CPU % of a core (of target) | private MB (of target) | working set MB | procs | highest priority | outside job | pages ready | tick->drawn p99 us |",
  );
  console.log("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
  for (const r of runs) {
    const s = spike(join(dir, r.name + ".txt"));
    const frameCols = `${r.fps.toFixed(1)} | ${mark(r.mean, meanR)} | ${mark(r.p99, p99R)} | ${mark(r.p999, p999R)} | ${fmt(r.gpu, 2)} | ${r.modes}`;
    if (!s) {
      console.log(`| ${r.name} | | | ${frameCols} | | | | | | | | |`);
      continue;
    }
    const updates = Number.isFinite(s.updates) ? (s.updates < MIN_UPDATES ? `${s.updates} INVALID` : `${s.updates}`) : "n/a";
    console.log(
      `| ${r.name} | ${s.workload} | ${updates} | ${frameCols} | ${fmt(s.cpu, 2)} (${fmt((100 * s.cpu) / CPU_TARGET_PCT, 0)} %) | ` +
        `${fmt(s.priv)} (${fmt((100 * s.priv) / MEMORY_TARGET_MB, 0)} %) | ${fmt(s.ws)} | ${fmt(s.procs, 0)} | ${s.prio} | ${s.outside} | ${s.pages} | ${fmt(s.freshP99, 0)} |`,
    );
  }
}

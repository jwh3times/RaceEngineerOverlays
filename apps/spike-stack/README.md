# PROTOTYPE: stack spike (wayfinder ticket #28)

Throwaway. This lives only on the `prototype/28-stack-spike` branch and is never merged. It answers
one question: on performance grounds, should reo's widgets draw natively (Direct2D/DirectWrite into
DirectComposition) or in WebView2, and in one window per widget or one composition surface per
monitor?

`spike-stack` draws the Relative as `--widgets` copies spread across the monitors. A feed thread
polls the sim, or a tape, computes the Relative once per tick and hands the latest snapshot to the
render thread. The render thread wakes once per snapshot, with no polling timer. Each widget redraws
only when its text changes: native rebuilds only the changed DirectWrite layouts, and WebView2 skips
`evaluate_script` when nothing changed and touches only changed DOM cells. The whole process runs at
below-normal priority unless `--normal-priority`. With `--stack webview` it first puts itself in a
job object that holds every process in it at below normal (`--no-job` skips that), so WebView2's
processes are born inside the clamp. Driver names show as "Driver <number>" unless `--names`, so
screenshots carry no names.

It draws 13 widgets by default, the 1.0 widget count. `--churn` changes every widget's text on every
tick, a stand-in for the 1.0 widgets that redraw at the sim's rate (Inputs, Delta, Radar, Track map);
without it the widgets show the real Relative, which changes a few times a second.

```bash
cargo build --release -p spike-stack
target/release/spike-stack --stack native  --layout per-widget  --irdt tapes/ai-race-10min.irdt --skip 240 --seconds 30
target/release/spike-stack --stack webview --layout per-monitor --churn --seconds 60      # live iRacing
```

Native, one window per widget, gives each widget its own swap chain. Native, one surface per
monitor, gives each monitor one swap chain covering its widgets, drawn in one pass and presented once
per tick. Both use frame-latency waitable swap chains (maximum latency 1): a surface whose swap chain
is busy keeps its change for the next tick instead of blocking in `Present`.

It reports the CPU and memory of its whole process tree (WebView2's child processes included), the
render and feed threads' CPU, the render thread's time per frame, tick-to-drawn freshness, how many
times each widget changed (`updates/widget`), how many frames with new content reached the screen
(`shown`: native counts ticks presented, WebView2 the frames each page painted an update in, through
`requestAnimationFrame`), the highest priority class in the tree and, with the job, how many
processes escaped it. Tick-to-drawn is not comparable across stacks: for WebView2 it ends when the
update is handed to the page, before Chromium paints it.

`measure-live.ps1` runs every configuration against a live iRacing session under PresentMon (add
`-Churn` for the churn workload), with a no-overlay baseline before each configuration and one at the
end. PresentMon records the sim and the overlays' own presents. The run stops when a configuration
measured idle overlays (fewer than 100 updates per widget) or the car left the track (more than 5 %
of ticks with no Relative rows). `summarize.mjs` reports each configuration against the baselines
either side of it and against map #21's budget targets, with no verdict.

## Tape results (2026-11-28, no sim running)

These runs used the maintainer's machine (RTX 3080 Ti, two 2560×1440 monitors connected at the
time) and the 10-minute AI race tape at 1x from 240 s in. Each ran 30 s after a 5 s warm-up, with 6
widgets. The Relative's text changed about 7 times a second (gaps at 0.1 s resolution).

| Configuration | CPU, % of one core | Private MB | Working set MB | Processes |
|---|---|---|---|---|
| Feed only, nothing drawn | 0.3 | 60 | 15 | 1 |
| Native, window per widget | 1.7–2.3 | 118 | 54 | 1 |
| Native, surface per monitor | 1.8–3.0 | 119 | 54 | 1 |
| WebView2, window per widget | 7.6–9.3 | 394 | 696 | 13 |
| WebView2, surface per monitor | 2.9–3.5 | 336 | 400 | 8 |

- **About 60 MB of private memory is the feed, not the tape.** This note first blamed the tape's
  in-process image and predicted about 58 MB live for native. The live runs below disproved that:
  the live feed with nothing drawn commits 57 MB private (13 MB working set), and native stays at
  about 115 MB.
- **Native per draw:** a widget redraw costs about 110 µs in `EndDraw` and 130–145 µs in `Present`,
  the same in both layouts. Six small swap chains in one window per monitor cost the same as six
  windows.
- **WebView2 doesn't keep its priority on its own.** The spike runs below normal and its children
  inherit that, but WebView2 raises its own: during the run its GPU process was above normal
  (Chromium's GPU start-up sets that unconditionally on Windows) and two others were at normal. A job
  object with a below-normal priority-class limit holds the whole tree there: see the 2026-12-04
  tape check below.
- **WebView2 per monitor is far cheaper than per widget.** It has fewer renderer and compositor
  processes, but it is still a 336 MB, 8-process tree.

## First live run (2026-12-04): idle overlays only

`measure-live.ps1` against live iRacing on the rig (about 163 fps, 4 monitors detected), 9 widgets,
PresentMon 2.6.0, run twice. **The Relative never changed during either run**: each widget drew once
(native: 9 draws for 9 widgets; WebView2: 1–2 updates), so these numbers are the cost of overlays on
screen, not of overlays updating. That is why the script now refuses a run with fewer than 100
updates per widget.

| Configuration | Sim frame ms mean | p99 | CPU, % of one core | Private MB | Working set MB | Processes |
|---|---|---|---|---|---|---|
| No overlay (start / end) | 6.07–6.16 | 7.08–7.90 | | | | |
| Native, window per widget | 6.12–6.15 | 7.27–7.40 | 0.31–0.38 | 114–115 | 52 | 1 |
| Native, surface per monitor | 6.09–6.16 | 7.24–7.34 | 0.22–0.46 | 114–115 | 51 | 1 |
| Native, per widget, normal priority | 6.13–6.16 | 7.34–7.36 | 0.36 | 115 | 52 | 1 |
| WebView2, window per widget | 6.13–6.19 | 7.33–7.62 | 1.01–1.61 | 398–449 | 812 | 15 |
| WebView2, surface per monitor | 6.15–6.18 | 7.35–7.37 | 0.50–0.72 | 381–385 | 524 | 10 |

- Idle, neither stack costs the sim measurable frame time: every mean is within 0.04 ms of its run's
  baseline range. The largest p99 excursion is WebView2 per widget in run 2 (7.62 ms against
  7.37 ms), which run 1 does not repeat.
- iRacing stayed in "Hardware Composed: Independent Flip" for 100 % of frames in every
  configuration.
- Below normal kept the overlays fresh (tick to drawn p50 18–20 µs, p99 under 370 µs); normal priority
  changed nothing.

## Tape check of the rerun harness (2026-12-04, no sim)

13 widgets, `--churn`, the AI race tape, about 10 s each; a check that the harness works, not the
measurement.

| Configuration | CPU, % of one core | Private MB | Highest priority in tree | Outside the job |
|---|---|---|---|---|
| Native, window per widget | 51–55 (render thread 34) | 122 | below normal | no job |
| WebView2, surface per monitor, job | 40–44 | 489 | below normal | 0 |
| WebView2, surface per monitor, `--no-job` | 51 | 487 | above normal | no job |
| WebView2, window per widget, job | 167 | 753 | below normal | 0 |

- **The job-object clamp holds** on the tape: every WebView2 process stays in the job at below
  normal and every page reports ready. Without it the tree reaches above normal again.
- **Churn is expensive on both stacks.** Native spends about 7.3 ms of the render thread per tick on
  13 redraws (about 100 µs `EndDraw` and 300 µs `Present` per widget, plus text layouts). The live
  rerun says what that costs the sim.

## Full-load live runs on that harness (2026-12-04 afternoon)

Two natural runs and one churn run against live iRacing, 13 widgets, at `9ca9992`. In these runs
"native, surface per monitor" still gave every widget its own swap chain, 13 presents per tick, and
only the run's first and last baselines bracketed the configurations.

| Configuration | Natural run 1: frame ms vs baselines 9.12–9.14, CPU % | Natural run 2: vs 7.95–8.15, CPU % | Churn: vs 8.07, CPU %, private MB |
|---|---|---|---|
| Native, window per widget | 9.17, 3.3 | 8.43, 25.0 | 9.24, 82, 121 |
| Native, surface per monitor | 9.39, 4.2 | 8.24, 23.0 | 8.92, 85, 122 |
| WebView2, window per widget | 9.56, 13.0 | 8.60, 32.5 | 9.26, 143, 925 |
| WebView2, surface per monitor | 9.01, 4.5 | 8.34, 9.6 | 8.77, 92, 742 |

- **The scene moved the frame time more than the overlays did.** Baselines ran from 7.95 ms to
  20.6 ms across the runs. Under churn every configuration was 0.7–1.2 ms above the one clean
  baseline, with the sim's GPU busy time up about as much. The churn run's last baseline and its
  normal-priority configuration are unusable: the car left the track (2075 of 4225 ticks with no
  Relative rows).
- **Native's `Present` slows down while the sim loads the GPU:** about 300 µs without the sim,
  1.7–2.1 ms with it, mostly spent spinning on the CPU. At 13 presents per tick native drew 31
  frames a second under churn and fell about 40 ms behind.
- **WebView2's memory grows under load:** 742–925 MB under churn against 480–580 MB natural. Native
  stays at about 121 MB.
- The job-object clamp held live in every WebView2 configuration.

These runs led to the harness above: one swap chain per monitor for native, frames shown counted for
both stacks, a baseline before every configuration, and the off-track stop.

## Tape check of the second harness (2026-12-04, iRacing open in the background)

13 widgets, `--churn`, about 15 s each, with the sim running, so the GPU was shared as it is live.

| Configuration | Shown frames/s (of 60 ticks) | CPU, % of one core | Mean `Present` |
|---|---|---|---|
| Native, window per widget | 16–18 | 73–102 | 2.3–4.1 ms |
| Native, surface per monitor | 50–57 | 72–81 | 3.5–4.1 ms |
| WebView2, window per widget | 17.5 per page | 113 | n/a |
| WebView2, surface per monitor | 58.1 per page | 125 | n/a |

- **Each surface costs a few milliseconds per present while the sim loads the GPU, on both stacks.**
  The waitable swap chain did not change that: `Present` takes about 4 ms even when the swap chain
  reports it is ready. One surface per monitor nearly keeps up on both stacks (50–58 frames a
  second); one window per widget falls to about 17 on both.

## A bug found on the way

The first per-monitor runs looked two to three times dearer than per-widget. They actually built a
window for every widget, each holding three widgets (18 in all), because the monitor list was
deduplicated without sorting. Fixed; the table above is after the fix.

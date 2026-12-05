# Why overlay frames on some monitors never reach the screen under sim GPU load

Research for [#45](https://github.com/jwh3times/RaceEngineerOverlays/issues/45), on the wayfinder
map [#21](https://github.com/jwh3times/RaceEngineerOverlays/issues/21). It feeds
[#44](https://github.com/jwh3times/RaceEngineerOverlays/issues/44) (the 1.0 performance budget).
Researched 2026-12-04. It lives on the `research/side-monitor-frames` branch, which is never
merged.

No live measurement was taken for this. It re-reads the PresentMon CSVs that the stack spike's
live runs already wrote on the rig (`%USERPROFILE%\reo-spike-results\`, outside the repository),
and the spike's code at `9b8ce9b` on `prototype/28-stack-spike`. The CSVs hold frame timings only;
nothing from a tape is quoted (`AGENTS.md` rule 7).

## Short answer

1. **The frames are ready in time; the compositor doesn't take them.** On every monitor, each
   overlay frame's GPU work finished 3–11 ms after `Present`, well before the next frame
   (16.7 ms later under churn, 34–41 ms under natural traffic). Successive frames almost never
   finished together. So the overlay's own rendering isn't starved. What differs per monitor is
   how often DWM composes that monitor's surface: the displayed frames land on that monitor's
   vblanks, but skip most of them.
2. **Each surface behaves according to its display, not its process.** All four native surfaces
   are drawn by one D3D11 device on one thread in one pass per tick, yet one displays 98 % of its
   frames and the others 10–71 %. The display-change intervals of each surface fit a different
   clock: two fit 165 Hz (6.06 ms multiples), one fits 144 Hz (6.94 ms), and one follows the
   sim's own frames (~11 ms, the G-SYNC display the sim runs on).
3. **The counts are real, within a small error.** PresentMon marks a composed frame "not
   displayed" when DWM starts composing a *newer* frame from the same window before the older one
   reached the screen. That is DWM's own event, not an inference from timing. PresentMon's
   assignment of display times to monitors has a known multi-monitor weakness, but fewer than
   1 % of native display intervals (3 % for WebView2) are physically impossible for their
   display.
4. **Why DWM falls behind is only partly documented.** Microsoft documents that DWM's GPU work
   is high-priority work that is delayed when the GPU can't preempt long-running packets, and that
   the compositor's cycle "may or may not be aligned to display vblanks, depending on system
   workload, number of displays, and other factors". NVIDIA documents, for the driver on the rig,
   that desktop composition across displays with differing refresh rates makes content stutter,
   with or without G-SYNC, and says to set all displays to the same refresh rate. The rig ran a
   G-SYNC display following the sim at ~90 Hz next to 165, 165 and 144 Hz displays. Nothing
   public explains why one 165 Hz display keeps up and the other doesn't.
5. **reo can't make DWM compose faster without priority, and priority is the wrong lever.**
   Raising reo's GPU scheduling priority would make reo's own rendering preempt the sim, and
   reo's rendering is not what is late. It is also a priority raise that OBS needs admin for, so
   it falls under the rule. What reo can do is stop drawing frames DWM will discard, and stop
   paying the `Present` spin on the sim's display.
6. **Not a risk to replacing irDashies; a risk to smooth sim-rate widgets on some displays.**
   WebView2 (Chromium, as in irDashies' Electron) showed the same pattern, so this is the
   platform, not reo's stack. But Inputs, Delta, Radar and the Track map would update 15–35 times
   a second on the affected displays, and as rarely as 3 times a second in one natural run.

## What the spike did

`apps/spike-stack/src/native.rs` and `src/win.rs` at `9b8ce9b`:

- **Window:** per monitor, one `WS_POPUP` window the size of the whole monitor, with
  `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE |
  WS_EX_LAYERED | WS_EX_TRANSPARENT`, alpha 255.
- **Swap chain:** `CreateSwapChainForComposition`, sized to the box around that monitor's
  widgets, `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`, `BufferCount` 2, B8G8R8A8 premultiplied,
  `DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT` with maximum latency 1. It is the content of
  one DirectComposition visual on a `CreateTargetForHwnd` target.
- **Present:** `Present(0, 0)`, sync interval 0, once per tick for a surface with changed content,
  only when the waitable object is already signalled (polled with a 0 ms wait). A surface that
  isn't ready keeps its change for the next tick.
- **Measure:** `measure-live.ps1` runs PresentMon 2.6.0 with `--process_name` for the sim,
  `spike-stack.exe` and `msedgewebview2.exe`, without `--write_display_metadata` and without
  `dwm.exe`. `summarize.mjs` counts a present as displayed when `MsUntilDisplayed` isn't `NA`.

## What the spike's CSVs show

Re-read for this note from the four second-harness runs (2026-12-04, at `263b198`): natural
`160331` and `162549`, churn `173554` and `175425`, 60 s each. One row per swap chain of the
"native, surface per monitor" configuration. "Clock" is the period the chain's display-change
intervals fit as whole multiples (within 0.25 ms).

| Run | Chain | Presents/s | Displayed/s (share) | Clock the display changes fit | Mean `Present` |
|---|---|---|---|---|---|
| Churn 1 | A | 60.0 | 58.9 (98 %) | 165 Hz (65 % fit) | 0.10 ms |
| Churn 1 | B | 59.9 | 15.7 (26 %) | 165 Hz (80 % fit) | 0.75 ms |
| Churn 1 | C | 58.8 | 36.9 (63 %) | the sim's frames (11–14 ms, 21–23 ms) | 3.60 ms |
| Churn 1 | D | 57.8 | 16.3 (28 %) | 144 Hz (44 % fit) | 0.61 ms |
| Churn 2 | A / B / C / D | 59.7–60.0 | 58.9 / 16.2 / 35.9 / 15.8 | same four clocks | 0.11 / 0.79 / 3.69 / 0.61 ms |
| Natural 1 | A / B / C / D | 29.0–29.1 | 28.2 / 3.0 / 18.4 / 14.2 | same four clocks | 0.07 / 0.18 / 3.47 / 0.48 ms |
| Natural 2 | A / B / C / D | 24.3 | 23.7 / 2.8 / 17.1 / 12.1 | same four clocks | 0.07 / 0.15 / 3.53 / 0.59 ms |

Chain letters are assigned by behaviour; swap chain addresses change between runs. Which physical
monitor each chain was on was not recorded.

- **The sim:** `Hardware Composed: Independent Flip` on 100 % of frames, `AllowsTearing` 1, 88–98
  fps, GPU busy 9.7–10.8 ms of a 10.1–11.3 ms frame. Its display changes fit no fixed clock: they
  follow its own frames, as a G-SYNC display in a hardware plane does (NVIDIA, below).
- **The overlay's own GPU work is on time on every chain.** `MsRenderPresentLatency` (from
  `Present` until the frame's GPU work completed) had a median of 3.5–10 ms and a 90th
  percentile of 7–11 ms on every chain, displayed or not (one exception: WebView2's frames not
  displayed on its best chain, 20 ms at the 90th percentile). In the native runs, at most 3 % of
  frames completed within 2 ms of the next one (0 % on three chains). So DWM nearly always had
  a finished frame that it then replaced with a newer one without ever composing it.
- **Natural traffic makes it worse, not better.** At 24–29 presents a second, each frame waited
  34–41 ms for the next, and chain B still displayed only 3 a second: half its display changes
  were more than 210–258 ms apart. That rules out "the overlay presents faster than the display
  can show" as the cause.
- **WebView2 per monitor, the two churn runs:** four chains displayed 96 %, 48–58 %, 22–25 % and
  15–26 % of 60 presents a second, with display changes fitting 165 Hz and 144 Hz the same way.
  Chromium's GPU process presents every chain at 1.2–1.4 ms of `Present`.
- **The `Present` spin is mostly one surface.** Native's mean `Present` of about 1.3 ms, which
  #28 carried forward as most of native's CPU, is an average over four chains of 0.1, 0.6–0.8,
  0.6 and 3.5–3.7 ms. The 3.5 ms chain is the one on the sim's display.

## Sources and how far each is trusted

All primary unless marked. Microsoft Learn pages were read on 2026-12-04.

- [Compositor clock](https://learn.microsoft.com/en-us/windows/win32/directcomp/compositor-clock/compositor-clock)
  (Microsoft Learn): DWM's work cycle, multi-monitor cadence, per-target statistics.
- [GPU preemption](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/gpu-preemption)
  (Microsoft Learn, WDDM driver docs): DWM's work as high-priority GPU work.
- [For best performance, use DXGI flip model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model)
  and [DXGI flip model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-flip-model)
  (Microsoft Learn).
- [Composition swapchain programming guide](https://learn.microsoft.com/en-us/windows/win32/comp_swapchain/comp-swapchain)
  (Microsoft Learn): how the system picks the present to show, and per-present statistics.
- [`IDXGIDevice::SetGPUThreadPriority`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgidevice-setgputhreadpriority)
  and [`D3DKMTSetProcessSchedulingPriorityClass`](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/nf-d3dkmthk-d3dkmtsetprocessschedulingpriorityclass)
  (Microsoft Learn).
- [Hardware Accelerated GPU Scheduling](https://devblogs.microsoft.com/directx/hardware-accelerated-gpu-scheduling/)
  (DirectX Developer Blog, 2020-06-30).
- [`DWM_TIMING_INFO`](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ns-dwmapi-dwm_timing_info)
  and [`DwmGetCompositionTimingInfo`](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmgetcompositiontiminginfo)
  (Microsoft Learn).
- PresentMon, [`README-ConsoleApplication.md`](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md)
  and [`PresentData/PresentMonTraceConsumer.cpp`](https://github.com/GameTechDev/PresentMon/blob/main/PresentData/PresentMonTraceConsumer.cpp)
  (GameTechDev, `main` on 2026-12-04): what the display columns mean and how a composed present
  is marked displayed or discarded.
- NVIDIA, [Release 620 driver release notes, version 621.40](https://us.download.nvidia.com/Windows/621.40/621.40-geforce-win11-x64-release-notes.pdf),
  sections 5.2 and 5.4 (Known Product Limitations). 621.40 is the driver installed on the rig
  (`32.0.16.2140`).
- OBS Studio, [`libobs-d3d11/d3d11-subsystem.cpp`](https://github.com/obsproject/obs-studio/blob/master/libobs-d3d11/d3d11-subsystem.cpp)
  (`set_priority`): how a widely used capture app raises its GPU priority. Primary for what OBS
  does, not for what Windows guarantees.
- **Second-hand, not relied on:** news coverage of Windows 10 2004's mixed-refresh-rate change
  (Notebookcheck, Blur Busters, PCGH) and community MPO guides. They disagree with each other and
  with nothing primary, so this note doesn't use them.

## Q1: what decides how often DWM composes a monitor the game isn't on

What is documented:

- **DWM composes in cycles that needn't follow any one display's vblank.** "Each part of the API
  influences or observes the work cycle of the System Compositor. This work cycle is a regular
  cadence that produces one Compositor Frame per cycle. That cycle may or may not be aligned to
  display vblanks, depending on system workload, number of displays, and other factors." And: "The
  compositor clock will always wake at the vertical blank of a monitor, or on another timer."
  ([Compositor clock](https://learn.microsoft.com/en-us/windows/win32/directcomp/compositor-clock/compositor-clock))
- **DXGI's own cadence is the primary monitor's.** "The DXGI swapchain API always uses the cadence
  of the primary monitor, regardless of what window the application is displayed on. That causes
  problems for applications that want smooth presentation on all monitors", with video on a
  secondary monitor of a different refresh rate as the example, a case that "disproportionately
  affects gamers". (same page)
- **DWM's GPU work is high priority, but only as good as preemption.** "If the OS can't
  successfully preempt long-running packets, then: High-priority GPU work (such as work required
  by the Desktop Window Manager (DWM)) can be delayed. This delay results in glitches during
  window transitions and animations."
  ([GPU preemption](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/gpu-preemption))
- **DWM shows only the newest ready frame.** For the composition swapchain API: "When the system
  decides to find a present to show on screen, it will pick the last present that has become
  *ready* to present to display. If there are multiple *ready* presents, all but the latest ...
  will be *skipped*." A present is ready once "all drawing work issued to the Direct3D context
  before the present was called" is complete.
  ([Composition swapchain](https://learn.microsoft.com/en-us/windows/win32/comp_swapchain/comp-swapchain))
  A DXGI flip-model swap chain with sync interval 0 behaves the same way: PresentMon marks the
  older frame discarded when DWM composes a newer one (Q2).
- **Mixed refresh rates are a known composition problem on the rig's driver.** NVIDIA 621.40,
  section 5.4, Known Product Limitations, on video stutter when an app runs on another display:
  "This is the result of desktop compositing on displays with differing refresh rates." And:
  "The issue can also occur when displays are set to different refresh rates, even when G-SYNC is
  not used. To resolve in this case, make sure all displays are set to the same refresh rate."
- **A windowed game can get its own plane and G-SYNC.** NVIDIA 621.40, section 5.2: with Windows
  10 20H1, Volta and later GPUs and R460+ drivers, "This combination supports multiplane overlays.
  With this support, Windows may grant a windowed application its own plane, in which case the
  plane behaves as if it were operating in full-screen mode, subsequently activating G-SYNC."
  That matches the sim in `Hardware Composed: Independent Flip`, and chain C's display changes
  following the sim's frames.

What this adds up to, as an inference rather than a documented rule: on each display, DWM shows a
new overlay frame only on a compositor frame whose GPU work finished before that display's
vblank. With the sim keeping the GPU about 97 % busy, DWM's composition work waits on the sim's
packets being preempted, misses vblanks, and the overlay's frames pile up and are replaced. The
measured clocks fit this: displayed frames land on 165 Hz or 144 Hz boundaries, but only every
4th to 40th one. Mixed refresh rates (a variable ~90 Hz G-SYNC display, two at 165 Hz, one at 144
Hz) are the documented aggravating factor.

What no primary source explains: why one 165 Hz display (chain A) keeps up while the other 165 Hz
display (chain B) is the worst of all. Candidates are that chain A's display is the one the
compositor clock follows (the primary display, or the clock source), or a difference in how the
displays are connected. That needs the per-display check under [Open questions](#open-questions-for-a-live-run).

## Q2: are the displayed counts real, or a reading of PresentMon's columns

Real, with a small error in the timings.

- **What the columns mean.** `MsUntilDisplayed`: "The time between the Present() call and when the
  frame was displayed"; `DisplayedTime`: "How long the frame was displayed on the screen, or 'NA'
  if the frame was not displayed"; `MsBetweenDisplayChange`: "How long the previous frame was
  displayed before this Present() was displayed"; `Composed: Flip`: the app "is sharing its
  surfaces with DWM to be composed".
  ([PresentMon console README](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md))
  `summarize.mjs` reads `MsUntilDisplayed`, which is `NA` for the same frames.
- **How a composed frame becomes "not displayed".** In `PresentMonTraceConsumer.cpp`, when Win32k
  reports `TokenState::InFrame` (composition is starting) for a present, and the same window's
  previous present has no screen time yet, the previous one is marked `Discarded`. The comment:
  "if we're compositing a newer present than the window's last known present, then the last known
  one will be discarded." A `Discarded` token state from Win32k marks it the same way. So "not
  displayed" means DWM itself moved on to a newer frame of that window before showing the older
  one. That is the event the question is about, not an artifact of the column.
- **Filtering by process doesn't hide DWM.** `IsProcessTrackedForFiltering` returns true for the
  DWM process whatever `--process_name` says, so the spike's filtered captures still tracked DWM's
  presents.
- **Where the error is.** A composed present gets its display time from the next DWM present on
  the thread PresentMon last saw scheduling DWM presents (`DwmPresentThreadId`), not from that
  display's own DWM present. The source also notes that "TokenState::Retired events are no longer
  guaranteed to be sent at the end of a frame in multi-monitor scenarios". So with four displays,
  a frame's display time can be taken from another display's flip. In the spike's CSVs that
  shows as display changes too close together for their display: under 5.5 ms on 0–0.6 % of
  native display changes and 0.2–3.3 % of WebView2's. Small enough that the per-chain clocks
  above stand. The displayed or discarded verdict doesn't depend on this timing.
- **What would confirm it independently:** DWM's own presents per display, and reo's own
  statistics (see [Open questions](#open-questions-for-a-live-run)).

## Q3: what an overlay can do without raising any process above normal priority

### What doesn't help, or isn't allowed

- **GPU scheduling priority.** `IDXGIDevice::SetGPUThreadPriority` takes -7..7 in relative mode,
  where "0 represents normal priority (Default for all contexts) and -7 represents Idle priority".
  In absolute mode, 16–29 is "Soft Realtime - Preempts lower priorities", and the page warns it
  "can impede rendering speed and result in a poor user experience".
  ([Learn](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgidevice-setgputhreadpriority))
  `D3DKMTSetProcessSchedulingPriorityClass` sets a process-wide GPU priority class
  ([Learn](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/nf-d3dkmthk-d3dkmtsetprocessschedulingpriorityclass)),
  the same ladder of names as CPU priority classes. OBS sets `HIGH` (with HAGS on) or `REALTIME`,
  then `SetGPUThreadPriority`, and logs "D3D11 GPU priority setup failed (not admin?)" when it
  can't (`set_priority`, OBS `d3d11-subsystem.cpp`).
  - **It falls under the rule.** It is a scheduling priority above normal, it takes GPU time from
    the sim (the cost the rule exists to protect), and OBS's own log ties it to admin.
  - **It wouldn't fix this anyway.** It speeds up reo's own GPU work, and reo's frames are already
    finished 3–11 ms after `Present`. DWM's composition is what's late.
  - **The other direction is allowed.** A below-normal GPU priority for reo is not a raise, and
    could only lower reo's cost to the sim. It is untested, and the docs warn that idle priority
    gives no forward-progress guarantee. It is a candidate for #44, not for this problem.
- **Hardware-accelerated GPU scheduling (HAGS).** It moves "quanta management and context
  switching of various GPU engines" to a GPU-side scheduler, while "Windows continues to control
  prioritization and decide which applications have priority among contexts"; the blog expects
  the change to be transparent and doesn't mention DWM or composition.
  ([DirectX blog](https://devblogs.microsoft.com/directx/hardware-accelerated-gpu-scheduling/))
  No primary source says it changes how DWM keeps up under a saturated GPU. It is the user's
  system setting (a reboot to change), so reo can't depend on it either way. It's worth one A/B
  run on the rig. The rig's registry has no `HwSchMode` value, so it runs the driver's default,
  which Settings shows.
- **The frame-latency waitable object, as configured.** The spike already presents only when the
  waitable object is signalled, at maximum latency 1, yet 26–28 % of frames displayed on chains B
  and D. The object signals when a frame can be queued, not when DWM has shown the last one.
- **Swapping `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL` for `FLIP_DISCARD`, or adding `ALLOW_TEARING`.**
  `FLIP_DISCARD` matters for DirectFlip's reverse composition, and tearing matters for
  independent flip. Neither applies to a composed, alpha-blended overlay surface.
- **IDCompositionSurface instead of a composition swap chain.** It still goes through DWM
  composition, so it can't change how often DWM composes a display. It is still the first thing to
  measure for `Present`'s CPU cost (#28's carried-forward item), which is a separate question.

### What can help

1. **Stop drawing frames DWM won't show.** On chains B and D, three of every four presents in
   churn, and nine of ten in natural traffic, cost CPU (the `Present` spin) and GPU time taken from
   the sim, and never reached the screen. Two ways to pace each surface to its display:
   - **`Present(1, 0)` instead of `Present(0, 0)`** with the waitable object kept. With sync
     interval 1, a flip-model frame is shown for at least one refresh, so the waitable object
     should signal only as fast as DWM takes frames. The spike's "keep the change pending until
     the surface is ready" logic then draws only the newest state. This is an inference from the
     flip-model docs; it needs a run to confirm that it paces rather than blocks, and what it
     does to latency on chain A.
   - **Measure the display's composition rate and draw at that rate.**
     `DCompositionGetFrameId`, `DCompositionGetStatistics` and `DCompositionGetTargetStatistics`
     (Windows 11, build 22000+) report "frame statistics for every Compositor Frame as it hits
     every target", and `IDCompositionDevice::GetFrameStatistics` gives `nextEstimatedFrameTime`
     ([Compositor clock](https://learn.microsoft.com/en-us/windows/win32/directcomp/compositor-clock/compositor-clock)).
     `IDXGISwapChain::GetFrameStatistics` works for flip-model swap chains in windowed mode
     ([DXGI flip model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-flip-model)).
     The composition swapchain API (Windows 11 22000.194+, WDDM 2.0+) reports per-present
     statistics, including skipped presents, and buffer-available events
     ([Composition swapchain](https://learn.microsoft.com/en-us/windows/win32/comp_swapchain/comp-swapchain)).
     Any of these also gives reo its own frames-shown figure, so it no longer needs PresentMon to
     report one.
2. **Stop the `Present` spin on the sim's display.** The 3.5–3.7 ms `Present` is on the surface
   whose display follows the sim's flips. The flip-model docs advise `BufferCount` "between 2 and
   16 to prevent a performance penalty as a result of waiting on DWM to release the previous
   presentation buffer"
   ([DXGI flip model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-flip-model)).
   With 2 buffers, one is on screen and one queued, so the next frame waits for DWM, and on that
   display DWM goes only as fast as the sim's flips. Try `BufferCount` 3, and pacing (1), before
   moving to `IDCompositionSurface`.
3. **Monitor refresh settings, as setup advice rather than code.** NVIDIA's own resolution for
   composition stutter across displays is to "make sure all displays are set to the same refresh
   rate", and it applies "even when G-SYNC is not used". On the rig, that means trying the side
   displays at one common rate (all 144 Hz, or all 165 Hz), and comparing with G-SYNC off for
   windowed mode. If it helps, it goes in reo's setup guidance; reo doesn't change display
   settings itself.
4. **Hardware planes for overlay surfaces: probably not.** A surface in its own plane
   (`Hardware Composed: Independent Flip`) would bypass DWM composition, and
   `IDXGIOutput6::CheckHardwareCompositionSupport` reports whether windowed hardware composition is
   available per output
   ([flip model performance](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model)).
   For composition content, that needs the composition swapchain API with displayable surfaces
   and a WDDM 3.0 driver ([Composition swapchain](https://learn.microsoft.com/en-us/windows/win32/comp_swapchain/comp-swapchain)),
   and DWM decides whether an alpha-blended surface gets a plane. Hardware planes per display are
   few, and the sim already holds one on its display. Worth one capability check on the rig, not a
   design.

## Q4: is this a risk to 1.0 replacing irDashies on the triple-1440p rig

- **Not relative to irDashies.** WebView2 per monitor, which is Chromium as irDashies' Electron
  windows are (`docs/ARCHITECTURE.md`), showed the same per-display pattern in the same runs. Any
  windowed, DWM-composed overlay is subject to it. The spike shows no way in which native is worse
  here, and native's per-display pacing (Q3, item 1) is easier to control than Chromium's.
- **A real limit on sim-rate widgets on some displays.** Measured under churn, a widget on the
  affected displays updates 15–37 times a second; in natural traffic, one display updated about 3
  times a second, with half its gaps over 210 ms. A Radar or Inputs widget there would visibly
  stutter, whatever reo does, unless the display settings change it (Q3, item 3).
- **On the sim's own display, overlays are bound to the sim's frame rate,** and showed about 60 %
  of the sim's frames, at a 3.5 ms `Present` cost per frame in the spike. On a triple rig, where
  the widgets go matters more than the stack.
- **Unknown until the rig is identified:** which of the measured clocks belong to the three
  1440p screens, and whether a fourth display was involved (the runs detected four). If the
  triples run as one NVIDIA Surround display, every overlay is on the sim's display and follows
  chain C, not A, B or D.

## Implications for #44 (the 1.0 budget)

- **Count displayed frames, not presents.** A budget that says "60 frames a second" must be read
  from frames displayed per display (PresentMon's `MsUntilDisplayed`, or reo's own composition
  statistics), and per display, not averaged across the process.
- **The CPU target is partly wasted work today.** Of native's ~50 % of a core under churn, about
  36 points was `Present`, and about 70 % of that was on the sim-display surface (3.6 of the
  5.1 ms of `Present` per tick across the four surfaces). Pacing frames to
  what each display composes (Q3, item 1) and fixing the buffer wait there (Q3, item 2) should be
  measured before the CPU target is set. Doing both may reduce the sim's frame-time cost too,
  since discarded frames still used GPU time.
- **The frame-time cost was measured while drawing frames nobody saw.** The +0.53–0.63 ms under
  churn includes GPU work for presents that were discarded. A paced renderer should be re-measured
  before that number becomes a limit.
- **A display-rate figure belongs in the budget's conditions.** The results depend on the rig's
  refresh rates and G-SYNC settings, so the budget should name them (or require matching
  refresh rates) for a run to count.

## Open questions for a live run

None of these was run for this note; they need the rig with iRacing loaded.

1. **Which chain is on which display.** Add `--write_display_metadata` to the PresentMon command
   in `measure-live.ps1` (writes `VidPnSourceId` per present) and log each display's refresh rate,
   primary flag and G-SYNC state at the start of the run.
2. **DWM's own rate per display.** Add `--process_name dwm.exe`, so DWM's presents per display
   are in the CSV, with and without reo running. This tells whether DWM drops whole compositions on
   the affected displays, which would also affect anything else shown there, or only skips reo's
   surface.
3. **Matching refresh rates.** Rerun the churn configuration with every side display at one rate,
   and once with G-SYNC limited to fullscreen, to test NVIDIA's documented resolution.
4. **HAGS on against off,** one churn run each (a reboot between).
5. **Pacing.** `Present(1, 0)` with the waitable object kept, against the spike's `Present(0, 0)`:
   displayed frames per display, frames discarded, `Present` CPU and the sim's frame time.
6. **`BufferCount` 3** on the sim-display surface: does its 3.5 ms `Present` go away?
7. **An eye check of irDashies** on the same displays: does its Radar or Inputs stutter on the
   affected displays too? That settles whether this is a parity issue or a shared limit.

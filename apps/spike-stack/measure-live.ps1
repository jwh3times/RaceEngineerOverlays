# PROTOTYPE (wayfinder ticket #28): measure the stack spike against a live iRacing session.
#
# Run from an ELEVATED PowerShell (PresentMon needs admin for ETW), from the repository root,
# with iRacing in a session in borderless-windowed mode (overlays don't show over exclusive
# fullscreen) and the car moving on track among other cars (an AI race), so the Relative changes.
#
#   pwsh -ExecutionPolicy Bypass -File apps/spike-stack/measure-live.ps1 -PresentMon C:\path\PresentMon-2.x-x64.exe
#   pwsh -ExecutionPolicy Bypass -File apps/spike-stack/measure-live.ps1 -PresentMon C:\path\PresentMon-2.x-x64.exe -Churn
#
# Without -Churn the widgets show the real Relative (the natural workload). With -Churn every
# widget's text changes on every 60 Hz tick, a stand-in for the 1.0 widgets that redraw at the
# sim's rate. WebView2 runs inside a job object that holds its processes at below normal; the
# spike reports whether that held.
#
# A no-overlay baseline runs before every configuration and once at the end, so each
# configuration is compared with the baselines either side of it: the scene moves the sim's frame
# time more than an overlay does. Each configuration runs the spike for 70 s while PresentMon
# records 60 s of it: the sim, and the overlays' own presents (spike-stack.exe and WebView2's
# processes). Files are numbered in run order. The run stops when a configuration measured idle
# overlays (fewer than -MinUpdates changes per widget) or the car left the track (more than
# -MaxOffTrackPct of the sim's ticks had no Relative rows). Results land in
# %USERPROFILE%\reo-spike-results\<timestamp>-<workload>\, outside the repository. They hold
# frame times and the spike's own numbers, no driver names (the spike shows "Driver <number>").

param(
    [Parameter(Mandatory)] [string] $PresentMon,
    [string] $Sim = "iRacingSim64DX11.exe",
    [int] $Widgets = 13,
    [int] $Seconds = 60,
    [switch] $Churn,
    [int] $MinUpdates = 100,
    [double] $MaxOffTrackPct = 5
)
$ErrorActionPreference = "Stop"
$spike = Join-Path $PSScriptRoot "..\..\target\release\spike-stack.exe"
if (-not (Test-Path $spike)) { throw "build it first: cargo build --release -p spike-stack" }
if (-not (Get-Process ($Sim -replace '\.exe$','') -ErrorAction SilentlyContinue)) { throw "$Sim is not running" }
if (-not (Test-Path $PresentMon)) { throw "PresentMon not found at $PresentMon" }
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "run from an elevated PowerShell: PresentMon needs admin for ETW" }
$workload = if ($Churn) { "churn" } else { "natural" }
$out = Join-Path $env:USERPROFILE ("reo-spike-results\" + (Get-Date -Format "yyyyMMdd-HHmmss") + "-$workload")
New-Item -ItemType Directory -Force $out | Out-Null

$overlays = @(
    @{ name = "native-per-widget";   args = @("--stack", "native",  "--layout", "per-widget") },
    @{ name = "native-per-monitor";  args = @("--stack", "native",  "--layout", "per-monitor") },
    @{ name = "webview-per-widget";  args = @("--stack", "webview", "--layout", "per-widget") },
    @{ name = "webview-per-monitor"; args = @("--stack", "webview", "--layout", "per-monitor") },
    @{ name = "native-per-widget-normal-priority"; args = @("--stack", "native", "--layout", "per-widget", "--normal-priority") }
)
$configs = @()
foreach ($o in $overlays) { $configs += @{ name = "baseline" }; $configs += $o }
$configs += @{ name = "baseline" }

$n = 0
foreach ($c in $configs) {
    $n++
    $file = "{0:D2}-{1}" -f $n, $c.name
    Write-Host "== $file ($workload)"
    $proc = $null
    $txt = Join-Path $out "$file.txt"
    if ($c.args) {
        $a = $c.args + @("--widgets", "$Widgets", "--seconds", "$($Seconds + 5)")
        if ($Churn) { $a += "--churn" }
        $proc = Start-Process -FilePath $spike -ArgumentList $a -PassThru -NoNewWindow `
            -RedirectStandardOutput $txt -RedirectStandardError (Join-Path $out "$file.err")
        $null = $proc.Handle   # cache the handle now, or ExitCode reads empty after exit
        Start-Sleep -Seconds 8   # 5 s spike warm-up, plus WebView2 start-up
    }
    $csv = Join-Path $out "$file.csv"
    & $PresentMon --process_name $Sim --process_name spike-stack.exe --process_name msedgewebview2.exe `
        --output_file $csv --timed $Seconds --terminate_after_timed --stop_existing_session --no_console_stats | Out-Null
    $pmExit = $LASTEXITCODE
    if ($proc) { $proc.WaitForExit() }
    # Stop on the first failure rather than spend the remaining configurations producing nothing.
    if ($pmExit -ne 0 -or -not (Test-Path $csv)) { throw "PresentMon failed on $file (exit $pmExit, csv present: $(Test-Path $csv))" }
    if ($proc) {
        if ($proc.ExitCode -ne 0) { throw "the spike failed on $file (exit $($proc.ExitCode)); see $file.err" }
        $m = Select-String -Path $txt -Pattern 'updates/widget\s+(\d+)'
        $updates = if ($m) { [int]$m.Matches[0].Groups[1].Value } else { 0 }
        if ($updates -lt $MinUpdates) {
            throw "${file}: each widget changed only $updates times (need $MinUpdates), so this measured idle overlays. Is the car moving among other cars? Results so far: $out"
        }
        $f = Select-String -Path $txt -Pattern 'ticks (\d+), with no Relative rows (\d+)'
        if ($f) {
            $ticks = [double]$f.Matches[0].Groups[1].Value
            $empty = [double]$f.Matches[0].Groups[2].Value
            if ($ticks -gt 0 -and 100 * $empty / $ticks -gt $MaxOffTrackPct) {
                throw "${file}: $empty of $ticks sim ticks had no Relative rows, so the car left the track. Results so far: $out"
            }
        }
    }
    Start-Sleep -Seconds 3
}
Write-Host "done: $out"
Write-Host "summarize: node apps/spike-stack/summarize.mjs `"$out`""

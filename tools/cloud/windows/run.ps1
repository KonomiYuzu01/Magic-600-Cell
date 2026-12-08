# The suite of tools/cloud/gcp_run_windows.sh's Windows VM. startup.ps1 copies this file from the metadata key
# m600-run-ps1 to C:\m600\run.ps1 and runs it through an at-logon task in the auto-logged-on console session of the
# local user m600run, so the product window has a desktop, DWM and DirectComposition. It reads C:\m600\params.json,
# which startup.ps1 wrote and which holds no secret, writes its log lines to C:\m600\logs\run.log and its exit code
# to C:\m600\logs\exit_code; startup.ps1 then writes summary.txt, uploads the logs and deletes the VM.
#
# Suites:
#   probe       records the display adapters, sets the desktop mode, runs d02_run.py's smoke script (the shortest
#               scripted product run, on its public sample fixture) twice, and writes one PROBE line to probe.txt:
#                 PROBE adapter="<Godot's D3D12 device>" dcomp=<started|failed|unknown> result=<pass|fail>
#                       seconds=<run 1>,<run 2> fps=<value|none> desktop=<WxH> warmup=<exit>/<seconds>
#               seconds and result are the two scored runs'; warmup is the unscored warm-up's (below).
#               The adapter, DirectComposition and fps fields come from the lines the product writes into its run
#               folder; a field the product does not log reads "unknown" or "none". Then it starts the built shell
#               once through launch.py with `--frame --d02 --sample --puzzle jumble-off` and Godot's --headless flag
#               added (no window), under a 120 s timeout, and writes a second line:
#                 PROBE-HEADLESS started=<yes|no> chrome-only=<yes|no> exit=<code>
#               chrome-only is yes when godot.log says the core did not open, which Shell.cs logs when Godot has no
#               rendering device and it opens only the chrome. It uses no private input.
#   d03-run, d03-rerun
#               the batch loop below. Only these two suites read the deploy key or the private repository.
#
# The warm-up. Every suite (probe, d03-run, d03-rerun) starts, after logon and the desktop, with one unscored launch
# in the window lane: d02_run.py --script smoke into C:\m600\work\warm-up. The first, cold launch after a logon can
# hold the foreground for more than five seconds (Godot activates its window at show, and the shell hands the
# foreground back only when its scene is ready), which d02_run's window rule counts as a mismatch: the T4 probe of
# 6 December 2026 failed its first smoke run on that alone and passed its second. The warm-up is logged as
# "warm-up: exit N after S s (<ok|foreground|failed>)", is never scored or counted, and never reaches the probe's
# result, a batch or the ledger root. A foreground-only mismatch (the cold start's hold) goes on and reaches the
# report as a machine finding (warm-up.json); any other failure stops a d03 suite with 37 before its first batch
# (CS Q9), and the probe goes on. A relaunch after a Spot preemption is a fresh VM, whose run.ps1 warms up again.
#
# The batch loop. The run's agents, in Claude Code cloud sessions, push step scripts to the owner's private
# repository (metadata m600-private-repo). This script:
#   1. reads the deploy key with `gcloud secrets versions access` (metadata m600-secret) into C:\m600\key\, which
#      only SYSTEM and the run user can read, and pins github.com's host keys from GitHub's published list, checked
#      against the published SHA-256 fingerprints;
#   2. clones the private repository's main branch, pushes adr-d03/<tree>/<run-id>/STARTED (run id, public sha, suite
#      and start time, so the run's folder is found by listing; E-F7), applies the warm-up's verdict (37 below, after
#      STARTED: R-M1), then plays the reference gate (E-F13): every
#      unit of renderer/shell/d03_reference/manifest.json at the run's commit, through the solve form below with its
#      own lane, into C:\m600\refcheck\<id>\out with a fresh empty --ledger, outside C:\m600\work, so no real
#      unit's attempt count sees one; a unit passes when the driver exits 0, its record says completed true and every
#      dump carries "since", and one whose state fixture is not built (exit 4) is not run and counted apart (F-5);
#      adr-d03/<tree>/<run-id>/REFERENCE ("reference: N units, P passed, R not run", then one line per
#      unit: id, unit, lane, seconds, pass or the reason) is pushed and kept as C:\m600\logs\reference.txt, and no
#      reference record or out folder is pushed; any failure, or a missing, empty or malformed reference manifest,
#      stops the suite with 40 after REFERENCE is pushed; the rehearsal alone, after a failed warm-up (no GPU), logs
#      a window-lane failure and goes on. Then it polls the private clone every minute for
#      adr-d03/<tree>/<run-id>/batch-<n>/READY, n = 1, 2, ..., where <tree> is run for d03-run and rerun for
#      d03-rerun;
#   3. plays the batch's units through an allowlist of three command forms only (no other program, no shell):
#        python -B renderer/shell/solve_test.py --unit <profile>/<fixture> --script <file> --out <new folder>
#               --lane <chrome|window> --ledger <private clone>\adr-d03\<tree> [--defects <file> --seed <n>]
#          (ADR-D03's driver, step E5 of docs/progress/1.0/adr-d03-build-framework.md; --defects and --seed only for
#          a unit with "sealed": true)
#      The ledger: the driver refuses a unit's third attempt (one script and one revision) by counting the records
#      with the unit's key that it finds in this VM's work tree and under --ledger. A fresh VM has no work tree, and
#      run_id changes on every launch (a relaunch after a Spot preemption included), so the ledger is every run's
#      pushed results, adr-d03/<tree>/ in the private clone, not this run's folder alone: the cap fails closed across
#      launches. Only real attempts may land there with a solve unit's key: a pipeline smoke batch before the run uses
#      check units only (profile "check", whose key never matches a solve unit's). The acceptance re-run after the
#      build (list 3) passes its own ledger root, adr-d03/rerun/, or its units would be refused.
#        python -B renderer/shell/solve_test.py --answer <profile>/<fixture> --script <answer file> --out <new folder>
#               --ledger <private clone>\adr-d03\<tree> [--seed <n>]
#          (E-F1: an answer after play to one played attempt, from its own dumps; not an attempt, and one per attempt;
#          --seed only for a unit with "sealed": true, to name its key; no list is decoded for it)
#        python -B renderer/shell/track_j.py --reach <script> --names <names> --out <new folder> --j0 <J0 out folder>
#          (J0's reach half; the J0 folder is a fresh copy of the owner's upload, inputs/j0-reach/ in the bucket. The reach
#          half plays on this run's own build, the one startup.ps1 builds at the run's commit, as no frozen D02 build is
#          on the VM: run.ps1 passes no --build, track_j.py takes the newest build, and J0's record keeps the build each
#          half used. A reach unit whose desktop cannot hold its names file's window is not run, counted apart, with its
#          reason in the run's log (E-F6).)
#      A unit whose driver is missing at the commit is refused and reported, and the batch goes on;
#   4. decodes the sealed defect list (metadata m600-sealed-path, default adr-d03/sealed/defects-2-bound-b.json.gz.b64: gzip,
#      then base64 on one line) to a temporary file only for a unit that names it, checks the decoded file's SHA-256
#      against metadata m600-sealed-sha256 and refuses the unit on a mismatch, and deletes the file after that unit;
#   5. commits each unit's out folder and log to batch-<n>/results/<unit id>/, with results/summary.txt and
#      batch-<n>/DONE, then pulls with rebase and pushes to main, at most five times;
#   6. stops when adr-d03/<tree>/<run-id>/END appears, and starts no new batch within 30 minutes of the cap
#      (metadata m600-deadline);
#   7. once END has been seen and every batch's results are pushed, writes the run's report once, itself:
#        python -B renderer/shell/solve_test.py --report <private clone>\adr-d03\<tree>\<run-id> --defects <file>
#      with the sealed list decoded as in 4 and deleted afterwards, and pushes adr-d03/<tree>/<run-id>/report.json. The
#      report reads the run's own folder only. No batch can ask for it: --report is not one of the allowlist's
#      forms, and the runner decodes the list only on the run's machine, into a temporary file that the driver reads
#      (framework 0.5). The report's own output
#      stays in C:\m600\work, which is neither pushed nor uploaded, so the decoded list's path reaches no log.
#   8. then waits, up to 90 minutes ($JudgedMinutes) and never past 30 minutes before the cap, for the judge's
#      adr-d03/<tree>/<run-id>/judged.json, and runs the same report with --judged <that file>, which writes
#      report-judged.json beside report.json, with the list decoded only for that call; it pushes the judged report
#      (E-F5). No judged.json within the wait changes no exit code; the run's hours must leave room for the wait.
#
# The manifest, adr-d03/<tree>/<run-id>/batch-<n>/manifest.json (format m600-d03-batch/1):
#   {
#     "format": "m600-d03-batch/1",
#     "batch": <n>,
#     "units": [
#       {"id": "u01", "kind": "solve", "profile": "<profile>", "fixture": "<fixture>",
#        "script": "scripts/u01.json", "seed": 7001, "lane": "chrome", "sealed": false},
#       {"id": "a01", "kind": "answer", "profile": "<profile>", "fixture": "<fixture>",
#        "script": "answers/u01.json", "seed": 7001, "sealed": false},
#       {"id": "r01", "kind": "reach", "script": "scripts/r01.json", "names": "names.json", "sealed": false}
#     ]
#   }
# An answer unit's script is its answer file (magic600-d03-unit-answer/1: unit, attempt, answer (null when none was
# given), findings, friction and note; F-1); it answers the
# played attempt of the same profile, fixture and, when sealed, seed (E-F1).
# id: 1 to 40 of a-z, 0-9 and -, unique in the batch; profile and fixture: 1 to 64 of a-z, 0-9, _ and -; script and
# names: paths inside the batch folder of A-Z, a-z, 0-9, ., _, - and /, ending .json, with no .. part; seed: 0 to
# 2147483647; lane: chrome or window; sealed: true or false, and always false for a reach unit. At most 50 units. A
# manifest that breaks any of these is refused whole: the batch gets DONE with the reason and no unit runs.
#
# Exit codes: 0 the suite ended (END found and the report pushed, or the probe passed); 1 the probe failed or a unit
# failed or was refused; 31 the VM restarted during the run; 32 the desktop could not reach its least mode (the
# probe: params.json's desktop_min, 2000x1200; the d03 suites: 1920x1200, the VM's whole desktop; the probe then still runs at the display's largest mode and records it, and exits 32 if it passed); 33
# the deploy key or the host keys; 34 the private repository could not be cloned or pushed; 36 END was found but the
# report could not be written or pushed (it takes precedence over 1; failures.txt still names every failed unit); 38
# the judged report could not be written or pushed (also over 1); 37
# the warm-up failed for a reason other than the foreground rule (a d03 suite plays no batch); 39 an unexpected error;
# 40 the reference batch failed: no batch played (E-F13; REFERENCE names each unit); 50 stopped within 30 minutes of
# the cap. A stop with 37 or 50 after STARTED also pushes adr-d03/<tree>/<run-id>/STOPPED, one line with the code and
# the failure line, as a best effort (R-M1). (35 is startup.ps1's watch.)
#
# Windows PowerShell 5.1 syntax only. Nothing here prints the deploy key, a password or a token; a unit's own output
# goes to the private repository's results, not to the bucket's logs.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Set-StrictMode -Version 3

$Root = 'C:\m600'
$Logs = "$Root\logs"
# An error outside the main block's try (reading params.json, compiling the display helper) ends the run at once with
# 39, so that startup.ps1 does not wait twenty minutes and then blame the logon.
trap {
  Add-Content -LiteralPath "$Logs\failures.txt" -Value "run.ps1, outside its main block: $($_.Exception.Message)" -Encoding UTF8
  Set-Content -LiteralPath "$Logs\exit_code" -Value '39' -Encoding ASCII
  exit 39
}
$P = Get-Content -Raw -LiteralPath "$Root\params.json" | ConvertFrom-Json
$Repo = $P.repo_dir
$Py = "$Repo\tools\.venv\engine\Scripts\python.exe"
$Git = 'C:\Program Files\Git\cmd\git.exe'

function Log([string]$Message) {
  $line = '{0} {1}' -f (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'), $Message
  Add-Content -LiteralPath "$Logs\run.log" -Value $line -Encoding UTF8
}
function Add-Failure([string]$Line) { Add-Content -LiteralPath "$Logs\failures.txt" -Value $Line -Encoding UTF8 }

# Run a program with validated arguments (no quotes, no shell); output to $OutLog. Returns the exit code, or 124 on
# a timeout, after which the process tree is killed.
function Invoke-Program([string]$Exe, [string[]]$Arguments, [string]$OutLog, [int]$TimeoutMinutes = 30, [string]$WorkDir = $Repo) {
  $quoted = ($Arguments | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join ' '
  $proc = Start-Process -FilePath $Exe -ArgumentList $quoted -WorkingDirectory $WorkDir -RedirectStandardOutput $OutLog `
    -RedirectStandardError "$OutLog.err" -NoNewWindow -PassThru
  $null = $proc.Handle   # keeps the exit code readable after the process ends
  if (-not $proc.WaitForExit($TimeoutMinutes * 60000)) {
    & taskkill.exe /T /F /PID $proc.Id | Out-Null
    return 124
  }
  $proc.WaitForExit()
  return $proc.ExitCode
}

# --- desktop: begin ---
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class M600Display {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
    public short dmSpecVersion; public short dmDriverVersion; public short dmSize; public short dmDriverExtra;
    public int dmFields; public int dmPositionX; public int dmPositionY; public int dmDisplayOrientation;
    public int dmDisplayFixedOutput; public short dmColor; public short dmDuplex; public short dmYResolution;
    public short dmTTOption; public short dmCollate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
    public short dmLogPixels; public int dmBitsPerPel; public int dmPelsWidth; public int dmPelsHeight;
    public int dmDisplayFlags; public int dmDisplayFrequency; public int dmICMMethod; public int dmICMIntent;
    public int dmMediaType; public int dmDitherType; public int dmReserved1; public int dmReserved2;
    public int dmPanningWidth; public int dmPanningHeight;
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern bool EnumDisplaySettings(string deviceName, int modeNum, ref DEVMODE devMode);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int ChangeDisplaySettings(ref DEVMODE devMode, int flags);
  // The primary display's mode modeNum (-1, ENUM_CURRENT_SETTINGS, is the current one). The device name must be NULL,
  // and PowerShell passes $null to a string parameter as "", so the call is made here.
  public static bool Mode(int modeNum, ref DEVMODE devMode) { return EnumDisplaySettings(null, modeNum, ref devMode); }
}
'@
function New-DevMode {
  $dm = New-Object M600Display+DEVMODE
  $dm.dmSize = [System.Runtime.InteropServices.Marshal]::SizeOf([type]'M600Display+DEVMODE')
  return $dm
}
# The smallest mode of the primary display with at least MinWidth x MinHeight, set for this session; returns "WxH".
# With -BestEffort (the probe), a display without such a mode is set to its largest mode, and the caller compares.
# https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumdisplaysettingsw and
# https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-changedisplaysettingsw
function Set-Resolution([int]$MinWidth = 2000, [int]$MinHeight = 1200, [switch]$BestEffort) {
  $current = New-DevMode
  [void][M600Display]::Mode(-1, [ref]$current)
  if ($current.dmPelsWidth -ge $MinWidth -and $current.dmPelsHeight -ge $MinHeight) {
    return "$($current.dmPelsWidth)x$($current.dmPelsHeight)"
  }
  $best = $null; $largest = $null; $modes = @()
  for ($i = 0; $i -lt 2000; $i++) {
    $dm = New-DevMode
    if (-not [M600Display]::Mode($i, [ref]$dm)) { break }
    $modes += "$($dm.dmPelsWidth)x$($dm.dmPelsHeight)"
    if ($dm.dmPelsWidth -ge $MinWidth -and $dm.dmPelsHeight -ge $MinHeight -and
        ($null -eq $best -or $dm.dmPelsWidth * $dm.dmPelsHeight -lt $best.dmPelsWidth * $best.dmPelsHeight)) { $best = $dm }
    if ($null -eq $largest -or $dm.dmPelsWidth * $dm.dmPelsHeight -gt $largest.dmPelsWidth * $largest.dmPelsHeight) { $largest = $dm }
  }
  Log ("display modes: " + (($modes | Select-Object -Unique) -join ' ') + " (current $($current.dmPelsWidth)x$($current.dmPelsHeight))")
  if ($null -eq $best -and $BestEffort -and $null -ne $largest) { $best = $largest }
  if ($null -eq $best) { throw "the display offers no mode of at least ${MinWidth}x${MinHeight}" }
  $best.dmFields = 0x00080000 -bor 0x00100000   # DM_PELSWIDTH | DM_PELSHEIGHT
  $result = [M600Display]::ChangeDisplaySettings([ref]$best, 0)
  Log "ChangeDisplaySettings to $($best.dmPelsWidth)x$($best.dmPelsHeight) returned $result"
  if ($result -ne 0) { throw "ChangeDisplaySettings returned $result for $($best.dmPelsWidth)x$($best.dmPelsHeight)" }
  $now = New-DevMode
  [void][M600Display]::Mode(-1, [ref]$now)
  return "$($now.dmPelsWidth)x$($now.dmPelsHeight)"
}
# --- desktop: end ---

# The unscored warm-up launch (see the header); answers "<exit>/<seconds>" for the PROBE line, and sets $WarmUpKind:
# ok (exit 0), foreground (d02_run's only mismatch is the foreground rule: the cold start's hold, which goes on), or
# failed (any other failure, which stops a d03 suite with 37). It never throws.
$WarmUp = 'none'
$WarmUpKind = 'none'
$WarmUpCode = 'none'
$WarmUpSeconds = 0
$Foreground = 'the foreground changed during the first five seconds'
# The d03 suites' least desktop (CS Q10): the VM's whole desktop, which holds solve_test.py's played window.
$D03Desktop = '1920x1200'
function Invoke-WarmUp {
  $out = "$Root\work\warm-up"
  $watch = [Diagnostics.Stopwatch]::StartNew()
  try {
    New-Item -ItemType Directory -Force -Path "$Root\work" | Out-Null
    Remove-Item -LiteralPath $out -Recurse -Force -ErrorAction SilentlyContinue
    $code = Invoke-Program $Py @('-B', 'renderer\shell\d02_run.py', '--script', 'smoke', '--out', $out) "$Logs\warm-up.log" 10
  } catch { $code = "error ($($_.Exception.Message))" }
  $watch.Stop()
  $seconds = [int][Math]::Ceiling($watch.Elapsed.TotalSeconds)
  $script:WarmUpKind = 'failed'
  if ("$code" -eq '0') { $script:WarmUpKind = 'ok' }
  else {
    try {
      $mismatches = @((Get-Content -Raw -LiteralPath "$out\d02-run.json" | ConvertFrom-Json).mismatches)
      if ($mismatches.Count -eq 1 -and $mismatches[0] -eq $Foreground) { $script:WarmUpKind = 'foreground' }
    } catch { }
  }
  $script:WarmUpCode = "$code"; $script:WarmUpSeconds = $seconds
  Log "warm-up: exit $code after $seconds s ($($script:WarmUpKind))"
  return "$code/$seconds"
}

function Invoke-Probe([string]$Desktop) {
  Get-CimInstance Win32_VideoController | ForEach-Object { Log "display adapter: $($_.Name) ($($_.DriverVersion))" }
  # On the T4 fallback: the GRID driver's licence and driver model. D3D12 needs the RTX vWS licence and WDDM.
  # Through Invoke-Program, so that nothing nvidia-smi writes to stderr can stop the run.
  $smi = Join-Path $env:SystemRoot 'System32\nvidia-smi.exe'
  if (Test-Path -LiteralPath $smi) {
    $smiCode = Invoke-Program $smi @('-q') "$Logs\nvidia-smi.log" 2
    Log "nvidia-smi -q exited $smiCode"
    Get-Content -LiteralPath "$Logs\nvidia-smi.log" -ErrorAction SilentlyContinue |
      Where-Object { $_ -match '^\s*(Driver Version|Product Name|License Status|Current)\s*:' } |
      Select-Object -First 12 | ForEach-Object { Log "nvidia-smi: $($_.Trim())" }
  }
  $seconds = @(); $passed = $true; $text = ''
  foreach ($n in 1, 2) {
    $out = "$Root\work\probe-smoke-$n"
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $code = Invoke-Program $Py @('-B', 'renderer\shell\d02_run.py', '--script', 'smoke', '--out', $out) "$Logs\probe-smoke-$n.log" 10
    $watch.Stop()
    $seconds += [int][Math]::Ceiling($watch.Elapsed.TotalSeconds)
    Log "probe run $n`: d02_run.py --script smoke exited $code after $($seconds[-1]) s"
    if ($code -ne 0) { $passed = $false; Add-Failure "probe run $n`: d02_run.py --script smoke exited $code" }
    # The run folder's text files (the shell's logs and d02-run.json) are public sample-fixture output: keep them.
    # A file that a lingering process still holds is left out and logged; it never ends the probe.
    if (Test-Path -LiteralPath $out) {
      $copyErrors = $null
      Copy-Item -LiteralPath $out -Destination "$Logs\probe-smoke-$n" -Recurse -Force -ErrorAction SilentlyContinue -ErrorVariable copyErrors
      foreach ($e in @($copyErrors)) { if ($e) { Log "probe run $n`: not copied: $($e.Exception.Message)" } }
      Get-ChildItem -LiteralPath $out -Recurse -File -Include *.log, *.txt, *.json, *.jsonl -ErrorAction SilentlyContinue | ForEach-Object {
        $text += (Get-Content -LiteralPath $_.FullName -Raw -ErrorAction SilentlyContinue) + "`n"
      }
    }
    $text += (Get-Content -LiteralPath "$Logs\probe-smoke-$n.log" -Raw -ErrorAction SilentlyContinue) + "`n"
  }
  # Godot prints its device as "D3D12 <level> - <renderer> - Using Device #<n>: <vendor> - <name>".
  $adapter = 'unknown'
  $m = [regex]::Match($text, 'Using Device #\d+: ([^\r\n"]+)')
  if ($m.Success) { $adapter = $m.Groups[1].Value.Trim() }
  $dcomp = 'unknown'
  if ($text -match '(?i)(DirectComposition|DComp)[^\r\n]*(fail|error|unavailable)') { $dcomp = 'failed' }
  elseif ($text -match '(?i)(DirectComposition|DComp)') { $dcomp = 'started' }
  $fps = 'none'
  $f = [regex]::Match($text, '(?i)\bfps[=: ]+([0-9]+(\.[0-9]+)?)')
  if ($f.Success) { $fps = $f.Groups[1].Value }
  $result = 'fail'; if ($passed) { $result = 'pass' }
  $line = 'PROBE adapter="{0}" dcomp={1} result={2} seconds={3} fps={4} desktop={5} warmup={6}' -f $adapter, $dcomp, $result, ($seconds -join ','), $fps, $Desktop, $WarmUp
  Set-Content -LiteralPath "$Logs\probe.txt" -Value $line -Encoding UTF8
  Log $line
  $headless = Invoke-HeadlessProbe
  Add-Content -LiteralPath "$Logs\probe.txt" -Value $headless -Encoding UTF8
  Log $headless
  if ($passed) { return 0 }
  return 1
}

# The headless check for ADR-D03's chrome lane: launch.py's own command and environment for
# `--frame --d02 --sample --puzzle jumble-off`, with Godot's --headless inserted after the executable and a 120 s
# timeout, through launch.main's popen parameter. The helper is written here because the commit under test may not
# carry it. Its result is a lead only: it never changes the PROBE line's pass or fail.
$HeadlessHelper = @'
import subprocess, sys
sys.path.insert(0, sys.argv[1])
import launch

class Timed:
    def __init__(self, process):
        self.process = process
    def wait(self):
        try:
            return self.process.wait(timeout=120)
        except subprocess.TimeoutExpired:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.process.pid)], capture_output=True)
            self.process.wait()
            print("M600_PROBE_HEADLESS_TIMEOUT", flush=True)
            return 124
    def __getattr__(self, name):
        return getattr(self.process, name)

def popen(arguments, **options):
    print("M600_PROBE_HEADLESS_START", flush=True)
    return Timed(subprocess.Popen([arguments[0], "--headless", *arguments[1:]], **options))

sys.exit(launch.main(sys.argv[2:], popen=popen))
'@
function Invoke-HeadlessProbe {
  $helper = "$Root\work\probe_headless.py"
  $out = "$Root\work\probe-headless"
  [IO.File]::WriteAllText($helper, $HeadlessHelper, (New-Object Text.UTF8Encoding $false))
  $log = "$Logs\probe-headless.log"
  $code = Invoke-Program $Py @('-B', $helper, "$Repo\renderer\shell", '--out', $out, '--frame', '--d02', '--sample',
    '--puzzle', 'jumble-off') $log 5
  $text = (Get-Content -LiteralPath $log -Raw -ErrorAction SilentlyContinue) + ''
  $started = 'no'; if ($text -match 'M600_PROBE_HEADLESS_START') { $started = 'yes' }
  $exit = "$code"
  $m = [regex]::Match($text, 'the shell exited (-?\d+) after')
  if ($m.Success) { $exit = $m.Groups[1].Value }
  if ($text -match 'M600_PROBE_HEADLESS_TIMEOUT') { $exit = 'timeout' }
  $godot = ''
  if (Test-Path -LiteralPath "$out\godot.log") {
    Copy-Item -LiteralPath "$out\godot.log" -Destination "$Logs\probe-headless-godot.log" -Force
    $godot = Get-Content -LiteralPath "$out\godot.log" -Raw -ErrorAction SilentlyContinue
  }
  $chrome = 'no'; if ("$godot" -match 'the core did not open') { $chrome = 'yes' }
  return ('PROBE-HEADLESS started={0} chrome-only={1} exit={2}' -f $started, $chrome, $exit)
}

# --- private repository: begin (only the d03 suites reach this part) ---
$KeyDir = "$Root\key"
$Private = "$Root\private"
# Each d03 suite plays under its own tree of the private repository, and that tree is its ledger root: every launch's
# pushed results, so the cap holds across relaunches, and neither suite's attempts count against the other's.
$RunTree = 'run'; if ($P.suite -eq 'd03-rerun') { $RunTree = 'rerun' }
$LedgerRoot = "$Private\adr-d03\$RunTree"
# The free rehearsal of the d03 suites (tools/cloud/windows/rehearse.ps1 on a GitHub-hosted runner, whose logs are
# public) has no deploy key and no private repository: a local bare repository stands in for it. Both conditions are
# needed. Only an administrator can create the marker in C:\, and no VM has it; gcp_run_windows.sh builds the private
# URL from <owner>/<name> as git@github.com:..., so it cannot produce this file URL. $Rehearsal waives the URL's shape
# check, the deploy key's read and the stop after a failed warm-up (the runner has no GPU), and nothing else.
$RehearsalPrivate = 'file:///C:/m600/rehearsal/private.git'
$Rehearsal = (Test-Path -LiteralPath 'C:\m600-rehearsal.on') -and ("$($P.private_repo)" -ceq $RehearsalPrivate)
# Text pushed to the private repository is UTF-8 without a BOM (Windows PowerShell 5.1's -Encoding UTF8 writes one).
function Write-Utf8([string]$Path, [string[]]$Lines) { [IO.File]::WriteAllLines($Path, $Lines, (New-Object Text.UTF8Encoding $false)) }
# github.com's SSH host keys and their SHA-256 fingerprints as GitHub publishes them:
# https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints
# (read on 6 December 2026; each key below hashes to the fingerprint beside it).
$GithubHostKeys = @(
  'github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl',
  'github.com ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEmKSENjQEezOmxkZMy7opKgwFB9nkt5YRrYMjNuG5N87uRgg6CLrbo5wAdT/y6v0mKV0U2w0WZ2YB/++Tpockg=',
  'github.com ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABgQCj7ndNxQowgcQnjshcLrqPEiiphnt+VTTvDP6mHBL9j1aNUkY4Ue1gvwnGLVlOhGeYrnZaMgRK6+PKCUXaDbC7qtbW8gIkhL7aGCsOr/C56SJMy/BCZfxd1nWzAOxSDPgVsmerOBYfNqltV9/hWCqBywINIR+5dIg6JTJ72pcEpEjcYgXkE2YEFXV1JHnsKgbLWNlhScqb2UmyRkQyytRLtL+38TGxkxCflmO+5Z8CSSNY7GidjMIZ7Q4zMjA2n1nGrlTDkzwDCsw+wqFPGQA179cnfGWOWRVruj16z6XyvxvjJwbz0wQZ75XK5tKSb7FNyeIEs4TT4jk+S4dhPeAUC5y+bDYirYgM4GC7uEnztnZyaVWQ7B381AK4Qdrwt51ZqExKbQpTUNn+EjqoTwvqNj4kqx5QUCI0ThS/YkOxJCXmPUWZbhjpCg56i+2aB6CmK2JGhn57K5mj0MNdBXA4/WnwH6XoPWJzK5Nyu2zB3nAZp+S5hpQs+p1vN1/wsjk='
)
$GithubFingerprints = @(
  'SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU',   # Ed25519
  'SHA256:p2QAMXNIC1TJYWeIOttrVc98/R1BUFWu3/LiyKgUfQM',   # ECDSA
  'SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s'    # RSA
)

function Get-DeployKey {
  # The key file and its folder: SYSTEM and the run user only, no inherited access.
  New-Item -ItemType Directory -Force -Path $KeyDir | Out-Null
  & icacls.exe $KeyDir /inheritance:r /grant:r 'SYSTEM:(OI)(CI)F' "${env:USERNAME}:(OI)(CI)F" /Q | Out-Null
  if ($LASTEXITCODE -ne 0) { throw 'could not restrict the key folder' }
  $gcloud = (Get-Command gcloud.cmd -ErrorAction SilentlyContinue)
  if (-not $gcloud) { throw 'gcloud is not on this image' }
  # https://docs.cloud.google.com/sdk/gcloud/reference/secrets/versions/access; its output is the key and goes only
  # to the key file. 'Continue': Windows PowerShell 5.1 would turn gcloud's redirected stderr into an error.
  $ErrorActionPreference = 'Continue'
  $KeyLines = & $gcloud.Source secrets versions access latest "--secret=$($P.secret)" "--project=$($P.project)" 2>$null
  if ($LASTEXITCODE -ne 0 -or -not $KeyLines) { throw 'gcloud secrets versions access failed' }
  [IO.File]::WriteAllText("$KeyDir\id_ed25519", (($KeyLines -join "`n").Trim() + "`n"), (New-Object Text.UTF8Encoding $false))
  $KeyLines = $null
  $ErrorActionPreference = 'Stop'
  [IO.File]::WriteAllText("$KeyDir\known_hosts", (($GithubHostKeys -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
  $listed = & 'C:\Program Files\Git\usr\bin\ssh-keygen.exe' -l -E sha256 -f "$KeyDir\known_hosts"
  foreach ($fingerprint in $GithubFingerprints) {
    if (-not ($listed | Where-Object { $_ -like "* $fingerprint *" })) { throw "the pinned host keys do not give $fingerprint" }
  }
  if (@($listed).Count -ne $GithubFingerprints.Count) { throw 'the pinned host key list has an unexpected entry' }
  $ssh = 'C:/Program Files/Git/usr/bin/ssh.exe'
  $env:GIT_SSH_COMMAND = "`"$ssh`" -i C:/m600/key/id_ed25519 -o IdentitiesOnly=yes -o UserKnownHostsFile=C:/m600/key/known_hosts -o StrictHostKeyChecking=yes -o BatchMode=yes"
  Log 'deploy key and pinned github.com host keys in place'
}
function Remove-DeployKey { Remove-Item -LiteralPath "$KeyDir\id_ed25519" -Force -ErrorAction SilentlyContinue }

function Invoke-Git([string[]]$Arguments, [string]$Name) {
  return (Invoke-Program $Git $Arguments "$Root\work\git-$Name.log" 10 $Root)
}
function Update-Private {
  $code = Invoke-Git @('-C', $Private, 'pull', '--ff-only', '--quiet', 'origin', 'main') 'pull'
  if ($code -ne 0) { Log "git pull exited $code; retrying at the next poll" }
}
function Push-Private([string]$Message, [string[]]$Paths) {
  if ((Invoke-Git (@('-C', $Private, 'add', '--') + $Paths) 'add') -ne 0) { throw 'git add failed' }
  if ((Invoke-Git @('-C', $Private, 'commit', '--quiet', '-m', $Message) 'commit') -ne 0) { throw 'git commit failed' }
  # Pull with rebase before each push; a rejected push is retried, five attempts in all.
  for ($try = 1; $try -le 5; $try++) {
    if ((Invoke-Git @('-C', $Private, 'pull', '--rebase', '--quiet', 'origin', 'main') 'rebase') -ne 0) {
      [void](Invoke-Git @('-C', $Private, 'rebase', '--abort') 'rebase-abort')
    } elseif ((Invoke-Git @('-C', $Private, 'push', '--quiet', 'origin', 'HEAD:main') 'push') -eq 0) {
      return
    }
    Start-Sleep -Seconds (15 * $try)
  }
  throw 'git push failed five times'
}

function Get-SealedFile {
  # The sealed list, gzip then base64 in the private repository, decoded to a temporary file of the run user's own,
  # and refused unless the decoded content has the SHA-256 the launch named.
  if ($P.sealed_path -notmatch '^adr-d03/sealed/[A-Za-z0-9._-]+\.json\.gz\.b64$' -or $P.sealed_sha256 -cnotmatch '^[0-9a-f]{64}$') {
    throw 'the sealed list path or hash in params.json is malformed'
  }
  $source = Join-Path $Private ($P.sealed_path -replace '/', '\')
  if (-not (Test-Path -LiteralPath $source)) { throw "the sealed list $($P.sealed_path) is missing" }
  $bytes = [Convert]::FromBase64String((Get-Content -Raw -LiteralPath $source).Trim())
  $target = Join-Path $env:TEMP ('m600-' + [Guid]::NewGuid().ToString('N') + '.json')
  # Any failure from here on deletes the file it may have left (a decode can throw part way, before the caller holds
  # the path), and the mismatch names no digest, as its message reaches the unit's status and the log.
  try {
    $in = New-Object IO.MemoryStream (, $bytes)
    $gzip = New-Object IO.Compression.GZipStream ($in, [IO.Compression.CompressionMode]::Decompress)
    $out = [IO.File]::Create($target)
    try { $gzip.CopyTo($out) } finally { $out.Dispose(); $gzip.Dispose(); $in.Dispose() }
    $digest = (Get-FileHash -Algorithm SHA256 -LiteralPath $target).Hash.ToLowerInvariant()
    if ($digest -ne $P.sealed_sha256) { throw 'the decoded sealed list does not have the SHA-256 that the launch named' }
  } catch { Remove-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue; throw }
  return $target
}

$UnitId = '^[a-z0-9][a-z0-9-]{0,39}$'
$Name = '^[a-z0-9_-]{1,64}$'
$RelJson = '^(?!.*(^|/)\.\.(/|$))[A-Za-z0-9._/-]{1,200}\.json$'
function Test-Manifest($Manifest, [int]$Batch) {
  if ($Manifest.format -ne 'm600-d03-batch/1') { return 'format is not m600-d03-batch/1' }
  if ($Manifest.batch -ne $Batch) { return "batch is $($Manifest.batch), not $Batch" }
  $units = @($Manifest.units)
  if ($units.Count -lt 1 -or $units.Count -gt 50) { return 'a batch holds 1 to 50 units' }
  $seen = @{}
  foreach ($u in $units) {
    if ($u.id -notmatch $UnitId -or $seen.ContainsKey($u.id)) { return "unit id '$($u.id)' is malformed or repeated" }
    $seen[$u.id] = $true
    if ($u.script -notmatch $RelJson -or $u.script.StartsWith('/')) { return "unit $($u.id): script must be a .json path inside the batch" }
    if ($u.sealed -isnot [bool]) { return "unit $($u.id): sealed must be true or false" }
    switch ($u.kind) {
      'solve' {
        if ($u.profile -notmatch $Name -or $u.fixture -notmatch $Name) { return "unit $($u.id): profile or fixture is malformed" }
        if ($u.lane -notin @('chrome', 'window')) { return "unit $($u.id): lane must be chrome or window" }
        if ($u.seed -isnot [int] -and $u.seed -isnot [long]) { return "unit $($u.id): seed must be a whole number" }
        if ($u.seed -lt 0 -or $u.seed -gt 2147483647) { return "unit $($u.id): seed is out of range" }
      }
      'answer' {
        # E-F1: an answer after play; script is the answer file. Its key needs the seed only when sealed.
        if ($u.profile -notmatch $Name -or $u.fixture -notmatch $Name) { return "unit $($u.id): profile or fixture is malformed" }
        if ($u.sealed -and (($u.seed -isnot [int] -and $u.seed -isnot [long]) -or $u.seed -lt 0 -or $u.seed -gt 2147483647)) {
          return "unit $($u.id): a sealed answer names its unit's seed"
        }
      }
      'reach' {
        if ($u.names -notmatch $RelJson -or $u.names.StartsWith('/')) { return "unit $($u.id): names must be a .json path inside the batch" }
        if ($u.sealed) { return "unit $($u.id): a reach unit never takes the sealed list" }
      }
      default { return "unit $($u.id): kind must be solve, answer or reach" }
    }
  }
  return $null
}

# A unit refused before the driver starts says only that in its result, which summary.txt and the agents read; its
# reason, plain text with no digest and no decoded file's path, goes to the run's own log (integrator, 6 December
# 2026). A seal failure can only meet a sealed unit, so its words must not reach the results.
function Deny-Unit([string]$Id, [string]$Why) { Log "unit $Id not started: $Why"; return 'refused: the unit could not start' }

# One unit through the allowlist; returns "pass", "answered" (an answer unit, E-F9), "not built", "not run",
# "fail: ..." or "refused: the unit could not start".
function Invoke-Unit($U, [string]$BatchDir, [string]$WorkDir) {
  $script = Join-Path $BatchDir ($U.script -replace '/', '\')
  if (-not (Test-Path -LiteralPath $script -PathType Leaf)) { return (Deny-Unit $U.id "script $($U.script) is missing") }
  $out = "$WorkDir\$($U.id)\out"
  New-Item -ItemType Directory -Force -Path "$WorkDir\$($U.id)" | Out-Null
  $log = "$WorkDir\$($U.id)\unit.log"
  $sealed = $null
  try {
    if ($U.kind -eq 'solve') {
      if (-not (Test-Path -LiteralPath "$Repo\renderer\shell\solve_test.py")) {
        return (Deny-Unit $U.id "renderer/shell/solve_test.py does not exist at $($P.sha)")
      }
      $argv = @('-B', 'renderer\shell\solve_test.py', '--unit', "$($U.profile)/$($U.fixture)", '--script', $script,
                '--out', $out, '--lane', $U.lane, '--ledger', $LedgerRoot)
      if ($U.sealed) {
        try { $sealed = Get-SealedFile } catch { return (Deny-Unit $U.id $_.Exception.Message) }
        $argv += @('--defects', $sealed, '--seed', "$($U.seed)")
      }
    } elseif ($U.kind -eq 'answer') {
      if (-not (Test-Path -LiteralPath "$Repo\renderer\shell\solve_test.py")) {
        return (Deny-Unit $U.id "renderer/shell/solve_test.py does not exist at $($P.sha)")
      }
      $argv = @('-B', 'renderer\shell\solve_test.py', '--answer', "$($U.profile)/$($U.fixture)", '--script', $script,
                '--out', $out, '--ledger', $LedgerRoot)
      if ($U.sealed) { $argv += @('--seed', "$($U.seed)") }
    } else {
      $names = Join-Path $BatchDir ($U.names -replace '/', '\')
      if (-not (Test-Path -LiteralPath $names -PathType Leaf)) { return (Deny-Unit $U.id "names $($U.names) is missing") }
      if (-not (Test-Path -LiteralPath "$Root\inputs\j0-reach")) { return (Deny-Unit $U.id 'J0 reach inputs were not uploaded to inputs/j0-reach/') }
      # E-F6: the reach half plays at its names file's resolution, which J0's record binds by the file's sha256; a
      # desktop that cannot hold that window would measure another one, so the unit does not start.
      $wanted = $null
      try { $wanted = (Get-Content -Raw -LiteralPath $names | ConvertFrom-Json).resolution } catch { }
      $need = [regex]::Match("$wanted", '^([0-9]{2,5})x([0-9]{2,5})$')
      $have = [regex]::Match("$desktop", '^([0-9]{2,5})x([0-9]{2,5})$')
      if (-not $need.Success -or -not $have.Success -or [int]$have.Groups[1].Value -lt [int]$need.Groups[1].Value -or
          [int]$have.Groups[2].Value -lt [int]$need.Groups[2].Value) {
        Log "unit $($U.id) not run: the desktop $desktop cannot hold the names file's window $wanted"; return 'not run'
      }
      $j0 = "$WorkDir\$($U.id)\j0"
      Copy-Item -LiteralPath "$Root\inputs\j0-reach" -Destination $j0 -Recurse
      $argv = @('-B', 'renderer\shell\track_j.py', '--reach', $script, '--names', $names, '--out', $out, '--j0', $j0)
    }
    $code = Invoke-Program $Py $argv $log 30
    if ($code -eq 0) { if ($U.kind -eq 'answer') { return 'answered' } return 'pass' }
    # The driver exits 3 for a unit whose fixture is not built: neither passed nor failed.
    if ($U.kind -eq 'solve' -and $code -eq 3) { return 'not built' }
    # It exits 4 for a unit whose state fixture is not written on this machine (E-F4): not run, and not an attempt.
    if ($U.kind -eq 'solve' -and $code -eq 4) { return 'not run' }
    return "fail: exit $code"
  } finally {
    if ($sealed) { Remove-Item -LiteralPath $sealed -Force -ErrorAction SilentlyContinue }
  }
}

# The run's report (step 7 above), after END only; returns 0, or 36 when it could not be written or pushed.
function Invoke-Report([string]$RunDir, [string]$RunRel) {
  New-Item -ItemType Directory -Force -Path "$Root\work" | Out-Null
  $sealed = $null
  try {
    $sealed = Get-SealedFile
    # The warm-up's result beside the report, which turns a foreground-only hold into a machine finding (CS Q9).
    Write-Utf8 "$RunDir\warm-up.json" @(([ordered]@{ exit = $WarmUpCode; seconds = $WarmUpSeconds; kind = $WarmUpKind } | ConvertTo-Json -Compress))
    $code = Invoke-Program $Py @('-B', 'renderer\shell\solve_test.py', '--report', $RunDir, '--defects', $sealed) "$Root\work\report.log" 30
  } catch { Log "report: $($_.Exception.Message)"; Add-Failure 'report: the sealed list'; return 36 }
  finally {
    if ($sealed) { Remove-Item -LiteralPath $sealed -Force -ErrorAction SilentlyContinue }
  }
  if ($code -ne 0) { Log "report: exit $code"; Add-Failure "report: exit $code"; return 36 }
  try { Push-Private "adr-d03 run $($P.run_id): the report" @("$RunRel/report.json", "$RunRel/warm-up.json") }
  catch { Log "pushing the report: $($_.Exception.Message)"; Add-Failure 'report not pushed'; return 36 }
  Log 'report pushed'
  return 0
}

# E-F5: the judged report, on the VM, where the list may be decoded. After report.json is pushed the runner waits, up
# to $JudgedMinutes and never past 30 minutes before the cap, for the judge's adr-d03/<tree>/<run-id>/judged.json
# (format magic600-d03-judged/1), then runs --report --defects --judged into report-judged.json and pushes it. No
# judged.json within the wait is logged as a failure line and changes no exit code; a judged report that cannot be
# written or pushed exits 38.
$JudgedMinutes = 90
function Invoke-Judged([string]$RunDir, [string]$RunRel, [DateTime]$Deadline) {
  $until = (Get-Date).ToUniversalTime().AddMinutes($JudgedMinutes)
  if ($Deadline.AddMinutes(-30) -lt $until) { $until = $Deadline.AddMinutes(-30) }
  Log "waiting until $($until.ToString('yyyy-MM-ddTHH:mm:ssZ')) for $RunRel/judged.json"
  while (-not (Test-Path -LiteralPath "$RunDir\judged.json")) {
    if ((Get-Date).ToUniversalTime() -gt $until) {
      Log 'no judged.json within the wait: no judged report'; Add-Failure 'judged report: no judged.json within its wait'
      return 0
    }
    Start-Sleep -Seconds 60
    Update-Private
  }
  $sealed = $null
  try {
    $sealed = Get-SealedFile
    $code = Invoke-Program $Py @('-B', 'renderer\shell\solve_test.py', '--report', $RunDir, '--defects', $sealed, '--judged', "$RunDir\judged.json") "$Root\work\report-judged.log" 30
  } catch { Log "judged report: $($_.Exception.Message)"; Add-Failure 'judged report: the sealed list'; return 38 }
  finally {
    if ($sealed) { Remove-Item -LiteralPath $sealed -Force -ErrorAction SilentlyContinue }
  }
  if ($code -ne 0) { Log "judged report: exit $code"; Add-Failure "judged report: exit $code"; return 38 }
  try { Push-Private "adr-d03 run $($P.run_id): the judged report" @("$RunRel/report-judged.json") }
  catch { Log "pushing the judged report: $($_.Exception.Message)"; Add-Failure 'judged report not pushed'; return 38 }
  Log 'judged report pushed'
  return 0
}

# E-F13: the VM reference gate (step 2 in the header). Every unit of the public reference batch,
# renderer/shell/d03_reference/manifest.json at the run's commit, plays through the allowlist's solve form with its own
# lane, into C:\m600\refcheck\<id>\out with a fresh empty folder as --ledger: outside C:\m600\work and the private
# clone, so no real unit's attempt count sees a reference record (the reference keys are the real units' keys). A
# unit passes only when the driver exits 0, its record says completed true and every line of its dumps carries
# "since" (rehearsal_d03.reference_verdict's rule); a unit that exits 4 (its state fixture not built here) is not run,
# logged and counted apart, and the run goes on (F-5). REFERENCE (a head line "reference: N units, P passed, R not run", then one
# line per unit: id, unit, lane, seconds and pass or the reason) is pushed to the private repository and written to
# C:\m600\logs\reference.txt; no reference record or out folder is pushed. Returns 0; 40 when a unit failed or the
# manifest is missing, empty or malformed (fail closed), after REFERENCE is pushed; 34 when REFERENCE could not be
# pushed. In the rehearsal only, after a failed warm-up (a runner with no GPU), a window-lane failure is logged and
# the batches go on; a chrome-lane failure stops the rehearsal too.
$RefRoot = "$Root\refcheck"

# Why a played reference unit did not pass, or $null: its record says completed true and each dump names its steps.
# The dumps are matched as text, not parsed, as a dump line can be large.
function Test-ReferenceRun([string]$Out) {
  $record = $null
  try { $record = Get-Content -Raw -LiteralPath "$Out\solve-test.json" -Encoding UTF8 | ConvertFrom-Json } catch { return 'its record is unreadable' }
  $done = $record.PSObject.Properties['completed']
  if ($null -eq $done -or $done.Value -ne $true) { return 'it did not complete' }
  $dumps = @()
  try { $dumps = @(Get-Content -LiteralPath "$Out\unit\dumps.jsonl" -Encoding UTF8 -ErrorAction Stop | Where-Object { "$_".Trim() }) } catch { }
  if ($dumps.Count -eq 0) { return 'it wrote no dump' }
  foreach ($line in $dumps) { if ($line -notmatch '"since"\s*:') { return 'a dump does not name its steps (since)' } }
  return $null
}

# Why a reference unit's driver did not exit 0, in one line, or $null: the first problem of its record when the unit
# played and failed, else the driver's own last line (a refusal or a stop writes no problem). The cloud rehearsal of
# 8 December 2026 read "fail: exit 1" for all 21 units and nothing in the uploaded logs said why. A drive or network
# path is written as <path>, up to its first space, and the line is cut to 200 characters: REFERENCE is pushed, and
# reference.txt is uploaded.
function Get-ReferenceReason([string]$Out, [string]$UnitLog) {
  $line = $null
  try {
    $record = Get-Content -Raw -LiteralPath "$Out\solve-test.json" -Encoding UTF8 | ConvertFrom-Json
    $problems = @($record.problems)
    if ($record.status -eq 'failed' -and $problems.Count -gt 0) { $line = "$($problems[0])" }
  } catch { $line = $null }
  if (-not $line) {
    try {
      $said = @(Get-Content -LiteralPath $UnitLog -Encoding UTF8 -ErrorAction Stop | Where-Object { "$_".Trim() })
      if ($said.Count -gt 0) { $line = "$($said[$said.Count - 1])" }
    } catch { $line = $null }
  }
  if (-not $line) { return $null }
  $line = ($line -replace '\s+', ' ').Trim()
  $line = $line -replace '(?<![A-Za-z])[A-Za-z]:[\\/][^\s"''|]*|\\\\[^\\/\s]+[\\/][^\s"''|]*', '<path>'
  if ($line.Length -gt 200) { $line = $line.Substring(0, 200) }
  if (-not $line) { return $null }
  return $line
}

function Invoke-ReferenceGate([string]$RunDir, [string]$RunRel) {
  $refDir = "$Repo\renderer\shell\d03_reference"
  $lines = New-Object System.Collections.Generic.List[string]
  $units = @()
  $reason = $null
  try {
    $manifest = Get-Content -Raw -LiteralPath "$refDir\manifest.json" -Encoding UTF8 | ConvertFrom-Json
    $reason = Test-Manifest $manifest 1
    if (-not $reason) {
      $units = @($manifest.units)
      foreach ($u in $units) { if ($u.kind -ne 'solve' -or $u.sealed) { $reason = "unit $($u.id) is not an unsealed solve unit"; break } }
    }
  } catch { $reason = 'manifest.json is missing or unreadable' }
  Remove-Item -LiteralPath $RefRoot -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force -Path "$RefRoot\ledger" | Out-Null
  $passed = 0; $failed = 0; $notRun = 0
  if ($reason) {
    $units = @(); $failed = 1; $lines.Add("refused: the reference manifest: $reason")
  } else {
    foreach ($u in $units) {
      $watch = [Diagnostics.Stopwatch]::StartNew()
      $why = $null
      $code = $null
      try {
        $script = Join-Path $refDir ($u.script -replace '/', '\')
        if (-not (Test-Path -LiteralPath $script -PathType Leaf)) { $why = "script $($u.script) is missing" }
        else {
          New-Item -ItemType Directory -Force -Path "$RefRoot\$($u.id)" | Out-Null
          $out = "$RefRoot\$($u.id)\out"
          $argv = @('-B', 'renderer\shell\solve_test.py', '--unit', "$($u.profile)/$($u.fixture)", '--script', $script,
                    '--out', $out, '--lane', $u.lane, '--ledger', "$RefRoot\ledger")
          $code = Invoke-Program $Py $argv "$RefRoot\$($u.id)\unit.log" 30
          if ($code -ne 0) { $why = "exit $code" } else { $why = Test-ReferenceRun $out }
          # A failed unit's line names its reason (exit 4, not run, has its own line below).
          if ($code -ne 0 -and $code -ne 4) {
            $first = Get-ReferenceReason $out "$RefRoot\$($u.id)\unit.log"
            if ($first) { $why = '{0}: {1}' -f $why, $first }
          }
        }
      } catch { $why = $_.Exception.Message }
      $watch.Stop()
      $result = 'pass'
      # F-5: the driver exits 4 for a unit whose state fixture is not built here (E-F4): not run, counted apart, and
      # the run goes on.
      if ($code -eq 4) { $notRun++; $result = 'not run'; Log "reference $($u.id) not run: its state fixture is not built on this machine" }
      elseif (-not $why) { $passed++ }
      else {
        $result = "fail: $why"
        if ($Rehearsal -and $WarmUpKind -eq 'failed' -and $u.lane -eq 'window') {
          Log "rehearsal: reference $($u.id) failed in the window lane ($why) on a runner with no GPU; the batches go on"
        } else { $failed++ }
      }
      $lines.Add(('{0} {1}/{2} {3} {4} s: {5}' -f $u.id, $u.profile, $u.fixture, $u.lane, [int]$watch.Elapsed.TotalSeconds, $result))
    }
  }
  $lines.Insert(0, ('reference: {0} units, {1} passed, {2} not run' -f $units.Count, $passed, $notRun))
  Write-Utf8 "$Logs\reference.txt" $lines.ToArray()
  Log $lines[0]
  try {
    Write-Utf8 "$RunDir\REFERENCE" $lines.ToArray()
    Push-Private "adr-d03 run $($P.run_id): the reference gate" @("$RunRel/REFERENCE")
  } catch { Log "pushing REFERENCE: $($_.Exception.Message)"; Add-Failure 'REFERENCE not pushed'; return 34 }
  if ($failed -gt 0) {
    Log 'the reference batch failed: no batch played'
    Add-Failure "the reference batch failed: no batch played ($($lines[0]))"
    return 40
  }
  return 0
}

# R-M1: an early stop after STARTED that leaves no file of its own (37 the warm-up, 50 the cap) pushes
# adr-d03/<tree>/<run-id>/STOPPED, one line with the code and the failure line, so the stop is seen from the private
# repository and not only in the bucket's logs. Best effort: a failed push is logged and the code stays. (40 has
# REFERENCE, and END marks the normal end.)
function Push-Stopped([string]$RunDir, [string]$RunRel, [int]$Code, [string]$Line) {
  try {
    Write-Utf8 "$RunDir\STOPPED" @("$Code $Line")
    Push-Private "adr-d03 run $($P.run_id): stopped with $Code" @("$RunRel/STOPPED")
  } catch { Log "pushing STOPPED: $($_.Exception.Message)" }
}

function Invoke-Batches {
  if ($P.suite -notlike 'd03-*') { throw 'the private repository is for the d03 suites only' }
  # The launcher builds it from PRIVATE_REPO=<owner>/<name>; only a GitHub SSH URL of that shape is used.
  if ($Rehearsal) { Log 'rehearsal: a local bare repository stands in for the private one; no deploy key is read' }
  else {
    if ($P.private_repo -cnotmatch '^git@github\.com:[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\.git$') { throw 'the private repository URL is malformed' }
    try { Get-DeployKey } catch { Log "deploy key: $($_.Exception.Message)"; Add-Failure 'deploy key or host keys'; return 33 }
  }
  try {
    # core.autocrlf=false in this clone's own config, set before its checkout: the agents' scripts stay byte-equal to
    # the pushed blobs, so a record's script_sha256 is the blob's. The public clone keeps Git's default.
    if ((Invoke-Git @('clone', '--quiet', '--branch', 'main', '-c', 'core.autocrlf=false', $P.private_repo, $Private) 'clone') -ne 0) { throw 'git clone failed' }
    [void](Invoke-Git @('-C', $Private, 'config', 'user.name', 'm600 runner') 'config')
    [void](Invoke-Git @('-C', $Private, 'config', 'user.email', 'm600-runner@invalid') 'config')
  } catch { Log "private repository: $($_.Exception.Message)"; Add-Failure 'private repository clone'; return 34 }
  $deadline = [DateTime]::Parse($P.deadline, [Globalization.CultureInfo]::InvariantCulture,
    [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
  $runDir = "$LedgerRoot\$($P.run_id)"
  $runRel = "adr-d03/$RunTree/$($P.run_id)"
  $status = 0
  # E-F7: the run announces itself in the private repository before it polls, so its folder is found by listing
  # adr-d03/<tree>/, not from a run id typed by hand (the launcher still prints it).
  try {
    New-Item -ItemType Directory -Force -Path $runDir | Out-Null
    Write-Utf8 "$runDir\STARTED" @(([ordered]@{ run_id = $P.run_id; sha = $P.sha; suite = $P.suite; start = $P.start } | ConvertTo-Json -Compress))
    Push-Private "adr-d03 run $($P.run_id): started" @("$runRel/STARTED")
  } catch { Log "pushing STARTED: $($_.Exception.Message)"; Add-Failure 'STARTED not pushed'; return 34 }
  # A warm-up that failed for a reason other than the foreground rule stops the suite before its first batch (CS Q9),
  # after STARTED, so the stop is seen in the private repository (R-M1: STOPPED). The rehearsal's runner has no GPU,
  # so its window lane always fails: there the batches go on, and the log says so.
  if ($WarmUpKind -eq 'failed') {
    if ($Rehearsal) { Log 'rehearsal: the warm-up failed (a runner with no GPU); the batches go on' }
    else {
      $line = "warm-up: $WarmUp, not the foreground rule"
      Add-Failure $line; Push-Stopped $runDir $runRel 37 $line; return 37
    }
  }
  # E-F13: the reference batch plays and passes on this machine before any batch is polled for.
  $gate = Invoke-ReferenceGate $runDir $runRel
  if ($gate -ne 0) { return $gate }
  for ($n = 1; ; $n++) {
    $batchRel = "$runRel/batch-$n"
    $batchDir = "$runDir\batch-$n"
    Log "waiting for $batchRel/READY"
    while (-not (Test-Path -LiteralPath "$batchDir\READY")) {
      if (Test-Path -LiteralPath "$runDir\END") {
        Log 'END found: the run is over'
        $reported = Invoke-Report $runDir $runRel
        if ($reported -ne 0) { $status = $reported }
        if ($reported -eq 0) {
          $judgedCode = Invoke-Judged $runDir $runRel $deadline
          if ($judgedCode -ne 0) { $status = $judgedCode }
        }
        return $status
      }
      if ((Get-Date).ToUniversalTime() -gt $deadline.AddMinutes(-30)) {
        $line = "stopped before batch $n`: within 30 minutes of the cap"
        Log 'within 30 minutes of the cap: no new batch'; Add-Failure $line; Push-Stopped $runDir $runRel 50 $line; return 50
      }
      Start-Sleep -Seconds 60
      Update-Private
    }
    if ((Get-Date).ToUniversalTime() -gt $deadline.AddMinutes(-30)) {
      $line = "batch $n not started: within 30 minutes of the cap"
      Log "batch $n is ready, but the cap is within 30 minutes: not started"; Add-Failure $line; Push-Stopped $runDir $runRel 50 $line; return 50
    }
    $results = "$batchDir\results"
    New-Item -ItemType Directory -Force -Path $results | Out-Null
    $lines = New-Object System.Collections.Generic.List[string]
    $reason = $null
    try { $manifest = Get-Content -Raw -LiteralPath "$batchDir\manifest.json" | ConvertFrom-Json; $reason = Test-Manifest $manifest $n }
    catch { $reason = "manifest.json is unreadable: $($_.Exception.Message)" }
    $passed = 0; $answered = 0; $notBuilt = 0; $notRun = 0; $failed = 0
    if ($reason) {
      $lines.Add("refused: $reason"); $failed = 1; Add-Failure "batch $n`: manifest refused: $reason"
    } else {
      $work = "$Root\work\batch-$n"
      foreach ($u in @($manifest.units)) {
        $watch = [Diagnostics.Stopwatch]::StartNew()
        try { $result = Invoke-Unit $u $batchDir $work } catch { $result = "fail: $($_.Exception.Message)" }
        $watch.Stop()
        $lines.Add(('{0} {1} {2} s: {3}' -f $u.id, $u.kind, [int]$watch.Elapsed.TotalSeconds, $result))
        if ($result -eq 'pass') { $passed++ }
        elseif ($result -eq 'answered') { $answered++ }
        elseif ($result -eq 'not built') { $notBuilt++ }
        elseif ($result -eq 'not run') { $notRun++ }
        else { $failed++; Add-Failure "batch $n unit $($u.id): $result" }
        # The unit's out folder and log, as the driver wrote them, go back to the private repository only. A file
        # that a lingering process still holds is left out and logged, as in the probe; a copy never ends the run.
        $dest = "$results\$($u.id)"
        New-Item -ItemType Directory -Force -Path $dest | Out-Null
        $items = @("$work\$($u.id)\out", "$work\$($u.id)\unit.log", "$work\$($u.id)\unit.log.err")
        # A unit whose record still says 'started' stopped mid-play (a crash or the 30-minute kill): the driver's
        # withholding of out/run never ran, so only its record goes back, with the driver's own logs.
        $record = "$work\$($u.id)\out\solve-test.json"
        # Its own variable: $status is the suite's exit status, and a record's status there made a clean run's exit
        # code 'played', which startup.ps1 reads as no exit code (35).
        $recordStatus = $null
        try { $recordStatus = (Get-Content -Raw -LiteralPath $record | ConvertFrom-Json).status } catch { }
        if ($recordStatus -eq 'started') {
          New-Item -ItemType Directory -Force -Path "$dest\out" | Out-Null
          $copyErrors = $null
          Copy-Item -LiteralPath $record -Destination "$dest\out" -Force -ErrorAction SilentlyContinue -ErrorVariable copyErrors
          foreach ($e in @($copyErrors)) { if ($e) { Log "batch $n unit $($u.id): not copied: $($e.Exception.Message)" } }
          $items = @("$work\$($u.id)\unit.log", "$work\$($u.id)\unit.log.err")
        }
        foreach ($item in $items) {
          if (-not (Test-Path -LiteralPath $item)) { continue }
          $copyErrors = $null
          Copy-Item -LiteralPath $item -Destination $dest -Recurse -Force -ErrorAction SilentlyContinue -ErrorVariable copyErrors
          foreach ($e in @($copyErrors)) { if ($e) { Log "batch $n unit $($u.id): not copied: $($e.Exception.Message)" } }
        }
        # GitHub refuses files over 100 MB: such a file is replaced by a note of its size and hash.
        try {
          Get-ChildItem -LiteralPath $dest -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.Length -gt 95MB } | ForEach-Object {
            $note = 'too large for the repository: {0} bytes, sha256 {1}' -f $_.Length, "$((Get-FileHash -LiteralPath $_.FullName -ErrorAction SilentlyContinue).Hash)".ToLowerInvariant()
            Write-Utf8 "$($_.FullName).too-large.txt" @($note)
            Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue
          }
        } catch { Log "batch $n unit $($u.id): the size check: $($_.Exception.Message)" }
      }
    }
    $head = "batch $n`: $($passed + $answered + $notBuilt + $notRun + $failed) units, $passed passed, $answered answered, $notBuilt not built, $notRun not run, $failed failed or refused"
    Write-Utf8 "$results\summary.txt" (@($head) + $lines)
    Write-Utf8 "$batchDir\DONE" @($head)
    Add-Content -LiteralPath "$Logs\batches.txt" -Value $head -Encoding UTF8
    Log $head
    if ($failed -gt 0) { $status = 1 }
    try { Push-Private "adr-d03 run $($P.run_id): results of batch $n" @("$batchRel/results", "$batchRel/DONE") }
    catch { Log "pushing batch $n`: $($_.Exception.Message)"; Add-Failure "batch $n results not pushed"; return 34 }
  }
}
# --- private repository: end ---

$code = 39
try {
  if (Test-Path -LiteralPath "$Logs\run-started") {
    Log 'the VM restarted during the run: not starting again'
    Add-Failure 'the VM restarted during the run'
    $code = 31
  } else {
    # The start time and this process's id: startup.ps1 ends the run if the process is gone without an exit code.
    Set-Content -LiteralPath "$Logs\run-started" -Value ('{0} {1}' -f (Get-Date).ToUniversalTime().ToString('o'), $PID) -Encoding ASCII
    Log "run $($P.suite) at $($P.sha) as $env:USERNAME"
    # No screen saver in this session; the lock screen and the display timeout are off machine-wide (startup.ps1).
    Set-ItemProperty -Path 'HKCU:\Control Panel\Desktop' -Name 'ScreenSaveActive' -Value '0'
    # The least desktop mode is params.json's desktop_min: startup.ps1 writes 2000x1200, and only the rehearsal on a
    # GitHub-hosted runner (rehearse.ps1) lowers it, to the largest mode that runner's display offers. The d03 suites
    # stop without it; the probe goes on at the largest mode, so that one run also answers whether the window lane
    # works, and records the shortfall.
    $short = $null
    try {
      $min = [regex]::Match("$($P.desktop_min)", '^([1-9][0-9]{2,4})x([1-9][0-9]{2,4})$')
      if (-not $min.Success) { throw "params.json's desktop_min is not <width>x<height>" }
      $minWidth = [int]$min.Groups[1].Value; $minHeight = [int]$min.Groups[2].Value
      # The d03 suites play a 1880x1080 window (solve_test.py's PLAYED_RESOLUTION), which fits with its frame and the
      # taskbar in the VM's 1920x1200 desktop, the largest mode GCE's display offers (CS Q10); the probe keeps
      # params.json's desktop_min.
      $d03 = @($D03Desktop -split 'x' | ForEach-Object { [int]$_ })
      if ($P.suite -like 'd03-*') { $minWidth = [Math]::Min($minWidth, $d03[0]); $minHeight = [Math]::Min($minHeight, $d03[1]) }
      # A first sign-in can still hold the screen for a moment: up to six tries, ten seconds apart.
      $desktop = $null
      for ($try = 1; -not $desktop; $try++) {
        try { $desktop = Set-Resolution $minWidth $minHeight -BestEffort:($P.suite -eq 'probe') }
        catch { if ($try -ge 6) { throw }; Log "desktop, try $try`: $($_.Exception.Message)"; Start-Sleep -Seconds 10 }
      }
      Log "desktop $desktop"
      $size = @($desktop -split 'x' | ForEach-Object { [int]$_ })
      if ($size[0] -lt $minWidth -or $size[1] -lt $minHeight) {
        $short = "desktop: the display's largest mode is $desktop, below ${minWidth}x${minHeight}; the probe goes on, and the d03 suites would stop with 32"
        Log $short; Add-Failure $short
      }
    }
    catch { Log "desktop: $($_.Exception.Message)"; Add-Failure "desktop: $($_.Exception.Message)"; $desktop = $null; $code = 32 }
    if ($desktop) {
      $WarmUp = Invoke-WarmUp
      if ($P.suite -eq 'probe') { $code = Invoke-Probe $desktop }
      else { $code = Invoke-Batches }
      if ($short -and $code -eq 0) { $code = 32 }
    }
  }
} catch {
  Log "unexpected error: $($_.Exception.Message)"
  Add-Failure "run.ps1: $($_.Exception.Message)"
  $code = 39
} finally {
  Remove-DeployKey
  Set-Content -LiteralPath "$Logs\exit_code" -Value "$code" -Encoding ASCII
}

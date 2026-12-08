# The Windows capture lane (owner, 7 December 2026): screenshots and short frame bursts of the product on sample
# data, from a GitHub-hosted windows-2025 runner, through .github/workflows/windows-capture.yml. The owner sees the
# build's progress from them; they are pictures of a runner without a GPU, never Windows/DirectX, input, long-session
# or performance evidence.
#
# It runs after rehearse.ps1's prepare and setup phases, which install the pinned tools and build the product in
# C:\m600\repo as the VM's startup does. In the runner's own logged-on session it then plays a tour: one scene per
# script of renderer/shell/d02_scripts, each through d02_run.py, the existing input driver, as run.ps1's probe starts
# it. While a scene plays, it copies the whole desktop about -Fps times a second (System.Drawing CopyFromScreen, so
# the core's picture under the chrome is in the frame if the runner draws one) and keeps each frame that differs
# from the one before, up to -MaxFrames a scene. A scene's exit code is recorded, not judged: a script whose
# expectations fail on the runner still gives its pictures.
#
# No other window may be in a picture: the runner's own console shows its agent's log, which is raw diagnostics. So
# before each scene every window is minimized; once the product's window (a Godot process's) is up it is maximized,
# and from then on a frame is kept only if no other window is open on the desktop. Any that is gets minimized and
# that frame is dropped. No frame is kept before the product's window is up. The display is first set to its
# largest mode, best effort, since the runner's default desktop is smaller than the product's window.
# The runner has no GPU, and its software D3D12 device does not carry the core: the shell exits after about 30 s and
# plays no script. So a scene plays on the chrome lane unless it says :core: capture_play.py beside this file starts
# the same launch with Godot's OpenGL renderer, the shell opens the chrome alone in a real window, and the script
# plays there. A chrome-lane picture has no 4D picture in it.
# Scenes on the Jumble sample state need its session fixture, which the probe's setup does not build: it is built
# here first (build_d02_fixtures.py --state wj-ia-300), and every scene is played with the state wj-ia-300, which a
# base-puzzle script ignores.
#
# What it leaves in -Out, and nothing else: scene folders of PNG files and index.json
# (magic600-windows-capture/1): the commit, the desktop's size, and for each scene its script, exit code, seconds,
# whether the shell's log says the core did not open (chrome only), a reason (the driver's last output line when it
# did not exit 0, at most 200 characters, with paths, the user's name and the machine's name replaced by <path>),
# and its frames with their times in milliseconds from the scene's start. The driver's own output and logs stay in the runner's temporary folder and are not
# uploaded: they hold the runner's paths.
#
# It runs only on a GitHub-hosted runner, after setup. Windows PowerShell 5.1 syntax only.

param(
  [string]$Out = "$env:RUNNER_TEMP\m600-capture",
  # The tour, in order: one start on the core lane, which records whether the runner carries the core; then, on the
  # chrome lane, the palette; the Learn board; a preview; the two views; the solving surface's setup slot, signature,
  # rail locks, binding chip and library; documents; research; the key map; the tuning panel; zoom; a windowed size.
  # A scene is a script, or script:core for the core lane (capture_play.py); the default lane is chrome.
  [ValidatePattern('^[a-z0-9-]+(:core)?(,[a-z0-9-]+(:core)?)*$')]
  [string]$Scenes = 'smoke:core,smoke,d03-e-ladder,d03-b-preview,two-views,setup,signature,rail-locks,binding-chip,library-branch,documents,research-pane,research,key-map,tuning,zoom,fit-1280',
  [ValidateRange(1, 10)][int]$Fps = 5,
  [ValidateRange(1, 2000)][int]$MaxFrames = 120,
  [ValidateRange(1, 30)][int]$SceneMinutes = 8
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Set-StrictMode -Version 3

if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
  throw 'capture.ps1 runs only on a GitHub-hosted runner (GITHUB_ACTIONS and RUNNER_ENVIRONMENT)'
}
$Repo = 'C:\m600\repo'
$Py = "$Repo\tools\.venv\engine\Scripts\python.exe"
if (-not (Test-Path -LiteralPath $Py)) { throw 'setup has not finished: the engine environment is missing' }

# Setup changed the machine's environment after this session started: take the machine's variables this session
# lacks, and put the machine's PATH first.
$machine = [Environment]::GetEnvironmentVariables('Machine')
foreach ($name in $machine.Keys) {
  if ($name -eq 'Path') { continue }
  if (-not (Test-Path -LiteralPath "Env:$name")) { Set-Item -LiteralPath "Env:$name" -Value $machine[$name] }
}
$env:Path = "$($machine['Path']);$env:Path"

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class M600Capture {
  delegate bool EnumProc(IntPtr window, IntPtr param);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr param);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out RECT rect);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int count);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr window, int command);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int attribute, out int value, int size);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  // The top-level windows open on the desktop: visible, not minimized, with an area, and not the desktop's or the
  // taskbar's own. Each as { handle, process id }.
  public static List<long[]> Open() {
    var found = new List<long[]>();
    EnumWindows(delegate(IntPtr window, IntPtr param) {
      RECT rect;
      if (!IsWindowVisible(window) || IsIconic(window) || !GetWindowRect(window, out rect)) return true;
      if (rect.Right <= rect.Left || rect.Bottom <= rect.Top) return true;
      int cloaked = 0;   // DWMWA_CLOAKED: a window the shell keeps but does not show
      if (DwmGetWindowAttribute(window, 14, out cloaked, 4) == 0 && cloaked != 0) return true;
      var name = new StringBuilder(256); GetClassName(window, name, 256);
      string cls = name.ToString();
      if (cls == "Progman" || cls == "WorkerW" || cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd") return true;
      uint process; GetWindowThreadProcessId(window, out process);
      found.Add(new long[] { window.ToInt64(), process });
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static string Class(long window) {
    var name = new StringBuilder(256); GetClassName(new IntPtr(window), name, 256); return name.ToString();
  }
  public static string Rect(long window) {
    RECT rect; if (!GetWindowRect(new IntPtr(window), out rect)) return "";
    return (rect.Right - rect.Left) + "x" + (rect.Bottom - rect.Top) + " at " + rect.Left + "," + rect.Top;
  }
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
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string device, int mode, ref DEVMODE devMode);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DEVMODE devMode, int flags);
  // Sets the primary display's largest mode (run.ps1's Set-Resolution, best effort); says what it did.
  public static string Largest() {
    DEVMODE best = new DEVMODE(); bool any = false;
    for (int i = 0; i < 2000; i++) {
      DEVMODE mode = new DEVMODE(); mode.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
      if (!EnumDisplaySettings(null, i, ref mode)) break;
      if (!any || (long)mode.dmPelsWidth * mode.dmPelsHeight > (long)best.dmPelsWidth * best.dmPelsHeight) { best = mode; any = true; }
    }
    if (!any) return "no display mode was listed";
    best.dmFields = 0x00080000 | 0x00100000;   // DM_PELSWIDTH | DM_PELSHEIGHT
    int result = ChangeDisplaySettings(ref best, 0);
    return "largest mode " + best.dmPelsWidth + "x" + best.dmPelsHeight + ", ChangeDisplaySettings returned " + result;
  }
}
'@
try { Write-Host ("display: " + [M600Capture]::Largest()) } catch { Write-Host 'display: the mode was not changed' }
Start-Sleep -Seconds 2
$Screen = [System.Windows.Forms.SystemInformation]::VirtualScreen
$ShellApp = New-Object -ComObject Shell.Application

# The product's windows are a Godot process's; every other open window is foreign.
function Get-Windows {
  $product = @(); $foreign = @(); $names = @()
  foreach ($entry in [M600Capture]::Open()) {
    $process = Get-Process -Id $entry[1] -ErrorAction SilentlyContinue
    # A Godot console executable's console window is not the product's window.
    $console = [M600Capture]::Class($entry[0]) -match 'Console|CASCADIA'
    $mine = $null -ne $process -and $process.ProcessName -like 'Godot*' -and -not $console
    if ($mine) { $product += $entry[0] } else { $foreign += $entry[0] }
    # For index.json's "seen": which windows were open, by process and window class (no title, no path).
    $who = 'gone'; if ($null -ne $process) { $who = $process.ProcessName }
    $kind = 'foreign'; if ($mine) { $kind = 'product' }
    $names += "$kind $who/$([M600Capture]::Class($entry[0]))"
  }
  return @{ Product = $product; Foreign = $foreign; Names = $names }
}

# A line made safe to publish: paths and the names of the user, the run user and the machine become <path>; at most
# 200 characters.
function Get-Safe([string]$Line) {
  $line = [regex]::Replace($Line.Trim(), '[A-Za-z]:[\\/][^\s"'']*', '<path>')
  $line = [regex]::Replace($line, '\\\\[^\s"'']+', '<path>')
  foreach ($name in @($env:USERNAME, $env:COMPUTERNAME, 'm600run', 'runneradmin')) {
    if ($name) { $line = [regex]::Replace($line, [regex]::Escape($name), '<path>', 'IgnoreCase') }
  }
  if ($line.Length -gt 200) { $line = $line.Substring(0, 200) }
  return $line
}

# The driver's reason, made safe: its result line and first mismatches, or its last output line.
function Get-Reason([string[]]$Files) {
  foreach ($file in $Files) {
    if (-not (Test-Path -LiteralPath $file)) { continue }
    $lines = @(Get-Content -LiteralPath $file -ErrorAction SilentlyContinue | Where-Object { "$_".Trim() })
    if ($lines.Count -eq 0) { continue }
    # A played script's reason is its result line and the mismatches after it (capture_play.py prints at most five,
    # first mismatch first); any other output's reason is its last line.
    $at = -1
    for ($i = $lines.Count - 1; $i -ge 0; $i--) { if ("$($lines[$i])".Trim().StartsWith('M600_D02_RUN_')) { $at = $i; break } }
    if ($at -lt 0) { return (Get-Safe "$($lines[-1])") }
    return ((@($lines[$at..($lines.Count - 1)]) | Select-Object -First 6 | ForEach-Object { Get-Safe "$_" }) -join ' | ')
  }
  return ''
}
$Sha256 = [System.Security.Cryptography.SHA256]::Create()

# The desktop now, as PNG bytes.
function Get-Frame {
  $bitmap = New-Object System.Drawing.Bitmap $Screen.Width, $Screen.Height
  try {
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try { $graphics.CopyFromScreen($Screen.Left, $Screen.Top, 0, 0, $bitmap.Size) } finally { $graphics.Dispose() }
    $stream = New-Object System.IO.MemoryStream
    try { $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png); return , $stream.ToArray() } finally { $stream.Dispose() }
  } finally { $bitmap.Dispose() }
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$work = "$env:RUNNER_TEMP\m600-capture-work"
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $work | Out-Null

# The Jumble sample state's session fixture, which the scenes on it need (the probe's setup builds none).
$fixture = Start-Process -FilePath $Py -ArgumentList '-B renderer\shell\build_d02_fixtures.py --state wj-ia-300' `
  -WorkingDirectory $Repo -RedirectStandardOutput "$work\fixtures.log" -RedirectStandardError "$work\fixtures.log.err" `
  -NoNewWindow -PassThru
$null = $fixture.Handle
if (-not $fixture.WaitForExit(20 * 60000)) { & taskkill.exe /T /F /PID $fixture.Id | Out-Null }
$fixtureExit = 'timeout'; if ($fixture.HasExited) { $fixtureExit = "$($fixture.ExitCode)" }
$fixtureReason = ''; if ($fixtureExit -ne '0') { $fixtureReason = Get-Reason @("$work\fixtures.log.err", "$work\fixtures.log") }
Write-Host "fixture wj-ia-300: exit $fixtureExit $fixtureReason"

$index = [ordered]@{
  format  = 'magic600-windows-capture/1'
  commit  = "$env:GITHUB_SHA"
  desktop = "$($Screen.Width)x$($Screen.Height)"
  fps     = $Fps
  fixture = [ordered]@{ state = 'wj-ia-300'; exit = $fixtureExit; reason = $fixtureReason }
  note    = 'A runner without a GPU: the core does not run there, so a chrome-lane scene shows the chrome with no 4D picture. Pictures of the product on sample data, not Windows/DirectX or performance evidence. The product window is maximized to the desktop, which a script that names a window size may count as a mismatch.'
  scenes  = @()
}
$interval = [int](1000 / $Fps)
$number = 0
$Player = "$PSScriptRoot\capture_play.py"
foreach ($entry in $Scenes.Split(',')) {
  $number++
  $scene = $entry.Split(':')[0]
  $lane = 'chrome'; if ($entry.EndsWith(':core')) { $lane = 'core' }
  $folder = '{0:d2}-{1}-{2}' -f $number, $scene, $lane
  if (-not (Test-Path -LiteralPath "$Repo\renderer\shell\d02_scripts\$scene.json")) {
    $index.scenes += [ordered]@{ name = $folder; script = $scene; lane = $lane; exit = 'no such script'; reason = ''; seconds = 0; chrome_only = $null; window = ''; seen = @(); frames = @() }
    Write-Host "scene $folder`: no such script"
    continue
  }
  New-Item -ItemType Directory -Force -Path "$Out\$folder" | Out-Null
  $run = "$work\$folder"
  $ShellApp.MinimizeAll(); Start-Sleep -Milliseconds 800
  $proc = Start-Process -FilePath $Py -ArgumentList "-B `"$Player`" renderer\shell $scene `"$run`" wj-ia-300 $lane" `
    -WorkingDirectory $Repo -RedirectStandardOutput "$work\$folder.log" -RedirectStandardError "$work\$folder.log.err" `
    -NoNewWindow -PassThru
  $null = $proc.Handle   # keeps the exit code readable after the process ends
  $watch = [Diagnostics.Stopwatch]::StartNew()
  $frames = @(); $last = ''; $exit = $null; $arranged = @(); $window = ''; $seen = @()
  while ($true) {
    $at = $watch.ElapsedMilliseconds
    # Only the product's window may be open: maximize each new one, minimize anything else and drop that frame.
    $clear = $false
    try {
      $windows = Get-Windows
      foreach ($handle in $windows.Foreign) { [void][M600Capture]::ShowWindowAsync([IntPtr]$handle, 7) }   # SW_SHOWMINNOACTIVE
      $new = @($windows.Product | Where-Object { $arranged -notcontains $_ })
      foreach ($handle in $new) { [void][M600Capture]::ShowWindowAsync([IntPtr]$handle, 3); $arranged += $handle }   # SW_MAXIMIZE
      $clear = $windows.Product.Count -gt 0 -and $windows.Foreign.Count -eq 0 -and $new.Count -eq 0
      if ($clear) { $window = [M600Capture]::Rect($windows.Product[0]) }
      foreach ($name in $windows.Names) { if ($seen -notcontains $name -and $seen.Count -lt 24) { $seen += $name } }
    } catch { $note = 'error: ' + (Get-Safe "$($_.Exception.Message)"); if ($seen -notcontains $note -and $seen.Count -lt 24) { $seen += $note } }
    if ($clear -and $frames.Count -lt $MaxFrames) {
      try {
        $bytes = Get-Frame
        $digest = [BitConverter]::ToString($Sha256.ComputeHash($bytes))
        if ($digest -ne $last) {
          $file = '{0}/{1:d4}.png' -f $folder, ($frames.Count + 1)
          [IO.File]::WriteAllBytes("$Out\$($file.Replace('/', '\'))", $bytes)
          $frames += [ordered]@{ file = $file; ms = [int]$at }
          $last = $digest
        }
      } catch {
        $note = 'frame error: ' + (Get-Safe "$($_.Exception.Message)")
        if ($seen -notcontains $note -and $seen.Count -lt 24) { $seen += $note; Write-Host "scene $folder`: $note" }
      }
    }
    if ($proc.HasExited) { break }
    if ($at -gt $SceneMinutes * 60000) { & taskkill.exe /T /F /PID $proc.Id | Out-Null; $exit = 'timeout'; break }
    $spent = $watch.ElapsedMilliseconds - $at
    if ($spent -lt $interval) { Start-Sleep -Milliseconds ($interval - $spent) }
  }
  $watch.Stop()
  if ($null -eq $exit) { $proc.WaitForExit(); $exit = $proc.ExitCode }
  # Shell.cs logs this line when Godot gave the core no device: the frames then show the chrome alone.
  $chrome = $null
  if (Test-Path -LiteralPath "$run\godot.log") {
    $chrome = [bool]((Get-Content -LiteralPath "$run\godot.log" -Raw -ErrorAction SilentlyContinue) -match 'the core did not open')
  }
  $seconds = [int][Math]::Ceiling($watch.Elapsed.TotalSeconds)
  $reason = ''; if ("$exit" -ne '0') { $reason = Get-Reason @("$work\$folder.log", "$work\$folder.log.err") }
  $index.scenes += [ordered]@{ name = $folder; script = $scene; lane = $lane; exit = "$exit"; reason = $reason; seconds = $seconds; chrome_only = $chrome; window = $window; seen = $seen; frames = $frames }
  Write-Host "scene $folder`: exit $exit after $seconds s, $($frames.Count) frames, chrome only: $chrome, window $window. $reason"
}

[IO.File]::WriteAllText("$Out\index.json", ($index | ConvertTo-Json -Depth 6), (New-Object System.Text.UTF8Encoding $false))
$total = 0; foreach ($entry in $index.scenes) { $total += @($entry.frames).Count }
Write-Host "capture: $($index.scenes.Count) scenes, $total frames, desktop $($index.desktop)"
if ($total -eq 0) { throw 'no frame was taken' }

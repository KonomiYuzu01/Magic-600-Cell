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
# What it leaves in -Out, and nothing else: scene folders of PNG files and index.json
# (magic600-windows-capture/1): the commit, the desktop's size, and for each scene its script, exit code, seconds,
# whether the shell's log says the core did not open (chrome only), and its frames with their times in milliseconds
# from the scene's start. The driver's own output and logs stay in the runner's temporary folder and are not
# uploaded: they hold the runner's paths.
#
# It runs only on a GitHub-hosted runner, after setup. Windows PowerShell 5.1 syntax only.

param(
  [string]$Out = "$env:RUNNER_TEMP\m600-capture",
  # The tour, in order: the views and the palette; the Learn board; a preview and its twist on the base puzzle and
  # on a Jumble state; the panels (tuning in the right dock, documents, the key map, pinned cards, research);
  # the view's zoom and rotation; windowed sizes.
  [ValidatePattern('^[a-z0-9-]+(,[a-z0-9-]+)*$')]
  [string]$Scenes = 'smoke,d03-e-ladder,d03-b-preview,preview,twist-row,tuning,documents,key-map,pinned-cards,research-pane,zoom,rotate,fit-1280,layout-1280',
  [ValidateRange(1, 10)][int]$Fps = 5,
  [ValidateRange(1, 2000)][int]$MaxFrames = 240,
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
$Screen = [System.Windows.Forms.SystemInformation]::VirtualScreen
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

$index = [ordered]@{
  format  = 'magic600-windows-capture/1'
  commit  = "$env:GITHUB_SHA"
  desktop = "$($Screen.Width)x$($Screen.Height)"
  fps     = $Fps
  note    = 'A runner without a GPU: pictures of the product on sample data, not Windows/DirectX or performance evidence. A window larger than the desktop is cut at the desktop edge.'
  scenes  = @()
}
$interval = [int](1000 / $Fps)
$number = 0
foreach ($scene in $Scenes.Split(',')) {
  $number++
  $folder = '{0:d2}-{1}' -f $number, $scene
  if (-not (Test-Path -LiteralPath "$Repo\renderer\shell\d02_scripts\$scene.json")) {
    $index.scenes += [ordered]@{ name = $folder; script = $scene; exit = 'no such script'; seconds = 0; chrome_only = $null; frames = @() }
    Write-Host "scene $folder`: no such script"
    continue
  }
  New-Item -ItemType Directory -Force -Path "$Out\$folder" | Out-Null
  $run = "$work\$folder"
  $proc = Start-Process -FilePath $Py -ArgumentList "-B renderer\shell\d02_run.py --script $scene --out $run" `
    -WorkingDirectory $Repo -RedirectStandardOutput "$work\$folder.log" -RedirectStandardError "$work\$folder.log.err" `
    -NoNewWindow -PassThru
  $null = $proc.Handle   # keeps the exit code readable after the process ends
  $watch = [Diagnostics.Stopwatch]::StartNew()
  $frames = @(); $last = ''; $exit = $null
  while ($true) {
    $at = $watch.ElapsedMilliseconds
    if ($frames.Count -lt $MaxFrames) {
      try {
        $bytes = Get-Frame
        $digest = [BitConverter]::ToString($Sha256.ComputeHash($bytes))
        if ($digest -ne $last) {
          $file = '{0}/{1:d4}.png' -f $folder, ($frames.Count + 1)
          [IO.File]::WriteAllBytes("$Out\$($file.Replace('/', '\'))", $bytes)
          $frames += [ordered]@{ file = $file; ms = [int]$at }
          $last = $digest
        }
      } catch { Write-Host "scene $folder`: a frame was not taken at $at ms" }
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
  $index.scenes += [ordered]@{ name = $folder; script = $scene; exit = "$exit"; seconds = $seconds; chrome_only = $chrome; frames = $frames }
  Write-Host "scene $folder`: exit $exit after $seconds s, $($frames.Count) frames, chrome only: $chrome"
}

[IO.File]::WriteAllText("$Out\index.json", ($index | ConvertTo-Json -Depth 6), (New-Object System.Text.UTF8Encoding $false))
$total = 0; foreach ($entry in $index.scenes) { $total += @($entry.frames).Count }
Write-Host "capture: $($index.scenes.Count) scenes, $total frames, desktop $($index.desktop)"
if ($total -eq 0) { throw 'no frame was taken' }

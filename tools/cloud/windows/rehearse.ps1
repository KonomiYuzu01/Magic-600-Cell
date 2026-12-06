# Rehearses tools/cloud/gcp_run_windows.sh's Windows VM on a GitHub-hosted windows-2025 runner, through
# .github/workflows/cloud-rehearsal.yml, so that a change to startup.ps1 or run.ps1 is tried for free before a VM is
# paid for (owner, 6 December 2026). The runner runs Windows Server 2025, the VM's image family, with no GPU.
#
# It dot-sources startup.ps1, so the code under test is that file's own: Invoke-Main, Read-Params, Invoke-Setup and
# everything it calls, Watch-Run and Write-Summary, and run.ps1 as it is. It replaces only what a runner cannot do or
# must not do:
#   - Read-Metadata answers from $Metadata below instead of the metadata server: the probe suite, GPU none and no
#     private repository, as gcp_run_windows.sh sends them; m600-run-ps1 is this checkout's run.ps1;
#   - Start-Uploader and Sync-Logs upload nothing;
#   - Complete-Run writes exit_code and summary.txt as the real one does, then exits with the code and deletes
#     nothing;
#   - Restart-Computer and Stop-Computer do nothing.
#
# Phases, in the workflow's order:
#   facts    Read-only: the session, the display's modes and the preinstalled tools that setup could meet.
#   prepare  Makes the runner meet setup as the VM's fresh image does. The image has a newer CPython 3.14 installed
#            for all users, as separate MSI products with no bundle entry, and the CPython 3.14.7 installer refuses
#            to downgrade them (MSI error 1603). So prepare uninstalls every Python 3.14 product, bundles and MSI
#            products alike, and stops if one is left. Setup appends C:\dotnet and C:\rust\cargo\bin to the
#            machine PATH, behind the runner's own dotnet and cargo, so prepare puts the two folders first and setup
#            then leaves the PATH as it is.
#   setup    Invoke-Main without the marker, as SYSTEM in a scheduled task, as the guest agent runs startup.ps1:
#            the real setup, from the installs to the at-logon task. It ends where the VM reboots. -Suite picks the
#            suite: probe (the default), d03-run or d03-rerun.
#   seed     The d03 suites only, in the runner's session: the stand-in for the private repository (below).
#   start    In the runner's logged-on session. A runner cannot log the run user on, so the at-logon task cannot
#            fire: this saves the task's definition, disables the task and starts what it would start,
#            powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\m600\run.ps1, as the run user, with the
#            password that setup gave Winlogon. If the display offers no 2000x1200 mode, it first lowers
#            params.json's desktop_min to the largest mode and says so.
#   watch    Invoke-Main with the marker, as SYSTEM in a scheduled task: the real Watch-Run, which ends through
#            Complete-Run once run.ps1 writes exit_code. The rehearsal checks the two scripts, not the machine: it
#            passes when the watch ends with the probe's own code, 0 (passed), 1 (failed) or 32 (a desktop below
#            desktop_min), and probe.txt holds its PROBE and PROBE-HEADLESS lines. The probe's result is a finding about
#            the runner, which has no GPU, and the job summary reports it. Any other code fails the rehearsal.
#
# The d03 suites. The runner's logs are public, so no deploy key and no private repository reach it: a local bare
# repository, file:///C:/m600/rehearsal/private.git, stands in, seeded by rehearsal_d03.py beside this file (standard
# library only, run with the engine environment's Python) with a synthetic sealed list (ids zz-synth-*) and batch-1.
# run.ps1 waives its private URL check and its deploy key read only when the marker below exists and the URL is that
# file URL. Copy-Inputs copies no J0 inputs (no cloud call), so the batch's reach unit is refused. While the watch
# waits, this script plays the run's agents: once batch-1 is DONE it pushes batch-2 in a wrong format, and once that
# is DONE it pushes END. The watch's verdict for these suites is rehearsal_d03.py's: the watch ends 1 (failed or
# refused units, not a script error), and the bare repository's main holds what a run of those units must leave,
# REFERENCE included: run.ps1's reference gate (E-F13) plays the public reference batch before batch-1, and every
# chrome-lane unit must pass there. The runner has no GPU, so its warm-up fails and a window-lane reference unit is
# logged and excused; the reference mode reports it as not checked here, as the VM's gate plays it.
# Git refuses a repository that another user owns, and `-c safe.directory` does not reach upload-pack, so the seed
# makes the run user the bare repository's owner and names it in Git's system safe.directory for this session's own
# pushes.
#
# -AsSystem runs setup or watch in that scheduled task, prints the new lines of setup.log and run.log while it waits,
# and exits with the task's result.
#
# It runs only on a GitHub-hosted runner: setup creates a local user, sets AutoAdminLogon and turns off the lock
# screen and the display and sleep timeouts, which must never happen on the owner's computer. The session phases
# check GitHub's own variables; the SYSTEM phases, which see none of them, need the marker file that a checked
# session phase leaves in C:\, where only administrators can create a file.
#
# Windows PowerShell 5.1 syntax only. Nothing here prints the run user's password.

param(
  [Parameter(Mandatory = $true)][ValidateSet('facts', 'prepare', 'setup', 'seed', 'start', 'watch')][string]$Phase,
  [ValidateSet('probe', 'd03-run', 'd03-rerun')][string]$Suite = 'probe',
  # The seed's batch-1 (E-F8): the synthetic units, or the public reference batch renderer/shell/d03_reference/.
  [ValidateSet('synthetic', 'reference')][string]$Batch = 'synthetic',
  [switch]$AsSystem,
  [ValidatePattern('^[0-9a-f]{40}$')][string]$Sha,
  [ValidatePattern('^https://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\.git$')][string]$RepoUrl,
  [ValidatePattern('^[0-9]{1,20}$')][string]$RunId
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$RehearsalMarker = 'C:\m600-rehearsal.on'
# The d03 suites' stand-in for the private repository: run.ps1's $RehearsalPrivate is the same URL.
$RehearsalPrivate = 'file:///C:/m600/rehearsal/private.git'
$RehearsalBare = 'C:\m600\rehearsal\private.git'
$RehearsalAgent = 'C:\m600\rehearsal\agent'
$RehearsalSealedPath = 'adr-d03/sealed/rehearsal.json.gz.b64'
$RehearsalSealedSha = 'bb0b9293f72732154a0017ceccc23a3842afabdc518d739919a64d3f6630fa9f'   # rehearsal_d03.py sealed-sha
$RehearsalGit = 'C:\Program Files\Git\cmd\git.exe'
$RehearsalPy = 'C:\m600\repo\tools\.venv\engine\Scripts\python.exe'
$RehearsalGenerator = "$PSScriptRoot\rehearsal_d03.py"
# Which batch-1 the seed wrote, for the agent and the verdict, which run in other phases (E-F8).
$RehearsalBatchFile = 'C:\m600\rehearsal\batch.txt'
$TaskPending = 267011   # SCHED_S_TASK_HAS_NOT_RUN
$TaskRunning = 267009   # SCHED_S_TASK_RUNNING

function Assert-Runner {
  if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'rehearse.ps1 runs only on a GitHub-hosted runner (GITHUB_ACTIONS and RUNNER_ENVIRONMENT)'
  }
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class M600RehearsalDisplay {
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
  // As run.ps1's M600Display.Mode: the device name must be NULL, which PowerShell cannot pass to a string parameter.
  public static bool Mode(int modeNum, ref DEVMODE devMode) { return EnumDisplaySettings(null, modeNum, ref devMode); }
}
'@
# The primary display's modes as [width, height] pairs, the current one first.
function Get-DisplayModes {
  $modes = New-Object System.Collections.Generic.List[object]
  foreach ($i in @(-1) + (0..1999)) {
    $dm = New-Object M600RehearsalDisplay+DEVMODE
    $dm.dmSize = [Runtime.InteropServices.Marshal]::SizeOf([type]'M600RehearsalDisplay+DEVMODE')
    if (-not [M600RehearsalDisplay]::Mode($i, [ref]$dm)) { if ($i -ge 0) { break } else { continue } }
    if (-not ($modes | Where-Object { $_[0] -eq $dm.dmPelsWidth -and $_[1] -eq $dm.dmPelsHeight })) {
      $modes.Add(@($dm.dmPelsWidth, $dm.dmPelsHeight))
    }
  }
  return ,$modes
}

function Show-Facts {
  $me = [Security.Principal.WindowsIdentity]::GetCurrent()
  Write-Host "user $($me.Name), session $((Get-Process -Id $PID).SessionId), interactive $([Environment]::UserInteractive), image $env:ImageOS $env:ImageVersion"
  Get-Process -Name dwm, explorer, winlogon -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "process $($_.Name) in session $($_.SessionId)" }
  try { & quser.exe 2>&1 | ForEach-Object { Write-Host "quser: $_" } } catch { Write-Host "quser: $($_.Exception.Message)" }
  Get-CimInstance Win32_VideoController | ForEach-Object {
    Write-Host "adapter $($_.Name), driver $($_.DriverVersion), $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)"
  }
  $modes = Get-DisplayModes
  Write-Host ("display modes (current first): " + (($modes | ForEach-Object { '{0}x{1}' -f $_[0], $_[1] }) -join ' '))
  $roots = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
  Get-ItemProperty -Path $roots -ErrorAction SilentlyContinue |
    Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -match '^(Python 3\.14|Git |Microsoft Visual Studio|Visual Studio Build Tools|Microsoft \.NET SDK|Rust)' } |
    ForEach-Object { Write-Host "installed: $($_.DisplayName)" }
  Get-ChildItem -Path 'HKLM:\SOFTWARE\Python\PythonCore' -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "PythonCore $($_.PSChildName)" }
  foreach ($tool in 'git', 'python', 'dotnet', 'cargo', 'rustup') {
    $found = @(Get-Command "$tool.exe" -All -ErrorAction SilentlyContinue | ForEach-Object { $_.Source })
    Write-Host "$tool on PATH: $($found -join '; ')"
  }
  Write-Host "machine PATH: $([Environment]::GetEnvironmentVariable('Path', 'Machine'))"
  Get-PSDrive -PSProvider FileSystem | ForEach-Object { Write-Host ("drive {0}: {1:N1} GB free" -f $_.Name, ($_.Free / 1GB)) }
  $winlogon = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
  foreach ($name in 'AutoAdminLogon', 'DefaultUserName') {
    if ($winlogon.PSObject.Properties[$name]) { Write-Host "Winlogon $name = $($winlogon.$name)" }
  }
}

# The preinstalled CPython 3.14, which setup's 3.14.7 installer would have to downgrade, is uninstalled: bundles
# first, through their own quiet uninstall, then every MSI product left, by its product code, as the bundle itself
# would remove them. The image keeps no bundle entry for its CPython, so msiexec gets what the bundle gives each
# package: IGNOREDEPENDENCIES=ALL, as the packages may still name the bundle as a dependent, and TARGETDIR, the
# folder that PythonCore\3.14\InstallPath names. The packages go in the bundle's chain backwards, so the
# Executables and the Core Interpreter, which register that folder, go last: the rehearsal of 1279d0a7 removed them
# in registry order, and the five packages after them failed with MSI error 1603. A failed removal prints the lines
# of its msiexec log before the failing action. Other versions stay.
function Remove-PreinstalledPython {
  $roots = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
  $named = { param($pattern) @(Get-ItemProperty -Path $roots -ErrorAction SilentlyContinue | Where-Object {
    $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -match $pattern }) }
  foreach ($bundle in (& $named '^Python 3\.14\.[0-9]+ \((64|32)-bit\)$')) {
    $command = $null
    if ($bundle.PSObject.Properties['QuietUninstallString']) { $command = $bundle.QuietUninstallString }
    elseif ($bundle.PSObject.Properties['UninstallString']) { $command = "$($bundle.UninstallString) /quiet" }
    if (-not $command) { Write-Host "rehearsal: $($bundle.DisplayName) has no uninstall command"; continue }
    $proc = Start-Process -FilePath cmd.exe -ArgumentList '/d', '/s', '/c', "`"$command`"" -Wait -PassThru -NoNewWindow
    Write-Host "rehearsal: uninstalled the bundle $($bundle.DisplayName): exit $($proc.ExitCode)"
  }
  $folder = $null
  $key = 'HKLM:\SOFTWARE\Python\PythonCore\3.14\InstallPath'
  if (Test-Path -LiteralPath $key) { $folder = "$((Get-Item -LiteralPath $key).GetValue(''))".TrimEnd('\') }
  Write-Host "rehearsal: the preinstalled CPython 3.14 is in '$folder'"
  $order = 'Add to Path', 'pip Bootstrap', 'Utility Scripts', 'Tcl/Tk Support', 'Documentation', 'Test Suite',
    'Standard Library', 'Development Libraries', 'Executables', 'Core Interpreter'
  $products = @(& $named '^Python 3\.14\.[0-9]+ .+ \((64|32)-bit\)$' | Sort-Object {
    [Array]::IndexOf($order, ($_.DisplayName -replace '^Python 3\.14\.[0-9]+ (.+) \((64|32)-bit\)$', '$1')) })
  foreach ($product in $products) {
    if ($product.PSChildName -notmatch '^\{[0-9A-Fa-f-]{36}\}$') { Write-Host "rehearsal: $($product.DisplayName) is not an MSI product"; continue }
    $log = Join-Path ([IO.Path]::GetTempPath()) "m600-uninstall-$($product.PSChildName).log"
    $arguments = @('/x', $product.PSChildName, '/qn', '/norestart', 'IGNOREDEPENDENCIES=ALL', '/l*v', "`"$log`"")
    if ($folder) { $arguments += "TARGETDIR=`"$folder`"" }
    $proc = Start-Process -FilePath msiexec.exe -ArgumentList $arguments -Wait -PassThru -NoNewWindow
    Write-Host "rehearsal: uninstalled $($product.DisplayName) ($($product.PSChildName)): exit $($proc.ExitCode)"
    if ($proc.ExitCode -notin @(0, 1605, 3010) -and (Test-Path -LiteralPath $log)) {
      $lines = @(Get-Content -LiteralPath $log)
      $at = -1
      for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match 'Return value 3') { $at = $i; break } }
      if ($at -ge 0) { $lines[[Math]::Max(0, $at - 15)..$at] | ForEach-Object { Write-Host "  msiexec: $_" } }
    }
  }
  $left = @(& $named '^Python 3\.14\.')
  foreach ($entry in $left) { Write-Host "rehearsal: still installed: $($entry.DisplayName)" }
  Get-ChildItem -Path 'HKLM:\SOFTWARE\Python\PythonCore' -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "rehearsal: PythonCore $($_.PSChildName)" }
  if ($left.Count -gt 0) { throw 'a preinstalled Python 3.14 is still installed; setup would fail to install CPython 3.14.7' }
}

# The d03 helpers. Git's own output goes to the job's log; it holds no secret, as nothing here has one.
function Invoke-RehearsalGit([string[]]$Arguments) {
  $ErrorActionPreference = 'Continue'
  & $RehearsalGit @Arguments 2>&1 | ForEach-Object { Write-Host "  git: $_" }
  if ($LASTEXITCODE -ne 0) { throw "git $($Arguments -join ' ') exited $LASTEXITCODE" }
}
function Invoke-Generator([string[]]$Arguments) {
  $ErrorActionPreference = 'Continue'
  & $RehearsalPy -I -B $RehearsalGenerator @Arguments 2>&1 | ForEach-Object { Write-Host "  $_" }
  return $LASTEXITCODE
}
function Get-RehearsalParams { return (Get-Content -Raw -LiteralPath 'C:\m600\params.json' | ConvertFrom-Json) }
function Get-RehearsalBatch {
  try { return ((Get-Content -Raw -LiteralPath $RehearsalBatchFile -ErrorAction Stop) + '').Trim() } catch { return 'synthetic' }
}
function Get-RunTree($P) { if ($P.suite -eq 'd03-rerun') { return 'rerun' } else { return 'run' } }
function Push-Agent([string]$Message) {
  Invoke-RehearsalGit @('-C', $RehearsalAgent, 'add', '-A')
  Invoke-RehearsalGit @('-C', $RehearsalAgent, '-c', 'user.name=m600 rehearsal', '-c', 'user.email=m600-rehearsal@invalid', 'commit', '--quiet', '-m', $Message)
  Send-Agent
}
# Pushes the agent's commits, rebasing on run.ps1's pushes first; the seed's first push meets an empty repository,
# whose pull fails and is passed over.
function Send-Agent {
  for ($try = 1; $try -le 5; $try++) {
    try { Invoke-RehearsalGit @('-C', $RehearsalAgent, 'pull', '--quiet', '--rebase', 'origin', 'main') }
    catch { Write-Host "rehearsal: pull before the push, try $try`: $($_.Exception.Message)" }
    try { Invoke-RehearsalGit @('-C', $RehearsalAgent, 'push', '--quiet', 'origin', 'HEAD:main'); return }
    catch { Write-Host "rehearsal: push, try $try`: $($_.Exception.Message)"; Start-Sleep -Seconds 10 }
  }
  throw "the agent's push failed five times"
}
# The agent's commits that main does not hold yet (after a pull), as a number; -1 when git cannot tell.
function Get-AgentAhead {
  $ErrorActionPreference = 'Continue'
  $count = & $RehearsalGit -C $RehearsalAgent rev-list --count origin/main..HEAD 2>$null
  if ($LASTEXITCODE -ne 0) { return -1 }
  return [int]("$count".Trim())
}
# The seed: the bare repository, owned by the run user, with the synthetic list and batch-1 on main.
function Initialize-Private {
  $P = Get-RehearsalParams
  if ($P.suite -notlike 'd03-*' -or "$($P.private_repo)" -cne $RehearsalPrivate) { throw 'the seed phase is for a d03 suite with the rehearsal URL' }
  if (Test-Path -LiteralPath $RehearsalBare) { throw 'the bare repository exists: the seed runs once, on a fresh runner' }
  New-Item -ItemType Directory -Force -Path 'C:\m600\rehearsal' | Out-Null
  Invoke-RehearsalGit @('config', '--system', '--add', 'safe.directory', ($RehearsalBare -replace '\\', '/'))
  Invoke-RehearsalGit @('init', '--quiet', '--bare', '--initial-branch=main', $RehearsalBare)
  Invoke-RehearsalGit @('clone', '--quiet', '-c', 'core.autocrlf=false', $RehearsalPrivate, $RehearsalAgent)
  Set-Content -LiteralPath $RehearsalBatchFile -Value $Batch -Encoding ASCII
  $seed = @('seed', $RehearsalAgent, '--tree', (Get-RunTree $P), '--run-id', $P.run_id)
  if ($Batch -eq 'reference') { $seed += '--reference' }
  if ((Invoke-Generator $seed) -ne 0) { throw 'rehearsal_d03.py seed failed' }
  Push-Agent "rehearsal: the synthetic sealed list and the $Batch batch-1"
  & icacls.exe $RehearsalBare /setowner $RunUser /T /C /Q | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "icacls /setowner exited $LASTEXITCODE" }
  & icacls.exe $RehearsalBare /grant "${RunUser}:(OI)(CI)F" /T /C /Q | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "icacls /grant exited $LASTEXITCODE" }
  Write-Host "rehearsal: $RehearsalPrivate holds batch-1 of adr-d03/$(Get-RunTree $P)/$($P.run_id), owned by $RunUser"
}
# The run's agents, while the watch waits: batch-2 after batch-1's DONE, END after batch-2's. Never ends the watch.
function Step-Agent {
  try {
    $P = Get-RehearsalParams
    if ($P.suite -notlike 'd03-*' -or -not (Test-Path -LiteralPath $RehearsalAgent)) { return }
    Invoke-RehearsalGit @('-C', $RehearsalAgent, 'pull', '--quiet', '--rebase', 'origin', 'main')
    # A commit whose push failed on an earlier pass goes out before anything new is written.
    if ((Get-AgentAhead) -gt 0) { Send-Agent; Write-Host 'rehearsal: the agent pushed an earlier commit' }
    $tree = Get-RunTree $P
    $run = Join-Path $RehearsalAgent "adr-d03\$tree\$($P.run_id)"
    $where = @($RehearsalAgent, '--tree', $tree, '--run-id', $P.run_id)
    # After END the VM writes report.json; the judge's file then lets it write the judged report (E-F5) at once.
    if ((Test-Path -LiteralPath "$run\report.json") -and -not (Test-Path -LiteralPath "$run\judged.json")) {
      if ((Invoke-Generator (@('judged') + $where)) -ne 0) { throw 'rehearsal_d03.py judged failed' }
      Push-Agent 'rehearsal: judged.json'
      Write-Host 'rehearsal: the agent pushed judged.json'
      return
    }
    # The reference batch (E-F8) has no batch-2: END follows batch-1's DONE.
    if ((Get-RehearsalBatch) -eq 'reference') {
      if ((Test-Path -LiteralPath "$run\batch-1\DONE") -and -not (Test-Path -LiteralPath "$run\END")) {
        if ((Invoke-Generator (@('end') + $where)) -ne 0) { throw 'rehearsal_d03.py end failed' }
        Push-Agent 'rehearsal: END'
        Write-Host 'rehearsal: the agent pushed END'
      }
      return
    }
    if ((Test-Path -LiteralPath "$run\batch-1\DONE") -and -not (Test-Path -LiteralPath "$run\batch-2")) {
      if ((Invoke-Generator (@('batch2') + $where)) -ne 0) { throw 'rehearsal_d03.py batch2 failed' }
      Push-Agent 'rehearsal: batch-2, in a wrong format'
      Write-Host 'rehearsal: the agent pushed batch-2'
    } elseif ((Test-Path -LiteralPath "$run\batch-2\DONE") -and -not (Test-Path -LiteralPath "$run\END")) {
      if ((Invoke-Generator (@('end') + $where)) -ne 0) { throw 'rehearsal_d03.py end failed' }
      Push-Agent 'rehearsal: END'
      Write-Host 'rehearsal: the agent pushed END'
    }
  } catch { Write-Host "rehearsal: the agent: $($_.Exception.Message)" }
}
# The d03 verdict: rehearsal_d03.py's checks on a fresh checkout of the bare repository's main.
function Get-D03Verdict([int]$Code) {
  $P = Get-RehearsalParams
  $check = 'C:\m600\rehearsal\verdict'
  try { Invoke-RehearsalGit @('clone', '--quiet', '-c', 'core.autocrlf=false', $RehearsalPrivate, $check) }
  catch { Write-Host "rehearsal: $($_.Exception.Message)"; return 1 }
  $temps = @(Get-ChildItem -LiteralPath 'C:\Users' -Directory -Filter 'm600run*' -ErrorAction SilentlyContinue |
    ForEach-Object { '--temp'; "$($_.FullName)\AppData\Local\Temp" })
  $kind = 'verdict'; if ((Get-RehearsalBatch) -eq 'reference') { $kind = 'reference-verdict' }
  if ($kind -eq 'reference-verdict') {
    $verdict = Invoke-Generator @($kind, $check, '--tree', (Get-RunTree $P), '--run-id', $P.run_id, '--code', "$Code",
      '--logs', 'C:\m600\logs')
  } else {
    $verdict = Invoke-Generator (@($kind, $check, '--tree', (Get-RunTree $P), '--run-id', $P.run_id, '--code', "$Code",
      '--logs', 'C:\m600\logs', '--key', 'C:\m600\key') + $temps)
  }
  if ($verdict -eq 0) { return 0 }
  return 1
}

# The watch phase's verdict on the scripts (see the header): for the probe, 0 when the watch ended with the probe's own
# code and probe.txt holds both lines, else 1; for the d03 suites, Get-D03Verdict's.
function Get-RehearsalVerdict([int]$Code) {
  $suite = 'probe'
  try { $suite = (Get-RehearsalParams).suite } catch { }
  if ($suite -like 'd03-*') { return (Get-D03Verdict $Code) }
  $probe = @(Get-Content -LiteralPath 'C:\m600\logs\probe.txt' -ErrorAction SilentlyContinue)
  $window = @($probe | Where-Object { $_ -like 'PROBE adapter=*' })
  $headless = @($probe | Where-Object { $_ -like 'PROBE-HEADLESS *' })
  if ($Code -in @(0, 1, 32) -and $window.Count -eq 1 -and $headless.Count -eq 1) {
    Write-Host "rehearsal: the scripts ran end to end; the probe ended with $Code, a finding about this runner"
    return 0
  }
  Write-Host "rehearsal: the watch ended with $Code, and probe.txt has $($window.Count) PROBE and $($headless.Count) PROBE-HEADLESS lines"
  return 1
}

# The lines of a log that are new since the last call.
function Show-NewLines([string]$Path, [hashtable]$Shown) {
  if (-not (Test-Path -LiteralPath $Path)) { return }
  $lines = @(Get-Content -LiteralPath $Path -ErrorAction SilentlyContinue)
  $from = 0
  if ($Shown.ContainsKey($Path)) { $from = $Shown[$Path] }
  for ($i = $from; $i -lt $lines.Count; $i++) { Write-Host "  $([IO.Path]::GetFileName($Path)): $($lines[$i])" }
  $Shown[$Path] = $lines.Count
}
# Runs this script's setup or watch phase as SYSTEM in a scheduled task and waits for it, printing the new lines of
# setup.log and run.log. Returns the task's result: the phase's exit code.
function Invoke-AsSystem([string]$Arguments) {
  $name = "m600-rehearsal-$Phase"
  $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $Arguments
  $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
  $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Hours 3) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
  Register-ScheduledTask -TaskName $name -Action $action -Principal $principal -Settings $settings -Force | Out-Null
  Start-ScheduledTask -TaskName $name | Out-Null
  Write-Host "rehearsal: started the $name task as SYSTEM"
  $shown = @{}
  $began = Get-Date
  while ($true) {
    Start-Sleep -Seconds 20
    foreach ($log in 'setup.log', 'run.log') { Show-NewLines "C:\m600\logs\$log" $shown }
    if ($Phase -eq 'watch') { Step-Agent }
    $state = (Get-ScheduledTask -TaskName $name).State
    $result = [int64](Get-ScheduledTaskInfo -TaskName $name).LastTaskResult
    if ("$state" -ne 'Running' -and $result -ne $TaskRunning -and $result -ne $TaskPending) { break }
    if (((Get-Date) - $began).TotalMinutes -gt 200) { Write-Host "rehearsal: $name still runs after 200 minutes"; return 1 }
  }
  foreach ($log in 'setup.log', 'run.log') { Show-NewLines "C:\m600\logs\$log" $shown }
  Write-Host ('rehearsal: the {0} task ended with {1} (0x{1:x})' -f $name, $result)
  if ($result -ge 0 -and $result -le 255) { return [int]$result }
  return 1
}

if ($Phase -eq 'facts') {
  Assert-Runner
  Show-Facts
  exit 0
}

if ($Phase -eq 'prepare') {
  Assert-Runner
  Remove-PreinstalledPython
  $path = [Environment]::GetEnvironmentVariable('Path', 'Machine')
  $rest = @($path -split ';' | Where-Object { $_ -and $_ -ne 'C:\dotnet' -and $_ -ne 'C:\rust\cargo\bin' })
  [Environment]::SetEnvironmentVariable('Path', ((@('C:\dotnet', 'C:\rust\cargo\bin') + $rest) -join ';'), 'Machine')
  Write-Host "rehearsal: the machine PATH starts $(([Environment]::GetEnvironmentVariable('Path', 'Machine') -split ';' | Select-Object -First 3) -join ';')"
  exit 0
}

if ($AsSystem) {
  Assert-Runner
  if ($Phase -notin @('setup', 'watch')) { throw "-AsSystem runs the setup or the watch phase, not $Phase" }
  $arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Phase $Phase"
  if ($Phase -eq 'setup') {
    if (-not $Sha -or -not $RepoUrl -or -not $RunId) { throw 'the setup phase needs -Sha, -RepoUrl and -RunId' }
    $arguments += " -Sha $Sha -RepoUrl $RepoUrl -RunId $RunId -Suite $Suite"
  }
  Set-Content -LiteralPath $RehearsalMarker -Value $RunId -Encoding ASCII
  $result = Invoke-AsSystem $arguments
  if ($Phase -eq 'watch') { exit (Get-RehearsalVerdict $result) }
  exit $result
}

if ($Phase -eq 'seed') {
  Assert-Runner
} elseif ($Phase -eq 'start') {
  Assert-Runner
} else {
  if (-not (Test-Path -LiteralPath $RehearsalMarker)) {
    throw "rehearse.ps1 -Phase $Phase runs only in the task that -AsSystem registers on a GitHub-hosted runner"
  }
  if (-not [Security.Principal.WindowsIdentity]::GetCurrent().IsSystem) { throw "the $Phase phase runs as SYSTEM" }
}

# Shadows of the two cmdlets, defined before the dot-source so that nothing startup.ps1 runs can restart or power off
# the runner.
function Restart-Computer { param([switch]$Force) Log 'rehearsal: no restart (the VM reboots here into the run user session)' }
function Stop-Computer { param([switch]$Force) Log 'rehearsal: no power-off' }

$M600Rehearsal = $true
. "$PSScriptRoot\startup.ps1"

# The metadata of a probe VM, as gcp_run_windows.sh sets it (instance/zone and instance/machine-type are full paths
# there too, and Read-Params keeps their last part).
$Metadata = @{
  'instance/name'                     = 'm600-rehearsal'
  'instance/zone'                     = 'projects/0/zones/github-hosted'
  'project/project-id'                = 'rehearsal'
  'instance/machine-type'             = 'projects/0/machineTypes/github-hosted-windows-2025'
  'instance/attributes/m600-sha'      = $Sha
  'instance/attributes/m600-suite'    = 'probe'
  'instance/attributes/m600-run-id'   = "rehearsal-$RunId"
  'instance/attributes/m600-dest'     = 'gs://rehearsal-m600-runs/not-uploaded'
  'instance/attributes/m600-bucket'   = 'gs://rehearsal-m600-runs'
  'instance/attributes/m600-repo'     = $RepoUrl
  'instance/attributes/m600-deadline' = (Get-Date).ToUniversalTime().AddHours(3).ToString('yyyy-MM-ddTHH:mm:ssZ')
  'instance/attributes/m600-gpu'      = 'none'
}
# A d03 suite's VM has its private repository and sealed list; here, the stand-in and the synthetic list.
if ($Suite -ne 'probe') {
  $Metadata['instance/attributes/m600-suite'] = $Suite
  $Metadata['instance/attributes/m600-private-repo'] = $RehearsalPrivate
  $Metadata['instance/attributes/m600-secret'] = 'rehearsal-no-secret'
  $Metadata['instance/attributes/m600-sealed-path'] = $RehearsalSealedPath
  $Metadata['instance/attributes/m600-sealed-sha256'] = $RehearsalSealedSha
}

# The replacements. Each keeps the original's contract; only the cloud calls are gone.
function Read-Metadata([string]$Key, [switch]$Optional) {
  if ($Key -eq 'instance/attributes/m600-run-ps1') { return [IO.File]::ReadAllText("$PSScriptRoot\run.ps1") }
  if ($Metadata.ContainsKey($Key) -and "$($Metadata[$Key])".Length -gt 0) { return [string]$Metadata[$Key] }
  if ($Optional) { return $null }
  throw "metadata: could not read $Key"
}
function Start-Uploader([string]$Dest) { Log 'rehearsal: no upload' }
function Copy-Inputs($P) {
  New-Item -ItemType Directory -Force -Path "$Root\inputs" | Out-Null
  Log 'rehearsal: no J0 reach inputs (no cloud call); a reach unit is refused'
}
function Sync-Logs([string]$Dest) { return $false }
function Complete-Run([string]$Code, $P) {
  $ErrorActionPreference = 'Continue'
  Log "exit=$Code"
  Set-Content -LiteralPath "$Logs\exit_code" -Value $Code -Encoding ASCII
  Get-Job | Stop-Job -ErrorAction SilentlyContinue
  Write-Summary $Code $P
  Log 'rehearsal: the logs stay on the runner; nothing is uploaded and no VM is deleted'
  exit ([int]$Code)
}

function Start-RunUser {
  if (-not (Test-Path -LiteralPath $Marker)) { throw 'setup has not finished: there is no marker' }
  # The at-logon task as setup registered it, for the record, then disabled: a second run.ps1 would take the first
  # one's run-started file for a restart.
  Export-ScheduledTask -TaskName 'm600-run' | Set-Content -LiteralPath "$Logs\rehearsal-task.xml" -Encoding UTF8
  $task = Get-ScheduledTask -TaskName 'm600-run'
  Write-Host ("rehearsal: task m600-run runs '{0} {1}' as {2} ({3}, {4}) at the logon of {5}" -f $task.Actions[0].Execute,
    $task.Actions[0].Arguments, $task.Principal.UserId, $task.Principal.LogonType, $task.Principal.RunLevel, $task.Triggers[0].UserId)
  Disable-ScheduledTask -TaskName 'm600-run' | Out-Null

  $modes = Get-DisplayModes
  Write-Host ("rehearsal: display modes (current first): " + (($modes | ForEach-Object { '{0}x{1}' -f $_[0], $_[1] }) -join ' '))
  if (-not ($modes | Where-Object { $_[0] -ge 2000 -and $_[1] -ge 1200 })) {
    $largest = $modes | Sort-Object { $_[0] * $_[1] } -Descending | Select-Object -First 1
    $P = Get-Content -Raw -LiteralPath $Params | ConvertFrom-Json
    $P.desktop_min = '{0}x{1}' -f $largest[0], $largest[1]
    $P | ConvertTo-Json | Set-Content -LiteralPath $Params -Encoding UTF8
    $note = "rehearsal: the runner's display offers no 2000x1200 mode; params.json's desktop_min is lowered to $($P.desktop_min)"
    Write-Host $note
    Add-Content -LiteralPath "$Logs\rehearsal.txt" -Value $note -Encoding UTF8
  }

  # Start-Process -Credential goes through the Secondary Logon service, which a runner image may have disabled.
  try { Set-Service -Name seclogon -StartupType Manual; Start-Service -Name seclogon } catch { Write-Host "rehearsal: seclogon: $($_.Exception.Message)" }
  # The run user's password as setup gave it to Winlogon; it goes only into the credential.
  $credential = New-Object Management.Automation.PSCredential("$env:COMPUTERNAME\$RunUser",
    (ConvertTo-SecureString (Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon').DefaultPassword -AsPlainText -Force))
  $proc = Start-Process -FilePath 'powershell.exe' -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $Root\run.ps1" `
    -Credential $credential -LoadUserProfile -WorkingDirectory "$env:SystemRoot\System32" -PassThru
  $credential = $null
  $session = 'unknown'
  try { $session = $proc.SessionId } catch { }
  Write-Host "rehearsal: started run.ps1 as $RunUser (process $($proc.Id) in session $session)"
  Add-Content -LiteralPath "$Logs\rehearsal.txt" -Value "rehearsal: run.ps1 started as $RunUser in session $session" -Encoding UTF8
}

switch ($Phase) {
  'setup' {
    if (Test-Path -LiteralPath $Marker) { throw 'the marker exists: setup runs once, on a fresh runner' }
    Invoke-Main   # Read-Params, then Invoke-Setup, which exits 0 where the VM reboots
    throw 'Invoke-Main returned without an exit'
  }
  'seed' { Initialize-Private }
  'start' { Start-RunUser }
  'watch' {
    if (-not (Test-Path -LiteralPath $Marker)) { throw 'setup has not finished: there is no marker' }
    Invoke-Main   # Watch-Run, which ends through Complete-Run
    throw 'Invoke-Main returned without an exit'
  }
}

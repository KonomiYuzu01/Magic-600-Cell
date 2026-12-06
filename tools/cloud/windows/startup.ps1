# The startup script of tools/cloud/gcp_run_windows.sh's Windows VM (metadata key windows-startup-script-ps1). The
# guest agent runs it as SYSTEM at every boot (https://docs.cloud.google.com/compute/docs/instances/startup-scripts/windows).
#
# First boot (no C:\m600\setup.done):
#   - reads the instance metadata (m600-* keys that gcp_run_windows.sh sets) into C:\m600\params.json, which holds
#     no secret;
#   - downloads each installer and checks its pinned hash before it runs it; a mismatch stops the run and is logged;
#   - installs Visual Studio Build Tools (C++ workload and a Windows SDK), Git for Windows, CPython 3.14.7, the .NET
#     SDK 10.0.401 and Rust 1.100.0 through rustup-init, unpacks Godot 4.7.2 .NET and dxc as the lockfile pins them,
#     and installs the engine environment and the renderer-spike environment's CMake and Ninja from their hashed
#     requirements (tools/cloud/requirements_subset.py copies those two entries);
#   - clones the public repository at the commit and builds the product with renderer/shell/build_product.py, and for the
#     d03 suites the D02 session fixture of state wj-ia-300 with renderer/shell/build_d02_fixtures.py (E-F4);
#   - for the d03 suites, copies J0's reach inputs from gs://<project>-m600-runs/inputs/j0-reach/;
#   - creates the local user m600run with a random password that is never logged, sets AutoAdminLogon, keeps
#     Server Manager from opening, and asks run.ps1 for a desktop of at least 2000x1200 (a console session's mode is
#     set from inside it, so run.ps1 sets it at logon and records the mode);
#   - registers an at-logon interactive task that runs C:\m600\run.ps1 (metadata key m600-run-ps1), writes the
#     marker and reboots.
# Later boots see the marker and skip setup: they sync the logs every ten minutes while run.ps1 plays the suite in
# the logged-on session, then write summary.txt, upload the logs and delete the VM.
#
# Exit codes in summary.txt: 0 the suite passed; 1 the suite ran and failed; 10 to 19 setup (see Fail-Setup calls);
# 20 halted on unreadable or malformed metadata (Stop-Halted);
# 30 run.ps1 did not start within 20 minutes of the reboot (setup.log then records the task, the sessions and the
# logon values, never the password); 31 the VM restarted during the run (from run.ps1's start time, which is before
# this boot); 35 run.ps1's process ended without writing an exit code; 32 to 59 otherwise run.ps1 (see run.ps1);
# 60 the cap was near and the suite had not ended.
#
# Windows PowerShell 5.1 syntax only (the image's powershell.exe). Nothing here prints the run user's password, the
# deploy key or a token.
#
# A change to this file or run.ps1 is rehearsed for free before a VM runs it: .github/workflows/cloud-rehearsal.yml
# runs this file's own setup and watch, and run.ps1's probe, on a GitHub-hosted windows-2025 runner through
# rehearse.ps1.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # Invoke-WebRequest's progress bar slows downloads many times over
Set-StrictMode -Version 3
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Root = 'C:\m600'
$Logs = "$Root\logs"
$Downloads = "$Root\downloads"
$Repo = "$Root\repo"
$Marker = "$Root\setup.done"
$Params = "$Root\params.json"
$RunUser = 'm600run'
New-Item -ItemType Directory -Force -Path $Logs, $Downloads | Out-Null

# --- pins: begin (tests/test_gcp_run.py checks that every download below is one of these and is hash-checked) ---
# Each Hash is the file's digest in lowercase hex, checked with Get-FileHash before the file is run or unpacked.
$Pins = @{
  # Git for Windows 2.56.1(2): the release asset Git-2.56.1.2-64-bit.exe of
  # https://github.com/git-for-windows/git/releases/tag/v2.56.1.windows.2 (the version https://gitforwindows.org/
  # offered on 6 December 2026); SHA-256 of a download made on 6 December 2026.
  git = @{ Url = 'https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/Git-2.56.1.2-64-bit.exe'
           Algorithm = 'SHA256'; Hash = '4666c08263a3d9e2b2631cc27a4b4b4fac67ce9815470b8fe10219dc09bd8b1f' }
  # CPython 3.14.7, the engine-python entry of tools/toolchain.lock.json: the Windows installer of
  # https://www.python.org/downloads/release/python-3147/ (https://www.python.org/ftp/python/3.14.7/); SHA-256 of a
  # download made on 6 December 2026.
  python = @{ Url = 'https://www.python.org/ftp/python/3.14.7/python-3.14.7-amd64.exe'
              Algorithm = 'SHA256'; Hash = '9d9eb2709ef81bf5cd30db3c2096bdbc4ea10087c22e62f27d356b36f6ae9649' }
  # The .NET SDK 10.0.401 (runtime 10.0.12), the win-x64 zip and its SHA-512 as Microsoft publishes them in
  # https://builds.dotnet.microsoft.com/dotnet/release-metadata/10.0/releases.json; a download made on 6 December
  # 2026 matched it.
  dotnet = @{ Url = 'https://builds.dotnet.microsoft.com/dotnet/Sdk/10.0.401/dotnet-sdk-10.0.401-win-x64.zip'
              Algorithm = 'SHA512'
              Hash = '24b670ad3d923bfcf47df6c3b034152398b42f6dbc388e10d783aee1cfb5e5817d399fc0ae2a12cfa822a55e61d34830ccb15c50ef6efee437ab874bb7c79430' }
  # rustup-init 1.29.3 for x86_64-pc-windows-msvc and its published SHA-256, the content of
  # https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-pc-windows-msvc/rustup-init.exe.sha256 (download
  # pattern: https://rust-lang.github.io/rustup/installation/other.html); a download made on 6 December 2026 matched.
  rustup = @{ Url = 'https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-pc-windows-msvc/rustup-init.exe'
              Algorithm = 'SHA256'; Hash = '38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db' }
  # Visual Studio 2022 Build Tools 17.14.45 (10 November 2026), the fixed-version bootstrapper listed under "Fixed
  # version bootstrappers" on https://learn.microsoft.com/en-us/visualstudio/releases/2022/release-history; its URL
  # carries the file's SHA-256, and a download made on 6 December 2026 matched it. The bootstrapper installs that
  # version only and verifies the payloads it fetches against the version's signed manifest
  # (https://learn.microsoft.com/en-us/visualstudio/install/use-command-line-parameters-to-install-visual-studio).
  vsbuildtools = @{ Url = 'https://download.visualstudio.microsoft.com/download/pr/95995f57-8355-4ff5-8d90-a7e1669fb3b3/310c13b8238876afb4e823a91112230ee2d2c5a45c431d4062af7aadedff9c4c/vs_BuildTools.exe'
                    Algorithm = 'SHA256'; Hash = '310c13b8238876afb4e823a91112230ee2d2c5a45c431d4062af7aadedff9c4c' }
  # The NVIDIA GRID (RTX vWS) driver of the T4 fallback: vGPU 20.2, Windows driver 596.86, the Windows example of
  # https://docs.cloud.google.com/compute/docs/gpus/install-grid-drivers. NVIDIA validates release 20.2 on Windows
  # Server 2025 guests (https://docs.nvidia.com/vgpu/20.0/grid-vgpu-release-notes-vmware-vsphere/validated-platforms.html).
  # The hash is Google's own, from the .sha256 file beside the installer; checked on 6 December 2026 against a download
  # (749,032,456 bytes) and the object's MD5 and CRC32C.
  grid = @{ Url = 'https://storage.googleapis.com/nvidia-drivers-us-public/GRID/vGPU20.2/596.86_grid_win10_win11_server2022_server_2025_dch_64bit_international.exe'
            Algorithm = 'SHA256'; Hash = '4b926d9e8f6ba1f391da436a1724e1d104081d6ea6a9604c77738caa201a9627' }
}
# Godot 4.7.2 .NET and dxc are pinned by tools/toolchain.lock.json at the commit (entries godot and dxc), and read
# from it after the clone; Godot is the zip that .github/workflows/windows-headless.yml checks against the godot
# entry's installer_sha256.
$GodotUrl = 'https://github.com/godotengine/godot/releases/download/4.7.2-stable/Godot_v4.7.2-stable_mono_win64.zip'
$PythonVersion = '3.14.7'
$DotnetVersion = '10.0.401'
$RustToolchain = '1.100.0'   # the Rust that CI uses, as gcp_run.sh pins it
# --- pins: end ---

function Log([string]$Message) {
  $line = '{0} {1}' -f (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'), $Message
  Add-Content -LiteralPath "$Logs\setup.log" -Value $line -Encoding UTF8
}

# The metadata server: https://docs.cloud.google.com/compute/docs/metadata/querying-metadata
function Read-Metadata([string]$Key, [switch]$Optional) {
  for ($try = 1; $try -le 5; $try++) {
    try {
      $value = Invoke-RestMethod -UseBasicParsing -Headers @{ 'Metadata-Flavor' = 'Google' } -TimeoutSec 10 `
        -Uri "http://metadata.google.internal/computeMetadata/v1/$Key"
      if ($value -is [string] -and $value.Length -gt 0) { return $value }
    } catch {
      if ($Optional -and $_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 404) { return $null }
    }
    Start-Sleep -Seconds 5
  }
  if ($Optional) { return $null }
  throw "metadata: could not read $Key"
}

# Run a program with arguments that this script built or validated (no quotes, no shell), its output to a log file.
function Invoke-Logged([string]$Exe, [string[]]$Arguments, [string]$LogName, [int]$TimeoutMinutes = 180) {
  $out = "$Logs\$LogName.log"; $err = "$Logs\$LogName.err.log"
  $quoted = ($Arguments | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join ' '
  $proc = Start-Process -FilePath $Exe -ArgumentList $quoted -RedirectStandardOutput $out -RedirectStandardError $err `
    -NoNewWindow -PassThru
  $null = $proc.Handle   # keeps the exit code readable after the process ends
  if (-not $proc.WaitForExit($TimeoutMinutes * 60000)) {
    & taskkill.exe /T /F /PID $proc.Id | Out-Null
    Log "$LogName timed out after $TimeoutMinutes minutes"
    return 124
  }
  $proc.WaitForExit()
  return $proc.ExitCode
}

# Download one pinned file and check its hash before anything uses it. A pin without a hash is refused.
function Get-Pinned([string]$Name, [hashtable]$Pin, [string]$OutFile) {
  if (-not $Pin.Url -or -not $Pin.Hash) { throw "refused: $Name has no pinned URL and hash" }
  Invoke-WebRequest -UseBasicParsing -Uri $Pin.Url -OutFile $OutFile
  $actual = (Get-FileHash -Algorithm $Pin.Algorithm -LiteralPath $OutFile).Hash.ToLowerInvariant()
  if ($actual -ne $Pin.Hash) {
    Remove-Item -LiteralPath $OutFile -Force
    throw "hash mismatch: $Name $($Pin.Algorithm) is $actual, but the pin is $($Pin.Hash)"
  }
  Log "verified $Name ($($Pin.Algorithm) $actual)"
}

function Add-MachinePath([string]$Dir) {
  $path = [Environment]::GetEnvironmentVariable('Path', 'Machine')
  if (($path -split ';') -notcontains $Dir) { [Environment]::SetEnvironmentVariable('Path', "$path;$Dir", 'Machine') }
  if (($env:Path -split ';') -notcontains $Dir) { $env:Path = "$env:Path;$Dir" }
}
function Set-MachineEnv([string]$Name, [string]$Value) {
  [Environment]::SetEnvironmentVariable($Name, $Value, 'Machine')
  Set-Item -Path "env:$Name" -Value $Value
}

# --- logs and summary: begin ---
function Find-Gcloud {
  $cmd = Get-Command gcloud.cmd -ErrorAction SilentlyContinue
  if ($cmd) { return $cmd.Source }
  foreach ($dir in @("${env:ProgramFiles(x86)}\Google\Cloud SDK", "$env:ProgramFiles\Google\Cloud SDK")) {
    $exe = "$dir\google-cloud-sdk\bin\gcloud.cmd"
    if (Test-Path -LiteralPath $exe) { return $exe }
  }
  return $null
}
# https://docs.cloud.google.com/sdk/gcloud/reference/storage/rsync
# Windows PowerShell 5.1 turns a native program's stderr into a terminating error when it is redirected under
# $ErrorActionPreference = 'Stop', so each function that redirects gcloud's output sets 'Continue' for itself.
function Sync-Logs([string]$Dest) {
  $ErrorActionPreference = 'Continue'
  $gcloud = Find-Gcloud
  if (-not $gcloud -or -not $Dest) { return $false }
  & $gcloud storage rsync $Logs "$Dest/logs" --recursive --quiet *> $null
  return ($LASTEXITCODE -eq 0)
}
function Start-Uploader([string]$Dest) {
  $gcloud = Find-Gcloud
  if (-not $gcloud) { Log 'gcloud is not on this image: logs are not uploaded'; return }
  Start-Job -ArgumentList $gcloud, $Logs, $Dest -ScriptBlock {
    param($Gcloud, $LogDir, $To)
    while ($true) { Start-Sleep -Seconds 600; & $Gcloud storage rsync $LogDir "$To/logs" --recursive --quiet *> $null }
  } | Out-Null
}
function Write-Summary([string]$Code, $P) {
  $lines = New-Object System.Collections.Generic.List[string]
  $lines.Add("suite $($P.suite) at $($P.sha)")
  $lines.Add("exit code $Code")
  $lines.Add("start $($P.start), end $((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')) (UTC)")
  $lines.Add("machine $($P.machine_type), GPU $($P.gpu); functional evidence only, never Windows/DirectX evidence")
  if (Test-Path -LiteralPath "$Logs\probe.txt") { Get-Content -LiteralPath "$Logs\probe.txt" | Select-Object -First 3 | ForEach-Object { $lines.Add($_) } }
  if (Test-Path -LiteralPath "$Logs\batches.txt") {
    $batches = @(Get-Content -LiteralPath "$Logs\batches.txt")
    $lines.Add("batches: $($batches.Count)")
    $batches | Select-Object -First 10 | ForEach-Object { $lines.Add("  $_") }
  }
  $failures = @()
  if (Test-Path -LiteralPath "$Logs\failures.txt") { $failures = @(Get-Content -LiteralPath "$Logs\failures.txt" | Select-Object -Unique) }
  if ($failures.Count -eq 0) { $lines.Add('failures: none recorded') }
  elseif ($failures.Count -gt 10) { $lines.Add("failures: $($failures.Count), the first 10:") }
  else { $lines.Add("failures: $($failures.Count)") }
  $failures | Select-Object -First 10 | ForEach-Object { $lines.Add("  $_") }
  $lines.Add('sha256 of the logs:')
  Get-ChildItem -LiteralPath $Logs -File | Where-Object { $_.Name -ne 'summary.txt' } | Sort-Object Name | ForEach-Object {
    $lines.Add(('  {0}  {1}' -f (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLowerInvariant(), $_.Name))
  }
  Set-Content -LiteralPath "$Logs\summary.txt" -Value $lines -Encoding UTF8
}
# The end of every path: exit code, summary, final upload, then the VM deletes itself. A halt (Stop-Halted) ends the
# same way.
function Complete-Run([string]$Code, $P) {
  $ErrorActionPreference = 'Continue'
  Log "exit=$Code"
  Set-Content -LiteralPath "$Logs\exit_code" -Value $Code -Encoding ASCII
  Get-Job | Stop-Job -ErrorAction SilentlyContinue
  Write-Summary $Code $P
  $uploaded = $false
  for ($try = 1; $try -le 3 -and -not $uploaded; $try++) { $uploaded = Sync-Logs $P.dest; if (-not $uploaded) { Start-Sleep 30 } }
  if (-not $uploaded) { Log 'the final upload failed' }
  # https://docs.cloud.google.com/sdk/gcloud/reference/compute/instances/delete; the VM's own role binding can take
  # minutes to apply (https://docs.cloud.google.com/iam/docs/access-change-propagation), so retry for ten minutes.
  $gcloud = Find-Gcloud
  for ($try = 1; $try -le 10 -and $gcloud; $try++) {
    & $gcloud compute instances delete $P.name "--zone=$($P.zone)" --quiet *> $null
    if ($LASTEXITCODE -eq 0) { exit 0 }
    Start-Sleep -Seconds 60
  }
  Log 'the VM could not delete itself; --max-run-duration deletes it at the cap'
  exit 1
}
# A halt: metadata or params.json that cannot be read or is malformed. The run never goes on with a bad value, but
# it still writes its summary, uploads its logs and deletes its VM through Complete-Run, from the metadata keys it can
# read, so a halted run costs nothing more and leaves no m600-* VM to block the next one. Only when the VM's own name
# or zone cannot be read does it power off; that VM must then be deleted by hand (tools/cloud/README.md).
function Stop-Halted([string]$Why) {
  $ErrorActionPreference = 'Continue'
  Log "stopping: $Why"
  Add-Content -LiteralPath "$Logs\failures.txt" -Value "halted: $Why" -Encoding UTF8
  $known = [ordered]@{ suite = 'unknown'; sha = 'unknown'; gpu = 'unknown'; machine_type = 'unknown'; dest = $null
                       name = $null; zone = $null; start = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ') }
  $name = Read-Metadata 'instance/name' -Optional
  if ($name -match '^m600-[a-z0-9-]+$') { $known.name = $name }
  $zone = (Read-Metadata 'instance/zone' -Optional) -replace '^.*/', ''
  if ($zone -match '^[a-z]+-[a-z]+[0-9]+-[a-z]$') { $known.zone = $zone }
  $dest = Read-Metadata 'instance/attributes/m600-dest' -Optional
  if ($dest -match '^gs://[a-z0-9-]+-m600-runs/[A-Za-z0-9-]+$') { $known.dest = $dest }
  $sha = Read-Metadata 'instance/attributes/m600-sha' -Optional
  if ($sha -match '^[0-9a-f]{40}$') { $known.sha = $sha }
  $suite = Read-Metadata 'instance/attributes/m600-suite' -Optional
  if ($suite -in @('probe', 'd03-run', 'd03-rerun')) { $known.suite = $suite }
  if ($known.name -and $known.zone) { Complete-Run '20' ([pscustomobject]$known) }
  Log 'the VM cannot read its own name or zone: powering off (--max-run-duration does not delete a stopped VM: delete it by hand)'
  Set-Content -LiteralPath "$Logs\exit_code" -Value '20' -Encoding ASCII
  Stop-Computer -Force
  exit 1
}
# --- logs and summary: end ---

function Fail-Setup([int]$Code, [string]$Why, $P) {
  Log "setup failed: $Why"
  Add-Content -LiteralPath "$Logs\failures.txt" -Value "setup: $Why" -Encoding UTF8
  Complete-Run "$Code" $P
}

function Read-Params {
  $p = [ordered]@{}
  try {
    $p.name = Read-Metadata 'instance/name'
    $p.zone = (Read-Metadata 'instance/zone') -replace '^.*/', ''
    $p.project = Read-Metadata 'project/project-id'
    $p.machine_type = (Read-Metadata 'instance/machine-type') -replace '^.*/', ''
    foreach ($key in 'sha', 'suite', 'run-id', 'dest', 'bucket', 'repo', 'deadline', 'gpu') {
      $p[$key.Replace('-', '_')] = Read-Metadata "instance/attributes/m600-$key"
    }
    $p.private_repo = Read-Metadata 'instance/attributes/m600-private-repo' -Optional
    $p.secret = Read-Metadata 'instance/attributes/m600-secret' -Optional
    $p.sealed_path = Read-Metadata 'instance/attributes/m600-sealed-path' -Optional
    $p.sealed_sha256 = Read-Metadata 'instance/attributes/m600-sealed-sha256' -Optional
  } catch {
    Stop-Halted "$($_.Exception.Message)"
  }
  if ($p.sha -notmatch '^[0-9a-f]{40}$') { Stop-Halted 'metadata m600-sha is not a commit sha' }
  if ($p.suite -notin @('probe', 'd03-run', 'd03-rerun')) { Stop-Halted "unknown suite $($p.suite)" }
  if ($p.gpu -notin @('none', 't4')) { Stop-Halted "unknown GPU $($p.gpu)" }
  if ($p.suite -eq 'probe' -and ($p.private_repo -or $p.secret -or $p.sealed_path -or $p.sealed_sha256)) {
    Stop-Halted 'the probe never reads the private repository'
  }
  if ($p.suite -like 'd03-*') {
    if (-not $p.private_repo -or -not $p.secret) { Stop-Halted 'a d03 suite needs m600-private-repo and m600-secret' }
    if ($p.sealed_path -notmatch '^adr-d03/sealed/[A-Za-z0-9._-]+\.json\.gz\.b64$') { Stop-Halted 'metadata m600-sealed-path is malformed' }
    if ($p.sealed_sha256 -cnotmatch '^[0-9a-f]{64}$') { Stop-Halted 'metadata m600-sealed-sha256 is not a SHA-256' }
  }
  $p.start = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  $p.repo_dir = $Repo
  $p.run_user = $RunUser
  # The probe's least desktop; run.ps1 lowers it to 1920x1200 for the d03 suites ($D03Desktop), whose units play a
  # 1880x1080 window (solve_test.py's PLAYED_RESOLUTION, CS Q10).
  $p.desktop_min = '2000x1200'   # J1 and J0 open 2000x1200 windows
  return [pscustomobject]$p
}

function Grant-Folder([string]$Path, [string]$Right) {
  & icacls.exe $Path /grant "${RunUser}:(OI)(CI)$Right" /T /C /Q | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "icacls $Path failed" }
}

function Install-Tools($P) {
  if ($P.gpu -eq 't4') {
    # The fallback's GRID driver comes first, so that a T4 run whose driver fails stops before an hour of setup. Google's
    # Windows script (GoogleCloudPlatform/compute-gpu-installation, windows/install_gpu_driver.ps1) runs the package with
    # /s /n (silent, no restart) and only warns on an exit code other than 0. NVIDIA's setup answers 0, or 1 when it
    # needs a restart (https://docs.nvidia.com/datacenter/tesla/driver-installation-guide/latest/windows.html). Any
    # other code stops the run only when no NVIDIA display adapter came up. Setup restarts the VM into the run user's
    # session later in any case, and run.ps1's probe logs nvidia-smi's licence and driver model.
    Get-Pinned 'grid' $Pins.grid "$Downloads\grid.exe"
    $code = Invoke-Logged "$Downloads\grid.exe" @('/s', '/n') 'install-grid' 30
    $nvidia = @(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -like 'NVIDIA*' })
    foreach ($a in $nvidia) { Log "display adapter after the GRID install: $($a.Name) ($($a.DriverVersion))" }
    if ($code -ne 0 -and $code -ne 1 -and $nvidia.Count -eq 0) {
      throw "the GRID driver installer exited $code, and no NVIDIA display adapter came up" }
    Log "installed the GRID driver (exit $code)"
  }
  # Visual Studio Build Tools before rustup-init, which otherwise offers to install Visual Studio itself.
  Get-Pinned 'vsbuildtools' $Pins.vsbuildtools "$Downloads\vs_BuildTools.exe"
  $code = Invoke-Logged "$Downloads\vs_BuildTools.exe" @('--quiet', '--wait', '--norestart', '--nocache',
    '--add', 'Microsoft.VisualStudio.Workload.VCTools', '--add', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
    '--add', 'Microsoft.VisualStudio.Component.Windows11SDK.26100') 'install-vsbuildtools'
  if ($code -ne 0 -and $code -ne 3010) { throw "Visual Studio Build Tools exited $code" }

  Get-Pinned 'git' $Pins.git "$Downloads\git.exe"
  $code = Invoke-Logged "$Downloads\git.exe" @('/VERYSILENT', '/NORESTART', '/NOCANCEL', '/SP-', '/SUPPRESSMSGBOXES',
    '/DIR=C:\Program Files\Git') 'install-git'
  if ($code -ne 0) { throw "Git for Windows exited $code" }
  Add-MachinePath 'C:\Program Files\Git\cmd'

  Get-Pinned 'python' $Pins.python "$Downloads\python.exe"
  # The installer prints nothing; its bundle log, with each package's log beside it, says why an install failed
  # (an MSI error such as 1603 does not).
  $code = Invoke-Logged "$Downloads\python.exe" @('/quiet', 'InstallAllUsers=1', 'TargetDir=C:\Python314', 'PrependPath=0',
    'Include_test=0', 'Include_launcher=0', 'Shortcuts=0', '/log', "$Logs\install-python-bundle.log") 'install-python'
  if ($code -ne 0) { throw "CPython exited $code" }

  Get-Pinned 'dotnet' $Pins.dotnet "$Downloads\dotnet.zip"
  Expand-Archive -LiteralPath "$Downloads\dotnet.zip" -DestinationPath 'C:\dotnet' -Force
  Set-MachineEnv 'DOTNET_ROOT' 'C:\dotnet'
  Set-MachineEnv 'DOTNET_CLI_TELEMETRY_OPTOUT' '1'
  Set-MachineEnv 'DOTNET_NOLOGO' '1'
  Add-MachinePath 'C:\dotnet'

  Get-Pinned 'rustup' $Pins.rustup "$Downloads\rustup-init.exe"
  Set-MachineEnv 'RUSTUP_HOME' 'C:\rust\rustup'
  Set-MachineEnv 'CARGO_HOME' 'C:\rust\cargo'
  $code = Invoke-Logged "$Downloads\rustup-init.exe" @('-y', '--no-modify-path', '--profile', 'minimal',
    '--default-toolchain', $RustToolchain) 'install-rust'
  if ($code -ne 0) { throw "rustup-init exited $code" }
  Add-MachinePath 'C:\rust\cargo\bin'
}

function Test-Versions {
  $python = (& 'C:\Python314\python.exe' -c 'import platform;print(platform.python_version())').Trim()
  if ($python -ne $PythonVersion) { throw "CPython is $python, not $PythonVersion" }
  $dotnet = (& 'C:\dotnet\dotnet.exe' --version).Trim()
  if ($dotnet -ne $DotnetVersion) { throw ".NET SDK is $dotnet, not $DotnetVersion" }
  $rustc = (& 'C:\rust\cargo\bin\rustc.exe' --version)
  if ($rustc -notmatch "^rustc $([regex]::Escape($RustToolchain)) ") { throw "rustc is $rustc, not $RustToolchain" }
  & git --version | Set-Content -LiteralPath "$Logs\identity.txt" -Encoding UTF8
  @("python $python", "dotnet $dotnet", $rustc, (& 'C:\rust\cargo\bin\cargo.exe' --version)) |
    Add-Content -LiteralPath "$Logs\identity.txt" -Encoding UTF8
}

function Install-Pinned-By-Lockfile {
  $tools = (Get-Content -Raw -LiteralPath "$Repo\tools\toolchain.lock.json" | ConvertFrom-Json).tools
  $engine = $tools | Where-Object { $_.id -eq 'engine-python' }
  if ($engine.python.version -ne $PythonVersion) { throw "the lockfile pins CPython $($engine.python.version), this script $PythonVersion" }

  # Godot, checked as .github/workflows/windows-headless.yml checks it.
  $godot = $tools | Where-Object { $_.id -eq 'godot' }
  if ($GodotUrl -notlike "*/download/$($godot.version)-stable/*") { throw "the lockfile pins Godot $($godot.version), not $GodotUrl" }
  Get-Pinned 'godot' @{ Url = $GodotUrl; Algorithm = 'SHA256'; Hash = $godot.installer_sha256 } "$Downloads\godot.zip"
  Expand-Archive -LiteralPath "$Downloads\godot.zip" -DestinationPath "$Root\godot" -Force
  $consoles = @(Get-ChildItem -Path "$Root\godot\*\Godot_v$($godot.version)-stable_mono_win64_console.exe")
  if ($consoles.Count -ne 1) { throw "expected one Godot console executable in the zip, found $($consoles.Count)" }

  # dxc: the archive-zip-hashed entry's url and sha256, unpacked to its dest in the checkout.
  $dxc = $tools | Where-Object { $_.id -eq 'dxc' }
  Get-Pinned 'dxc' @{ Url = $dxc.url; Algorithm = 'SHA256'; Hash = $dxc.sha256 } "$Downloads\dxc.zip"
  $dest = Join-Path $Repo ($dxc.dest -replace '/', '\')
  Expand-Archive -LiteralPath "$Downloads\dxc.zip" -DestinationPath $dest -Force
  foreach ($file in $dxc.required_files) {
    if (-not (Test-Path -LiteralPath (Join-Path $dest ($file -replace '/', '\')))) { throw "dxc: $file is missing" }
  }

  # The engine environment (NumPy) from its hashed requirements, as CI installs it, and the renderer-spike
  # environment with only the CMake and Ninja that renderer/core/build.cmd uses, copied with their hashes from its
  # requirements: the file also pins flip-evaluator, which has no wheel for CPython 3.14 on Windows. Every wheel is
  # checked against its pinned hash.
  $spike = "$Root\renderer-spike-build.txt"
  $code = Invoke-Logged 'C:\Python314\python.exe' @('-I', '-B', "$Repo\tools\cloud\requirements_subset.py",
    "$Repo\tools\python\renderer-spike.txt", $spike, 'cmake', 'ninja') 'requirements-subset'
  if ($code -ne 0) { throw "requirements_subset.py exited $code" }
  foreach ($venv in @(@('engine', "$Repo\tools\python\engine.txt"), @('renderer-spike', $spike))) {
    $dir = "$Repo\tools\.venv\$($venv[0])"
    $code = Invoke-Logged 'C:\Python314\python.exe' @('-m', 'venv', $dir) "venv-$($venv[0])"
    if ($code -ne 0) { throw "python -m venv $($venv[0]) exited $code" }
    $code = Invoke-Logged "$dir\Scripts\python.exe" @('-m', 'pip', 'install', '--no-deps', '--only-binary=:all:',
      '--require-hashes', '--disable-pip-version-check', '-r', $venv[1]) "pip-$($venv[0])"
    if ($code -ne 0) { throw "pip install for $($venv[0]) exited $code" }
  }
  return $consoles[0].FullName
}

function Build-Product([string]$GodotConsole) {
  # build_product.py builds with cargo --locked --offline; cargo fetch --locked first downloads the crates that
  # Cargo.lock pins, each checked against the lockfile's checksum.
  foreach ($manifest in @('rust\Cargo.toml', 'renderer\bridge\Cargo.toml')) {
    $code = Invoke-Logged 'C:\rust\cargo\bin\cargo.exe' @('fetch', '--locked', '--manifest-path', "$Repo\$manifest") "cargo-fetch-$(($manifest -split '\\')[0])"
    if ($code -ne 0) { throw "cargo fetch for $manifest exited $code" }
  }
  Push-Location $Repo
  try {
    $code = Invoke-Logged "$Repo\tools\.venv\engine\Scripts\python.exe" @('-B', 'renderer\shell\build_product.py',
      '--godot', $GodotConsole) 'build'
  } finally { Pop-Location }
  if ($code -ne 0) { throw "build_product.py exited $code" }
}

# E-F4: the D02 session fixtures the d03 suites' units need, written by renderer/shell/build_d02_fixtures.py with the
# bridge's release writer that build_product.py built (no window and no GPU). wj-ia-300 is the state of
# researcher/lj1-cap. A fixture that fails leaves its units not run (solve_test.py exits 4); setup goes on.
function Build-Fixtures {
  Push-Location $Repo
  try {
    $code = Invoke-Logged "$Repo\tools\.venv\engine\Scripts\python.exe" @('-B', 'renderer\shell\build_d02_fixtures.py',
      '--state', 'wj-ia-300') 'build-fixtures'
  } catch { $code = "error ($($_.Exception.Message))" } finally { Pop-Location }
  Log "D02 fixtures: build_d02_fixtures.py exited $code"
}

function New-RunUser {
  # A random password that is never logged and is kept only where AutoAdminLogon reads it: Winlogon's DefaultPassword,
  # a plain registry value that local users can generally read, the run user included. The VM is deleted with it,
  # and the account is a standard user of this VM only.
  $bytes = New-Object byte[] 30
  [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
  $Password = [Convert]::ToBase64String($bytes) + 'a9!'
  if (Get-LocalUser -Name $RunUser -ErrorAction SilentlyContinue) { Remove-LocalUser -Name $RunUser }
  New-LocalUser -Name $RunUser -Password (ConvertTo-SecureString $Password -AsPlainText -Force) -PasswordNeverExpires `
    -AccountNeverExpires -Description 'Magic 600 Cell run user (tools/cloud)' | Out-Null
  Add-LocalGroupMember -Group 'Users' -Member $RunUser
  # https://learn.microsoft.com/en-us/troubleshoot/windows-server/user-profiles-and-logon/turn-on-automatic-logon
  $winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
  Set-ItemProperty -Path $winlogon -Name 'AutoAdminLogon' -Value '1' -Type String
  Set-ItemProperty -Path $winlogon -Name 'DefaultUserName' -Value $RunUser -Type String
  Set-ItemProperty -Path $winlogon -Name 'DefaultDomainName' -Value $env:COMPUTERNAME -Type String
  Set-ItemProperty -Path $winlogon -Name 'DefaultPassword' -Value $Password -Type String
  $Password = $null
  Log "created the local user $RunUser and set AutoAdminLogon (the password is not logged)"
}

function Set-RegistryDword([string]$Key, [string]$Name, [int]$Value) {
  # The key is created only when it is missing. New-Item -Force on a key that already exists replaces it, deleting its
  # values and subkeys first; the probe of 6 December 2026 failed in Set-Desktop with that delete's error ("Cannot
  # delete a subkey tree because the subkey does not exist."), after the product build had passed.
  if (-not (Test-Path -LiteralPath $Key)) { New-Item -Path $Key -Force | Out-Null }
  Set-ItemProperty -LiteralPath $Key -Name $Name -Value $Value -Type DWord
}

# Each step is logged and recorded as a failure when it fails, and never ends setup: the run user needs none of them
# to start, and the probe shows what a missing one costs.
function Set-Desktop {
  $steps = [ordered]@{
    # Server Manager stays closed at logon: the per-machine value and its scheduled task.
    'Server Manager value' = { Set-RegistryDword 'HKLM:\SOFTWARE\Microsoft\ServerManager' 'DoNotOpenServerManagerAtLogon' 1 }
    'Server Manager task' = { Disable-ScheduledTask -TaskPath '\Microsoft\Windows\Server Manager\' -TaskName 'ServerManager' -ErrorAction SilentlyContinue | Out-Null }
    # No lock screen, no display or sleep timeout: a locked console has no DWM composition for the product window.
    'no lock screen' = { Set-RegistryDword 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Personalization' 'NoLockScreen' 1 }
    'no display timeout' = { & powercfg.exe /change monitor-timeout-ac 0 | Out-Null; if ($LASTEXITCODE -ne 0) { throw "powercfg exited $LASTEXITCODE" } }
    'no sleep timeout' = { & powercfg.exe /change standby-timeout-ac 0 | Out-Null; if ($LASTEXITCODE -ne 0) { throw "powercfg exited $LASTEXITCODE" } }
  }
  foreach ($name in $steps.Keys) {
    try { & $steps[$name]; Log "desktop: $name" }
    catch {
      Log "desktop: $name failed: $($_.Exception.Message)"
      Add-Content -LiteralPath "$Logs\failures.txt" -Value "setup: desktop: $name failed: $($_.Exception.Message)" -Encoding UTF8
    }
  }
}

function Register-RunTask {
  # run.ps1 comes from the launching checkout (metadata key m600-run-ps1); the run user may read it, not change it.
  $script = Read-Metadata 'instance/attributes/m600-run-ps1'
  Set-Content -LiteralPath "$Root\run.ps1" -Value $script -Encoding UTF8
  & icacls.exe "$Root\run.ps1" /inheritance:r /grant:r 'SYSTEM:F' 'Administrators:F' "${RunUser}:RX" /Q | Out-Null
  $user = "$env:COMPUTERNAME\$RunUser"
  $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -File $Root\run.ps1"
  $trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
  $trigger.Delay = 'PT1M'   # the first sign-in of a new profile settles before run.ps1 sets the desktop
  $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
  $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
  Register-ScheduledTask -TaskName 'm600-run' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
  Log 'registered the at-logon task m600-run'
}

# J0's reach inputs, which the owner uploads apart (tools/cloud/README.md). A missing folder fails only the reach
# units, in run.ps1. https://docs.cloud.google.com/sdk/gcloud/reference/storage/cp
function Copy-Inputs($P) {
  $ErrorActionPreference = 'Continue'
  New-Item -ItemType Directory -Force -Path "$Root\inputs" | Out-Null
  $gcloud = Find-Gcloud
  if (-not $gcloud) { Log 'J0 reach inputs: gcloud is not on this image'; return }
  & $gcloud storage cp --recursive "$($P.bucket)/inputs/j0-reach" "$Root\inputs\" *> "$Logs\inputs.log"
  Log "J0 reach inputs: gcloud storage cp exited $LASTEXITCODE"
}

function Invoke-Setup($P) {
  $P | ConvertTo-Json | Set-Content -LiteralPath $Params -Encoding UTF8
  Log "setup of $($P.suite) at $($P.sha) on $($P.name) ($($P.machine_type), GPU $($P.gpu)) in $($P.zone)"
  Start-Uploader $P.dest
  try { Install-Tools $P } catch { Fail-Setup 10 "installing the tools: $($_.Exception.Message)" $P }
  try {
    $code = Invoke-Logged 'C:\Program Files\Git\cmd\git.exe' @('clone', '--quiet', $P.repo, $Repo) 'clone'
    if ($code -ne 0) { throw "git clone exited $code" }
    $code = Invoke-Logged 'C:\Program Files\Git\cmd\git.exe' @('-C', $Repo, 'checkout', '--quiet', $P.sha) 'checkout'
    if ($code -ne 0) { throw "git checkout exited $code" }
    $head = (& 'C:\Program Files\Git\cmd\git.exe' -C $Repo rev-parse HEAD).Trim()
    if ($head -ne $P.sha) { throw "HEAD is $head" }
  } catch { Fail-Setup 13 "cloning the public repository: $($_.Exception.Message)" $P }
  try { $godot = Install-Pinned-By-Lockfile } catch { Fail-Setup 14 "the lockfile's tools: $($_.Exception.Message)" $P }
  try { Test-Versions } catch { Fail-Setup 15 "the tool versions: $($_.Exception.Message)" $P }
  try { Build-Product $godot } catch { Fail-Setup 16 "the product build: $($_.Exception.Message)" $P }
  if ($P.suite -like 'd03-*') { Build-Fixtures }
  if ($P.suite -like 'd03-*') { Copy-Inputs $P }
  try {
    New-RunUser
    New-Item -ItemType Directory -Force -Path "$Root\work" | Out-Null
    Grant-Folder $Repo 'M'
    Grant-Folder "$Root\work" 'M'
    Grant-Folder $Logs 'M'
    if (Test-Path -LiteralPath "$Root\inputs") { Grant-Folder "$Root\inputs" 'RX' }
    Grant-Folder "$Root\godot" 'RX'
    Set-Desktop
    Register-RunTask
  } catch { Fail-Setup 17 "the run user and desktop: $($_.Exception.Message)" $P }
  Set-Content -LiteralPath $Marker -Value $P.start -Encoding ASCII
  Log 'setup done; rebooting into the run user session'
  Sync-Logs $P.dest | Out-Null
  Restart-Computer -Force
  exit 0
}

# What a run that never started leaves to go on: the at-logon task's last run, the sessions and the Winlogon values
# (never the password), into setup.log.
function Write-LogonFacts {
  $ErrorActionPreference = 'Continue'
  try {
    $info = Get-ScheduledTaskInfo -TaskName 'm600-run'
    Log ("task m600-run: state {0}, last run {1}, last result {2}, next run {3}" -f (Get-ScheduledTask -TaskName 'm600-run').State,
      $info.LastRunTime, $info.LastTaskResult, $info.NextRunTime)
  } catch { Log "task m600-run: $($_.Exception.Message)" }
  try { & quser.exe 2>&1 | ForEach-Object { Log "quser: $_" } } catch { Log "quser: $($_.Exception.Message)" }
  try {
    $winlogon = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
    foreach ($name in 'AutoAdminLogon', 'DefaultUserName', 'DefaultDomainName', 'AutoLogonCount', 'LastUsedUsername') {
      if ($winlogon.PSObject.Properties[$name]) { Log "Winlogon $name = $($winlogon.$name)" }
    }
    Log "Winlogon DefaultPassword is set: $([bool]$winlogon.PSObject.Properties['DefaultPassword'])"
  } catch { Log "Winlogon: $($_.Exception.Message)" }
  Get-Process -Name explorer, LogonUI -ErrorAction SilentlyContinue | ForEach-Object { Log "process $($_.Name) in session $($_.SessionId)" }
}

# Later boots: wait for run.ps1, keep the logs synced, then summary, upload and self-delete.
# run.ps1's exit code, or $null while there is none: a read that meets run.ps1 writing the file, or a file not yet
# written whole, waits for the next check instead of ending the run with a wrong code.
function Read-ExitCode {
  if (-not (Test-Path -LiteralPath "$Logs\exit_code")) { return $null }
  try { $text = ((Get-Content -LiteralPath "$Logs\exit_code" -Raw -ErrorAction Stop) + '').Trim() } catch { return $null }
  if ($text -match '^[0-9]{1,3}$') { return $text }
  return $null
}

function Watch-Run($P) {
  Log "boot after setup: watching the run"
  Start-Uploader $P.dest
  $boot = Get-Date
  # A run that started before this boot was cut by a restart (31), whichever of this loop and run.ps1 sees it first.
  $lastBoot = (Get-CimInstance -ClassName Win32_OperatingSystem).LastBootUpTime.ToUniversalTime()
  $gone = 0
  $deadline = [DateTime]::Parse($P.deadline, [Globalization.CultureInfo]::InvariantCulture,
    [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
  while ($true) {
    $code = Read-ExitCode
    if ($null -ne $code) { Complete-Run $code $P }
    if (-not (Test-Path -LiteralPath "$Logs\run-started") -and ((Get-Date) - $boot).TotalMinutes -gt 20) {
      Add-Content -LiteralPath "$Logs\failures.txt" -Value 'run.ps1 did not start: AutoAdminLogon or the at-logon task failed' -Encoding UTF8
      Write-LogonFacts
      Complete-Run '30' $P
    }
    # run.ps1 writes its start time and its process id into run-started. A start before this boot ends the run with
    # 31; a process gone for two checks in a row with no exit code ends it with 35, now instead of at the cap. A read
    # that meets run.ps1 writing the file waits for the next check.
    $fields = @()
    if (Test-Path -LiteralPath "$Logs\run-started") {
      try { $fields = @(((Get-Content -LiteralPath "$Logs\run-started" -Raw -ErrorAction Stop) + '').Trim() -split ' ') } catch { $fields = @() }
    }
    $started = [DateTime]::MinValue
    $runPid = 0
    if ($fields.Count -ge 2 -and [DateTime]::TryParse($fields[0], [Globalization.CultureInfo]::InvariantCulture,
        [Globalization.DateTimeStyles]::RoundtripKind, [ref]$started)) { [void][int]::TryParse($fields[1], [ref]$runPid) }
    if ($runPid -gt 0) {
      if ($started.ToUniversalTime() -lt $lastBoot) {
        Add-Content -LiteralPath "$Logs\failures.txt" -Value 'the VM restarted during the run' -Encoding UTF8
        Complete-Run '31' $P
      }
      $alive = [bool](Get-Process -Id $runPid -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'powershell' })
      if ($alive) { $gone = 0 } else { $gone++ }
      if ($gone -ge 2 -and $null -eq (Read-ExitCode)) {
        Add-Content -LiteralPath "$Logs\failures.txt" -Value "run.ps1 (process $runPid) ended without an exit code" -Encoding UTF8
        Complete-Run '35' $P
      }
    }
    if ((Get-Date).ToUniversalTime() -gt $deadline.AddMinutes(-10)) {
      Add-Content -LiteralPath "$Logs\failures.txt" -Value 'the cap was near and the suite had not ended' -Encoding UTF8
      Complete-Run '60' $P
    }
    Start-Sleep -Seconds 30
  }
}

function Invoke-Main {
  if (Test-Path -LiteralPath $Marker) {
    try { $P = Get-Content -Raw -LiteralPath $Params | ConvertFrom-Json } catch { Stop-Halted 'C:\m600\params.json is unreadable' }
    try { Watch-Run $P } catch { Add-Content -LiteralPath "$Logs\failures.txt" -Value "startup.ps1: $($_.Exception.Message)" -Encoding UTF8; Complete-Run '39' $P }
  } else {
    $P = Read-Params
    try { Invoke-Setup $P } catch { Fail-Setup 19 "unexpected: $($_.Exception.Message)" $P }
  }
}

# The guest agent runs this file and Invoke-Main runs here. tools/cloud/windows/rehearse.ps1 sets $M600Rehearsal,
# dot-sources the file on a GitHub-hosted runner, replaces only the calls that a runner cannot make, and calls
# Invoke-Main itself.
if (-not (Test-Path -LiteralPath 'Variable:\M600Rehearsal')) { Invoke-Main }

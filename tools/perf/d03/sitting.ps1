<#
ADR-D03's device sitting with one command: tools/perf/d03/sitting.py with the engine environment's Python.

Run it from an administrator PowerShell started on the desktop, in the repository root:

    & tools\perf\d03\sitting.ps1

It runs the whole sitting in order: (a) the product build of HEAD, (b) the scripted rows unattended, (c) the guided
walk of the hand parts that need real input (the look parts move to K2's wiring round 1; owner, 9 December 2026),
(d) the gate rows and (e) ADR-D02's R5 reruns after the quiet-machine wait. The results go to
work\d03-sitting\<stamp>\ (answers.json after every answer, sitting.log, summary.json and summary.md).

    -Resume <stamp>     go on with that sitting (its build; answered rows are skipped)
    -Only <phase>       scripted, hand, hand-input, hand-look, gate or d02-r5, after the build check (hand and
                        hand-input walk the input parts; hand-look walks the look parts, on request only)
    -DryRun             print every command; create and launch nothing
    -Rehearse           the build check and the scripted rows only (a GitHub Windows runner; never evidence)
    -Build <folder>     the product build (default: the newest build of HEAD)
    -SkipBuildCheck     skip the build check (dry runs only; recorded in the summary)
    -Seed <n>           row 2's draw (default: random, recorded)

The gate rows and the D02 reruns capture with PresentMon, which needs an administrator PowerShell; this wrapper
refuses a run that includes them without one. While the sitting runs, the machine does not sleep and the display
stays on (SetThreadExecutionState, as tools\perf\c9\unattended.ps1). Windows PowerShell 5.1 syntax.
#>
[CmdletBinding()]
param(
    [ValidatePattern('^$|^[0-9]{8}T[0-9]{6}Z(-[A-Za-z0-9]+)?$')]
    [string]$Resume = '',
    [ValidateSet('', 'scripted', 'hand', 'hand-input', 'hand-look', 'gate', 'd02-r5')]
    [string]$Only = '',
    [switch]$DryRun,
    [switch]$Rehearse,
    [string]$Build = '',
    [switch]$SkipBuildCheck,
    [Nullable[int]]$Seed = $null
)

$ErrorActionPreference = 'Continue'
$code = 1
$Root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\..'))
# The pinned engine environment (docs/DEVELOPMENT.md: CPython 3.14.7 with NumPy 2.3.5), as the cloud and capture lanes use it.
$Python = Join-Path $Root 'tools\.venv\engine\Scripts\python.exe'
if (-not (Test-Path -LiteralPath $Python -PathType Leaf)) {
    Write-Host 'sitting: no engine environment at tools\.venv\engine (docs/DEVELOPMENT.md, step 2); nothing was started.'
    exit 2
}
$measured = -not $DryRun -and -not $Rehearse -and ($Only -eq '' -or $Only -eq 'gate' -or $Only -eq 'd02-r5')
if ($measured) {
    $principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        Write-Host 'sitting: the gate rows and the D02 reruns need an administrator PowerShell (PresentMon); start one on the desktop. Nothing was started.'
        exit 2
    }
}

$arguments = @('-B', 'tools\perf\d03\sitting.py')
if ($Resume) { $arguments += @('--resume', $Resume) }
if ($Only) { $arguments += @('--only', $Only) }
if ($DryRun) { $arguments += '--dry-run' }
if ($Rehearse) { $arguments += '--rehearse' }
if ($Build) { $arguments += @('--build', $Build) }
if ($SkipBuildCheck) { $arguments += '--skip-build-check' }
if ($null -ne $Seed) { $arguments += @('--seed', "$Seed") }

$awake = $false
Push-Location -LiteralPath $Root
try {
    if (-not $DryRun) {
        if (-not ('D03Sitting.Power' -as [type])) {
            Add-Type -Namespace D03Sitting -Name Power -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);'
        }
        # ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED for the sitting: no sleep, the display stays on.
        $null = [D03Sitting.Power]::SetThreadExecutionState([uint32]2147483651)
        $awake = $true
    }
    & $Python @arguments
    $code = $LASTEXITCODE
} finally {
    if ($awake) { $null = [D03Sitting.Power]::SetThreadExecutionState([uint32]2147483648) }
    Pop-Location
}
exit $code

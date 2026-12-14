<#
.SYNOPSIS
  SkillPort perf baseline capture (spec section 8, W0-07): idle presents,
  private working set, and cold start -> first present, for 1.x and 2.0.

.DESCRIPTION
  -Mode idle     Attach to a running process (tree). PresentMon waits
                 -WarmupSeconds (5), records -WindowSeconds (60), and the report
                 gives idle_frames_upper = max(displayed_v1, dxgi_present).
                 Needs PresentMon.
  -Mode memory   Private working set (Win32_PerfFormattedData_PerfProc_Process
                 .WorkingSetPrivate) of the process (tree), -Samples samples
                 1 s apart. No PresentMon needed.
  -Mode startup  Launch -Launch with PresentMon already recording (QPC time)
                 and report process creation -> first present of the tree.
                 Needs PresentMon.

  1.x presents from msedgewebview2.exe child processes, so pass
  -IncludeChildren for 1.x (it is harmless for 2.0).

  This script never downloads anything. PresentMon is looked up in
  -PresentMonPath, $env:PRESENTMON_PATH, PATH (PresentMon*.exe) and
  %LOCALAPPDATA%\Programs\PresentMon. PresentMon needs an elevated shell (or
  membership in "Performance Log Users").

  -InputCsv analyses an existing capture instead of recording (idle mode).

.EXAMPLE
  .\measure-presentmon.ps1 -Mode idle -ProcessName skillport-desktop -OutDir D:\perf\run1
.EXAMPLE
  .\measure-presentmon.ps1 -Mode memory -ProcessName skillport -IncludeChildren -OutDir D:\perf\1x
.EXAMPLE
  .\measure-presentmon.ps1 -Mode startup -Launch "$env:LOCALAPPDATA\SkillPort\skillport.exe" -IsolatedHome D:\perf\fixture-5k\home -IncludeChildren -OutDir D:\perf\1x
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [ValidateSet('idle', 'memory', 'startup')] [string] $Mode,
    [int] $ProcessId = 0,
    [string] $ProcessName = '',
    [switch] $IncludeChildren,
    [int] $WarmupSeconds = 5,
    [int] $WindowSeconds = 60,
    [int] $Samples = 5,
    [string] $Launch = '',
    [string[]] $LaunchArgs = @(),
    # Sets USERPROFILE/HOME for the launched process (fixture home; see perf-baseline.md).
    [string] $IsolatedHome = '',
    [int] $StartupCaptureSeconds = 20,
    [string] $PresentMonPath = '',
    [string] $InputCsv = '',
    [string] $OutDir = (Join-Path (Get-Location) 'perf-out')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'PresentMonParse.psm1') -Force

$ExitNoPresentMon = 3
$ExitNoProcess = 4

function Find-PresentMon {
    $candidates = @()
    if ($PresentMonPath) { $candidates += $PresentMonPath }
    if ($env:PRESENTMON_PATH) { $candidates += $env:PRESENTMON_PATH }
    if (-not $PresentMonPath) {
        $candidates += @(Get-Command 'PresentMon*.exe' -CommandType Application -ErrorAction SilentlyContinue |
            ForEach-Object { $_.Source })
        $local = Join-Path $env:LOCALAPPDATA 'Programs\PresentMon'
        if (Test-Path $local) {
            $candidates += @(Get-ChildItem $local -Filter 'PresentMon*.exe' -File | ForEach-Object { $_.FullName })
        }
    }
    $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
}

function Exit-NoPresentMon {
    [Console]::Error.WriteLine(@"
PresentMon was not found. This script does not download it.
Install the console build yourself:
  1. Download PresentMon-<version>-x64.exe from https://github.com/GameTechDev/PresentMon/releases
  2. Put it on PATH, or in %LOCALAPPDATA%\Programs\PresentMon\, or pass -PresentMonPath <exe>
     (or set PRESENTMON_PATH).
  3. Run this script from an elevated PowerShell (ETW capture needs it).
"@)
    exit $ExitNoPresentMon
}

# PresentMon 2.x takes --flags and needs --v1_metrics for the v1 columns;
# 1.x takes -flags and always writes v1.
function Get-PresentMonFlags {
    param([string] $Exe)
    $major = 0
    try { $major = [int]((Get-Item -LiteralPath $Exe).VersionInfo.FileMajorPart) } catch { }
    # The portable console can ship without a PE version resource.
    if (!$major -and [IO.Path]::GetFileName($Exe) -match '^PresentMon-(\d+)\.') {
        $major = [int]$Matches[1]
    }
    if ($major -ge 2) { return @{ Prefix = '--'; Extra = @('--v1_metrics') } }
    return @{ Prefix = '-'; Extra = @() }
}

function Get-ProcessTree {
    param([int[]] $Roots)
    $ids = [System.Collections.Generic.HashSet[int]]::new()
    foreach ($root in $Roots) { [void]$ids.Add($root) }
    if ($IncludeChildren) {
        $all = @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId)
        do {
            $added = $false
            foreach ($p in $all) {
                if ($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId)) {
                    [void]$ids.Add([int]$p.ProcessId); $added = $true
                }
            }
        } while ($added)
    }
    @($ids)
}

function Resolve-Targets {
    if ($ProcessId -gt 0) { return @($ProcessId) }
    if ($ProcessName) {
        $name = [IO.Path]::GetFileNameWithoutExtension($ProcessName)
        $found = @(Get-Process -Name $name -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
        if ($found.Count -gt 0) { return $found }
    }
    [Console]::Error.WriteLine("No target process: pass -ProcessId or a running -ProcessName.")
    exit $ExitNoProcess
}

function Write-Result {
    param([string] $Name, $Result)
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $path = Join-Path $OutDir "presentmon-$Name-$stamp.json"
    $json = $Result | ConvertTo-Json -Depth 6
    Set-Content -LiteralPath $path -Value $json -Encoding utf8
    Write-Output $json
    [Console]::Error.WriteLine("written: $path")
}

function Invoke-Capture {
    param([string] $Exe, [string] $Csv, [string[]] $Options, [int] $TimeoutSeconds)
    $flags = Get-PresentMonFlags -Exe $Exe
    $p = $flags.Prefix
    $argv = @("${p}output_file", "`"$Csv`"", "${p}session_name", "SkillPort-$([guid]::NewGuid())", "${p}no_console_stats",
        "${p}terminate_after_timed") + $flags.Extra + ($Options | ForEach-Object { $_ -replace '^--', $p })
    $proc = Start-Process -FilePath $Exe -ArgumentList $argv -PassThru -WindowStyle Hidden
    return @{ Process = $proc; Timeout = $TimeoutSeconds }
}

function Get-WorkingSetPrivate {
    param([int[]] $Ids)
    $filter = ($Ids | ForEach-Object { "IDProcess=$_" }) -join ' OR '
    $rows = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter $filter)
    $rows | ForEach-Object {
        [pscustomobject]@{ pid = [int]$_.IDProcess; name = $_.Name; private_ws_mb = [math]::Round($_.WorkingSetPrivate / 1MB, 1) }
    }
}

switch ($Mode) {
    'memory' {
        $roots = Resolve-Targets
        $series = @()
        for ($i = 0; $i -lt [math]::Max($Samples, 1); $i++) {
            if ($i -gt 0) { Start-Sleep -Seconds 1 }
            $procs = @(Get-WorkingSetPrivate -Ids (Get-ProcessTree -Roots $roots))
            $series += [pscustomobject]@{
                sample = $i + 1
                total_private_ws_mb = [math]::Round(($procs | Measure-Object private_ws_mb -Sum).Sum, 1)
                processes = $procs
            }
        }
        Write-Result -Name 'memory' -Result ([pscustomobject]@{
            mode = 'memory'; counter = 'Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate'
            roots = $roots; include_children = [bool]$IncludeChildren
            last_total_private_ws_mb = $series[-1].total_private_ws_mb
            max_total_private_ws_mb = ($series | Measure-Object total_private_ws_mb -Maximum).Maximum
            samples = $series
        })
    }
    'idle' {
        $roots = @()
        if ($InputCsv) {
            $csv = $InputCsv
            if ($ProcessId -gt 0) { $roots = @($ProcessId) }
            $ids = $roots
        } else {
            $exe = Find-PresentMon
            if (-not $exe) { Exit-NoPresentMon }
            $roots = Resolve-Targets
            New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
            $csv = Join-Path $OutDir ("presentmon-idle-{0}.csv" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
            $options = @('--delay', "$WarmupSeconds", '--timed', "$WindowSeconds")
            $names = Get-Process -Id (Get-ProcessTree -Roots $roots) |
                Select-Object -ExpandProperty ProcessName -Unique
            foreach ($name in $names) { $options += @('--process_name', "$name.exe") }
            $capture = Invoke-Capture -Exe $exe -Csv $csv -TimeoutSeconds ($WarmupSeconds + $WindowSeconds + 30) `
                -Options $options
            if (-not $capture.Process.WaitForExit(1000 * $capture.Timeout)) { $capture.Process.Kill() }
            # Filter the captured names by the current tree, including new WebView2 children.
            $ids = Get-ProcessTree -Roots $roots
        }
        $data = Import-PresentMonCsv -Path $csv -ProcessIds $ids
        Write-Result -Name 'idle' -Result ([pscustomobject]@{
            mode = 'idle'; csv = $csv; process_ids = $ids
            warmup_s = $WarmupSeconds; window_s = $WindowSeconds
            budget = 'idle_frames_upper <= 1'
            presents = (Measure-IdlePresents -Capture $data)
            present_interval = (Measure-PresentIntervals -Capture $data)
        })
    }
    'startup' {
        if (-not $Launch) { [Console]::Error.WriteLine('-Mode startup needs -Launch <exe>.'); exit 2 }
        $exe = Find-PresentMon
        if (-not $exe) { Exit-NoPresentMon }
        New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
        $csv = Join-Path $OutDir ("presentmon-startup-{0}.csv" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
        $capture = Invoke-Capture -Exe $exe -Csv $csv -TimeoutSeconds ($StartupCaptureSeconds + 30) `
            -Options @('--qpc_time', '--timed', "$StartupCaptureSeconds")
        Start-Sleep -Seconds 3   # let the ETW session start before the launch
        if ($IsolatedHome) { $env:USERPROFILE = $IsolatedHome; $env:HOME = $IsolatedHome }
        $app = if ($LaunchArgs.Count -gt 0) { Start-Process -FilePath $Launch -ArgumentList $LaunchArgs -PassThru } else { Start-Process -FilePath $Launch -PassThru }
        $qpcNow = [Diagnostics.Stopwatch]::GetTimestamp()
        $sinceCreation = ([DateTime]::Now - $app.StartTime).TotalSeconds
        $creationQpc = [int64]($qpcNow - $sinceCreation * [Diagnostics.Stopwatch]::Frequency)
        if (-not $capture.Process.WaitForExit(1000 * $capture.Timeout)) { $capture.Process.Kill() }
        $ids = Get-ProcessTree -Roots @($app.Id)
        $data = Import-PresentMonCsv -Path $csv -ProcessIds $ids
        $first = Get-FirstPresentQpc -Capture $data
        Write-Result -Name 'startup' -Result ([pscustomobject]@{
            mode = 'startup'; csv = $csv; launched = $Launch; pid = $app.Id; process_ids = $ids
            isolated_home = $IsolatedHome
            first_present_ms = if ($null -ne $first) { ConvertTo-StartupMs -FirstPresentQpc $first -CreationQpc $creationQpc -Frequency ([Diagnostics.Stopwatch]::Frequency) } else { $null }
            note = 'Process creation -> first present of the process tree. The app keeps running; close it yourself.'
        })
    }
}

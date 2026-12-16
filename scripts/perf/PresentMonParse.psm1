# PresentMon CSV analysis for the SkillPort perf baseline (spec section 8, W0-07).
#
# Pure functions: they read a CSV that PresentMon already wrote and never start
# a capture. measure-presentmon.ps1 drives the capture; tests feed hand-written
# synthetic CSVs (src/test/fixtures/presentmon/).
#
# Both column sets are accepted:
#   v1 (PresentMon 1.x, or 2.x with --v1_metrics):
#     Runtime, Dropped (1 = not displayed), msBetweenPresents, QPCTime (with -qpc_time)
#   v2 (PresentMon 2.x default):
#     PresentRuntime, DisplayedTime or MsUntilDisplayed ("NA" = not displayed), MsBetweenPresents,
#     CPUStartQPC (with --qpc_time)
# Lines starting with '#' are skipped (PresentMon never writes them; the
# synthetic fixtures use one to label themselves).

Set-StrictMode -Version Latest

function Import-PresentMonCsv {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)] [string] $Path,
        # Keep only these process IDs; empty keeps every row.
        [int[]] $ProcessIds = @()
    )
    $lines = Get-Content -LiteralPath $Path | Where-Object { $_ -and -not $_.StartsWith('#') }
    if (-not $lines) {
        return [pscustomobject]@{ Format = 'empty'; Rows = @() }
    }
    $rows = @($lines | ConvertFrom-Csv)
    $columns = @(($lines | Select-Object -First 1).Split(',') | ForEach-Object { $_.Trim('"') })
    $format = if ($columns -contains 'Dropped') { 'v1' }
              elseif ($columns -contains 'DisplayedTime' -or $columns -contains 'MsUntilDisplayed') { 'v2' }
              else { throw "Unrecognised PresentMon CSV header in ${Path}: $($columns -join ',')" }
    if ($ProcessIds.Count -gt 0) {
        $rows = @($rows | Where-Object { $ProcessIds -contains [int]$_.ProcessID })
    }
    [pscustomobject]@{ Format = $format; Rows = $rows }
}

function Test-PresentDisplayed {
    param([Parameter(Mandatory)] $Row, [Parameter(Mandatory)] [string] $Format)
    if ($Format -eq 'v1') { return ([string]$Row.Dropped).Trim() -eq '0' }
    $shown = if ($Row.PSObject.Properties.Name -contains 'DisplayedTime') {
        ([string]$Row.DisplayedTime).Trim()
    } else {
        ([string]$Row.MsUntilDisplayed).Trim()
    }
    return $shown -ne '' -and $shown -ne 'NA'
}

function Get-PresentRuntime {
    param([Parameter(Mandatory)] $Row, [Parameter(Mandatory)] [string] $Format)
    if ($Format -eq 'v1') { return [string]$Row.Runtime }
    return [string]$Row.PresentRuntime
}

# Nearest-rank percentile (ceil(p/100*n)-th smallest); $null for no samples.
function Get-NearestRank {
    param([double[]] $Values = @(), [Parameter(Mandatory)] [double] $Percent)
    if ($Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    $rank = [math]::Ceiling($Percent / 100.0 * $sorted.Count)
    $rank = [math]::Min([math]::Max($rank, 1), $sorted.Count)
    return [double]$sorted[$rank - 1]
}

# Spec section 8 idle row: present count upper bound = max(displayed_v1, dxgi_present).
#   displayed_v1 : presents that reached the screen (v1 Dropped = 0 / v2 DisplayedTime != NA)
#   dxgi_present : Present() calls through the DXGI runtime, displayed or not
function Measure-IdlePresents {
    [CmdletBinding()]
    param([Parameter(Mandatory)] $Capture)
    $rows = @($Capture.Rows)
    $displayed = @($rows | Where-Object { Test-PresentDisplayed -Row $_ -Format $Capture.Format }).Count
    $dxgi = @($rows | Where-Object { (Get-PresentRuntime -Row $_ -Format $Capture.Format) -eq 'DXGI' }).Count
    [pscustomobject]@{
        format             = $Capture.Format
        presents           = $rows.Count
        displayed_v1       = $displayed
        dxgi_present       = $dxgi
        idle_frames_upper  = [math]::Max($displayed, $dxgi)
    }
}

# Present-to-present interval statistics (ms) for a capture.
function Measure-PresentIntervals {
    [CmdletBinding()]
    param([Parameter(Mandatory)] $Capture)
    $column = if ($Capture.Format -eq 'v1') { 'msBetweenPresents' } else { 'MsBetweenPresents' }
    $values = @($Capture.Rows | ForEach-Object { [string]$_.$column } |
        Where-Object { $_ -and $_ -ne 'NA' } |
        ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) })
    [pscustomobject]@{
        samples = $values.Count
        p50_ms  = Get-NearestRank -Values $values -Percent 50
        p95_ms  = Get-NearestRank -Values $values -Percent 95
        max_ms  = Get-NearestRank -Values $values -Percent 100
    }
}

# Earliest present as a raw QPC value (needs -qpc_time / --qpc_time), or $null.
function Get-FirstPresentQpc {
    [CmdletBinding()]
    param([Parameter(Mandatory)] $Capture)
    $column = @('QPCTime', 'CPUStartQPC') | Where-Object {
        $Capture.Rows.Count -gt 0 -and $Capture.Rows[0].PSObject.Properties.Name -contains $_
    } | Select-Object -First 1
    if (-not $column) { return $null }
    $first = $Capture.Rows | ForEach-Object { [int64]$_.$column } | Sort-Object | Select-Object -First 1
    return $first
}

# Milliseconds from process creation to a QPC timestamp. $CreationQpc is the
# creation time already mapped onto the QPC clock.
function ConvertTo-StartupMs {
    param(
        [Parameter(Mandatory)] [int64] $FirstPresentQpc,
        [Parameter(Mandatory)] [int64] $CreationQpc,
        [Parameter(Mandatory)] [int64] $Frequency
    )
    return [math]::Round(($FirstPresentQpc - $CreationQpc) * 1000.0 / $Frequency, 1)
}

Export-ModuleMember -Function Import-PresentMonCsv, Measure-IdlePresents, Measure-PresentIntervals,
    Get-FirstPresentQpc, ConvertTo-StartupMs, Get-NearestRank

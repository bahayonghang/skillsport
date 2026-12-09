<#
.SYNOPSIS
  Bounded Windows installer smoke for SkillPort NSIS and MSI cases.

.DESCRIPTION
  Owns one installer case: install, unique installed skillport.exe checks,
  launch, stop, uninstall, and residue cleanup. Every waited process has a
  numeric deadline, an exit code, and process-tree termination on timeout.
  Cleanup always runs in finally; cleanup failure is its own failure.

  Logs only redacted stage records:
  {stage, outcome, exitCode?, timedOut, cleanupOutcome}
  plus optional artifact digest and install root. Never dumps the environment.

.PARAMETER Fixture
  timeout - start a harmless hang (Start-Sleep) and prove timeout, tree kill,
  and cleanup without installing SkillPort. Exits non-zero when the deadline
  fires as intended.

.PARAMETER InstallerKind
  nsis or msi. Distinct native install/uninstall arguments; do not share
  mutable install state across cases.

.PARAMETER ArtifactPath
  Final signed installer path for this case.

.PARAMETER ExpectedVersion
  Release version from release-context (for example 1.0.2).

.PARAMETER InstallRoot
  Unique case install directory, typically under $RUNNER_TEMP.

.PARAMETER SigningStatePath
  windows-signing.json produced by windows-release-signing. Authenticode
  policy matches validateSigningState: valid requires Valid + signer +
  timestamp; not-configured requires NotSigned and must not be reported as
  signed. Does not claim the inner exe was signed before bundle.

.PARAMETER TimeoutMs
  Per-process deadline in milliseconds. Default 120000.

.PARAMETER IdentityPath
  Packaging identity JSON of the artifact (packaging/windows/*.json), for the
  GPUI artifacts from scripts/release/build-windows-artifacts.mjs. Adds the
  spec 6.3 checks: uninstall entry, install-dir key and protocol key written
  for this identity, a seeded legacy WebView2 directory
  (%LOCALAPPDATA%\<identifier>\EBWebView) deleted on install while its
  siblings stay, and all of it gone again after uninstall.

.PARAMETER AllowReleaseIdentity
  Required with the release identity (packaging/windows/skillport.json).
  Installing it replaces an installed SkillPort, so only use it on a
  disposable machine such as a CI runner; local runs use
  packaging/windows/smoke-identity.json.

.NOTES
  Every case launches the installed app with SKILLPORT_DATA_DIR, HOME and
  USERPROFILE pointing at an empty directory next to the install root, and
  fails if the real ~/.skillsmanage changed (file list, sizes, write times).

.EXAMPLE
  pwsh -NoProfile -File scripts/release/windows-installer-smoke.ps1 -Fixture timeout

.EXAMPLE
  pwsh -NoProfile -File scripts/release/windows-installer-smoke.ps1 -InstallerKind nsis -ArtifactPath <final-nsis-path> -ExpectedVersion <release-version> -InstallRoot <unique-temp-root> -SigningStatePath windows-signing.json

.EXAMPLE
  pwsh -NoProfile -File scripts/release/windows-installer-smoke.ps1 -InstallerKind nsis -ArtifactPath target/release/bundle/windows/skillport-smoke_2.0.0_windows_x64_nsis.exe -ExpectedVersion 2.0.0 -InstallRoot <unique-temp-root> -SigningStatePath <not-configured-state.json> -IdentityPath packaging/windows/smoke-identity.json
#>
[CmdletBinding()]
param(
  [ValidateSet("timeout")]
  [string]$Fixture,

  [ValidateSet("nsis", "msi")]
  [string]$InstallerKind,

  [string]$ArtifactPath,

  [string]$ExpectedVersion,

  [string]$InstallRoot,

  [string]$SigningStatePath,

  [int]$TimeoutMs = 120000,

  [string]$IdentityPath,

  [switch]$AllowReleaseIdentity
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
$script:ProcessTreeReapMs = 5000
$script:LaunchSettleMs = 5000
$script:FixtureHangTimeoutMs = 3000
$script:MsiSuccessExitCodes = @(0, 3010)
$script:LegacyVerifierName = "release-signature-verifier.exe"

function Write-StageRecord {
  param(
    [Parameter(Mandatory)][string]$Stage,
    [Parameter(Mandatory)][string]$Outcome,
    [bool]$TimedOut,
    [Parameter(Mandatory)][string]$CleanupOutcome,
    $ExitCode,
    [string]$Digest,
    [string]$InstallRootPath
  )
  $record = [ordered]@{
    stage = $Stage
    outcome = $Outcome
    timedOut = [bool]$TimedOut
    cleanupOutcome = $CleanupOutcome
  }
  if ($PSBoundParameters.ContainsKey("ExitCode") -and $null -ne $ExitCode) {
    $record.exitCode = [int]$ExitCode
  }
  if (-not [string]::IsNullOrWhiteSpace($Digest)) {
    $record.digest = $Digest
  }
  if (-not [string]::IsNullOrWhiteSpace($InstallRootPath)) {
    $record.installRoot = $InstallRootPath
  }
  Write-Output ($record | ConvertTo-Json -Compress)
}

function Get-DescendantProcessIds {
  param([Parameter(Mandatory)][int]$ProcessId)
  $ids = [System.Collections.Generic.List[int]]::new()
  $ids.Add($ProcessId)
  $children = @(Get-CimInstance -ClassName Win32_Process -Filter "ParentProcessId = $ProcessId" -ErrorAction SilentlyContinue)
  foreach ($child in $children) {
    foreach ($descendant in @(Get-DescendantProcessIds -ProcessId ([int]$child.ProcessId))) {
      $ids.Add($descendant)
    }
  }
  return @($ids | Select-Object -Unique)
}

function Stop-ProcessTree {
  param(
    [Parameter(Mandatory)][int]$ProcessId,
    [int]$ReapMs = $script:ProcessTreeReapMs
  )
  $ids = @(Get-DescendantProcessIds -ProcessId $ProcessId)
  [array]::Reverse($ids)
  foreach ($id in $ids) {
    Stop-Process -Id $id -Force -ErrorAction SilentlyContinue
  }
  $deadline = [datetime]::UtcNow.AddMilliseconds($ReapMs)
  do {
    $alive = @($ids | Where-Object { $null -ne (Get-Process -Id $_ -ErrorAction SilentlyContinue) })
    if ($alive.Count -eq 0) {
      return $true
    }
    Start-Sleep -Milliseconds 100
  } while ([datetime]::UtcNow -lt $deadline)
  $alive = @($ids | Where-Object { $null -ne (Get-Process -Id $_ -ErrorAction SilentlyContinue) })
  return ($alive.Count -eq 0)
}

function Invoke-BoundedProcess {
  param(
    [Parameter(Mandatory)][string]$FilePath,
    [string[]]$ArgumentList = @(),
    [Parameter(Mandatory)][int]$DeadlineMs,
    [Parameter(Mandatory)][string]$Stage,
    [int[]]$SuccessExitCodes = @(0)
  )
  $startParams = @{
    FilePath = $FilePath
    PassThru = $true
    WindowStyle = "Hidden"
  }
  if ($ArgumentList.Count -gt 0) {
    $startParams.ArgumentList = $ArgumentList
  }
  $process = Start-Process @startParams
  if ($null -eq $process) {
    return @{
      stage = $Stage
      outcome = "failed"
      timedOut = $false
      cleanupOutcome = "not-required"
    }
  }
  $exited = $process.WaitForExit($DeadlineMs)
  if (-not $exited) {
    $cleaned = Stop-ProcessTree -ProcessId $process.Id
    return @{
      stage = $Stage
      outcome = "timeout"
      timedOut = $true
      cleanupOutcome = $(if ($cleaned) { "ok" } else { "failed" })
    }
  }
  $code = [int]$process.ExitCode
  return @{
    stage = $Stage
    outcome = $(if ($SuccessExitCodes -contains $code) { "ok" } else { "failed" })
    exitCode = $code
    timedOut = $false
    cleanupOutcome = "not-required"
  }
}

function Invoke-MsiQuery {
  param(
    $Database,
    [Parameter(Mandatory)][string]$Query
  )
  $view = $Database.GetType().InvokeMember("OpenView", "InvokeMethod", $null, $Database, @($Query))
  [void]$view.GetType().InvokeMember("Execute", "InvokeMethod", $null, $view, $null)
  $rows = [System.Collections.Generic.List[string[]]]::new()
  while ($true) {
    $record = $view.GetType().InvokeMember("Fetch", "InvokeMethod", $null, $view, $null)
    if ($null -eq $record) {
      break
    }
    $columnCount = [int]$record.GetType().InvokeMember("FieldCount", "GetProperty", $null, $record, $null)
    $row = [string[]]::new($columnCount)
    for ($index = 1; $index -le $columnCount; $index += 1) {
      $row[$index - 1] = [string]$record.GetType().InvokeMember("StringData", "GetProperty", $null, $record, $index)
    }
    $rows.Add($row)
  }
  return $rows.ToArray()
}

function Get-MsiMetadata {
  param([Parameter(Mandatory)][string]$Path)
  $resolved = (Resolve-Path -LiteralPath $Path).Path
  $installer = New-Object -ComObject WindowsInstaller.Installer
  $database = $null
  try {
    $database = $installer.GetType().InvokeMember("OpenDatabase", "InvokeMethod", $null, $installer, @($resolved, 0))
    $productRows = @(Invoke-MsiQuery -Database $database -Query "SELECT Value FROM Property WHERE Property = 'ProductCode'")
    if ($productRows.Count -ne 1 -or [string]::IsNullOrWhiteSpace($productRows[0][0])) {
      throw "MSI ProductCode is missing or ambiguous."
    }
    $installDirRows = @(Invoke-MsiQuery -Database $database -Query "SELECT Directory FROM Directory WHERE Directory = 'INSTALLDIR'")
    $applicationFolderRows = @(Invoke-MsiQuery -Database $database -Query "SELECT Directory FROM Directory WHERE Directory = 'APPLICATIONFOLDER'")
    $directoryProperties = @()
    if ($installDirRows.Count -eq 1) {
      $directoryProperties += "INSTALLDIR"
    }
    if ($applicationFolderRows.Count -eq 1) {
      $directoryProperties += "APPLICATIONFOLDER"
    }
    if ($directoryProperties.Count -ne 1) {
      throw "MSI install-directory property is missing or ambiguous."
    }
    return [pscustomobject]@{
      ProductCode = $productRows[0][0]
      InstallDirProperty = $directoryProperties[0]
    }
  }
  finally {
    if ($null -ne $database) {
      [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($database)
    }
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($installer)
  }
}

function Resolve-InstalledSkillPort {
  param([Parameter(Mandatory)][string]$CaseInstallRoot)
  if (-not (Test-Path -LiteralPath $CaseInstallRoot)) {
    throw "Install root does not exist."
  }
  $matches = @(Get-ChildItem -LiteralPath $CaseInstallRoot -Recurse -File -Filter "skillport.exe" -ErrorAction SilentlyContinue)
  if ($matches.Count -ne 1) {
    throw "Expected exactly one skillport.exe under the case install root, found $($matches.Count)."
  }
  return $matches[0]
}

function Test-FileVersionMatches {
  param(
    [Parameter(Mandatory)]$VersionInfo,
    [Parameter(Mandatory)][string]$Expected
  )
  $candidates = @($VersionInfo.ProductVersion, $VersionInfo.FileVersion) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
  foreach ($candidate in $candidates) {
    $value = [string]$candidate
    if ($value -eq $Expected -or $value.StartsWith("$Expected.") -or $value.StartsWith("$Expected-")) {
      return $true
    }
  }
  return $false
}

function Read-SigningState {
  param([Parameter(Mandatory)][string]$Path)
  if (-not (Test-Path -LiteralPath $Path)) {
    throw "Windows signing state not found."
  }
  $state = Get-Content -LiteralPath $Path -Raw -Encoding utf8 | ConvertFrom-Json
  if ($null -eq $state -or $state.PSObject.Properties["authenticode"] -eq $null) {
    throw "Windows signing state must be a JSON object."
  }
  $authenticode = [string]$state.authenticode
  if ($authenticode -notin @("valid", "not-configured", "invalid")) {
    throw "Unknown Authenticode state: $authenticode."
  }
  if ($authenticode -eq "invalid") {
    throw "Authenticode validation failed for installed executable."
  }
  return $state
}

function Assert-InstalledExecutable {
  param(
    [Parameter(Mandatory)]$Executable,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)]$SigningState
  )
  $signature = Get-AuthenticodeSignature -LiteralPath $Executable.FullName
  $status = $signature.Status.ToString()
  $authenticode = [string]$SigningState.authenticode
  if ($authenticode -eq "valid") {
    if ($status -ne "Valid") {
      throw "Installed skillport.exe Authenticode status must be Valid."
    }
    if ($null -eq $signature.SignerCertificate -or [string]::IsNullOrWhiteSpace($signature.SignerCertificate.Subject)) {
      throw "Installed skillport.exe is missing an Authenticode signer."
    }
    if ($null -eq $signature.TimeStamperCertificate) {
      throw "Installed skillport.exe is missing an Authenticode timestamp."
    }
    $expectedSigner = $null
    if ($null -ne $SigningState.files -and $null -ne $SigningState.files."skillport.exe") {
      $expectedSigner = [string]$SigningState.files."skillport.exe".signer
    }
    if (-not [string]::IsNullOrWhiteSpace($expectedSigner) -and $signature.SignerCertificate.Subject -ne $expectedSigner) {
      throw "Installed skillport.exe signer does not match signing evidence."
    }
  }
  elseif ($authenticode -eq "not-configured") {
    if ($status -ne "NotSigned") {
      throw "Installed skillport.exe must be NotSigned when Authenticode is not-configured."
    }
  }
  else {
    throw "Authenticode validation failed for installed executable."
  }
  Write-StageRecord -Stage "signature" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required"

  $versionInfo = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($Executable.FullName)
  if (-not (Test-FileVersionMatches -VersionInfo $versionInfo -Expected $Version)) {
    throw "Installed skillport.exe version does not match the release version."
  }
  Write-StageRecord -Stage "version" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required"
}

function Stop-LaunchedApplication {
  param($Process)
  if ($null -eq $Process) {
    Write-StageRecord -Stage "stop" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required"
    return $true
  }
  if ($Process.HasExited) {
    Write-StageRecord -Stage "stop" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required" -ExitCode $Process.ExitCode
    return $true
  }
  $cleaned = Stop-ProcessTree -ProcessId $Process.Id
  Write-StageRecord -Stage "stop" -Outcome $(if ($cleaned) { "ok" } else { "failed" }) -TimedOut $false -CleanupOutcome $(if ($cleaned) { "ok" } else { "failed" })
  return $cleaned
}

function Read-PackagingIdentity {
  param([Parameter(Mandatory)][string]$Path)
  if (-not (Test-Path -LiteralPath $Path)) {
    throw "Packaging identity not found."
  }
  $identity = Get-Content -LiteralPath $Path -Raw -Encoding utf8 | ConvertFrom-Json
  foreach ($field in @("productName", "identifier", "publisher", "deepLinkSchemes")) {
    if ($null -eq $identity.PSObject.Properties[$field]) {
      throw "Packaging identity is missing $field."
    }
  }
  $releasePath = Join-Path $PSScriptRoot "..\..\packaging\windows\skillport.json"
  $isRelease = $false
  if (Test-Path -LiteralPath $releasePath) {
    $release = Get-Content -LiteralPath $releasePath -Raw -Encoding utf8 | ConvertFrom-Json
    $isRelease = ([string]$identity.identifier -eq [string]$release.identifier) -or ([string]$identity.productName -eq [string]$release.productName)
  }
  if ($isRelease -and -not $AllowReleaseIdentity) {
    throw "The release identity replaces an installed SkillPort; pass -AllowReleaseIdentity only on a disposable machine, or use packaging/windows/smoke-identity.json."
  }
  $identity | Add-Member -NotePropertyName IsRelease -NotePropertyValue $isRelease
  return $identity
}

function Get-AppDataFingerprint {
  # The real app data directory, resolved before the launch environment is
  # redirected. File list, sizes and write times; no contents are read.
  $dir = Join-Path ([Environment]::GetFolderPath("UserProfile")) ".skillsmanage"
  if (-not (Test-Path -LiteralPath $dir)) {
    return "absent"
  }
  $files = @(Get-ChildItem -LiteralPath $dir -Recurse -File -Force -ErrorAction SilentlyContinue | Sort-Object FullName)
  $lines = $files | ForEach-Object { "$($_.FullName)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" }
  $bytes = [System.Text.Encoding]::UTF8.GetBytes(($lines -join "`n"))
  $hash = [System.Security.Cryptography.SHA256]::Create().ComputeHash($bytes)
  return "$($files.Count):" + (($hash | ForEach-Object { $_.ToString("x2") }) -join "")
}

function Get-LegacyWebViewPaths {
  param([Parameter(Mandatory)]$Identity)
  $parent = Join-Path $env:LOCALAPPDATA ([string]$Identity.identifier)
  return [pscustomobject]@{
    Parent = $parent
    WebView = Join-Path $parent "EBWebView"
    Sibling = Join-Path $parent "skillport-smoke-keep.txt"
  }
}

function Initialize-LegacyWebViewData {
  param([Parameter(Mandatory)]$Identity)
  # Stand-in for the 1.x WebView2 profile, plus a sibling that must survive.
  $paths = Get-LegacyWebViewPaths -Identity $Identity
  $storage = Join-Path $paths.WebView "Default\Local Storage\leveldb"
  New-Item -ItemType Directory -Force -Path $storage | Out-Null
  Set-Content -LiteralPath (Join-Path $storage "000003.log") -Value "skillport-smoke" -Encoding utf8
  Set-Content -LiteralPath $paths.Sibling -Value "keep" -Encoding utf8
}

function Get-RegistryDefault {
  param([Parameter(Mandatory)][string]$Path, [string]$Name = "")
  $key = Get-Item -LiteralPath $Path -ErrorAction SilentlyContinue
  if ($null -eq $key) {
    return $null
  }
  return $key.GetValue($Name, $null, "DoNotExpandEnvironmentNames")
}

function Assert-Equal {
  param($Actual, $Expected, [Parameter(Mandatory)][string]$What)
  if ([string]$Actual -ne [string]$Expected) {
    throw "$What is '$Actual', expected '$Expected'."
  }
}

function Assert-InstalledIdentity {
  param(
    [Parameter(Mandatory)]$Identity,
    [Parameter(Mandatory)]$Executable,
    [Parameter(Mandatory)][string]$Version,
    [string]$ProductCode
  )
  $exe = $Executable.FullName
  $command = "`"$exe`" `"%1`""
  if ($InstallerKind -eq "nsis") {
    $uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($Identity.productName)"
    Assert-Equal (Get-RegistryDefault $uninstall "DisplayName") $Identity.productName "Uninstall DisplayName"
    Assert-Equal (Get-RegistryDefault $uninstall "DisplayVersion") $Version "Uninstall DisplayVersion"
    Assert-Equal (Get-RegistryDefault $uninstall "Publisher") $Identity.publisher "Uninstall Publisher"
    Assert-Equal (Get-RegistryDefault $uninstall "MainBinaryName") "skillport.exe" "Uninstall MainBinaryName"
    Assert-Equal (Get-RegistryDefault $uninstall "InstallLocation") "`"$InstallRoot`"" "Uninstall InstallLocation"
    Assert-Equal (Get-RegistryDefault "HKCU:\Software\$($Identity.publisher)\$($Identity.productName)") $InstallRoot "Remembered install dir"
    $classes = "HKCU:\Software\Classes"
    $protocolName = "URL:$($Identity.identifier) protocol"
  }
  else {
    $uninstall = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$ProductCode"
    Assert-Equal (Get-RegistryDefault $uninstall "DisplayName") $Identity.productName "MSI DisplayName"
    $classes = "HKLM:\Software\Classes"
    # tauri-bundler 2.11.0 main.wxs renders bundle_id empty inside the scheme loop.
    $protocolName = "URL: protocol"
  }
  foreach ($scheme in @($Identity.deepLinkSchemes)) {
    $key = "$classes\$scheme"
    Assert-Equal (Get-RegistryDefault $key) $protocolName "$scheme protocol name"
    Assert-Equal (Get-RegistryDefault $key "URL Protocol") "" "$scheme URL Protocol"
    Assert-Equal (Get-RegistryDefault "$key\shell\open\command") $command "$scheme open command"
  }
  Write-StageRecord -Stage "registration" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required"

  $paths = Get-LegacyWebViewPaths -Identity $Identity
  if (Test-Path -LiteralPath $paths.WebView) {
    throw "Legacy WebView2 data was not deleted on install."
  }
  if (-not (Test-Path -LiteralPath $paths.Sibling)) {
    throw "Install deleted more than the legacy WebView2 data directory."
  }
  Write-StageRecord -Stage "legacy-webview" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required"

  # 1.x installed skillport-cli.exe next to the app; 2.0 keeps it and drops the
  # 1.x release-signature-verifier.exe (seeded before an NSIS install).
  $installDir = $Executable.DirectoryName
  if (-not (Test-Path -LiteralPath (Join-Path $installDir "skillport-cli.exe"))) {
    throw "skillport-cli.exe was not installed next to skillport.exe."
  }
  if (Test-Path -LiteralPath (Join-Path $installDir $script:LegacyVerifierName)) {
    throw "The 1.x release-signature-verifier.exe was not deleted on install."
  }
  Write-StageRecord -Stage "layout" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required"
}

function Test-IdentityRemoved {
  param([Parameter(Mandatory)]$Identity, [string]$ProductCode)
  $leftovers = @()
  if ($InstallerKind -eq "nsis") {
    $uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($Identity.productName)"
    $classes = "HKCU:\Software\Classes"
  }
  else {
    $uninstall = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$ProductCode"
    $classes = "HKLM:\Software\Classes"
  }
  if (Test-Path -LiteralPath $uninstall) {
    $leftovers += "uninstall entry"
  }
  foreach ($scheme in @($Identity.deepLinkSchemes)) {
    if (Test-Path -LiteralPath "$classes\$scheme") {
      $leftovers += "$scheme protocol"
    }
  }
  return $leftovers
}

function Remove-SmokeIdentityResidue {
  param([Parameter(Mandatory)]$Identity)
  # Only what this script seeded, and (for test identities) the install-dir
  # key the NSIS uninstaller keeps on purpose. Never the release keys.
  $paths = Get-LegacyWebViewPaths -Identity $Identity
  Remove-Item -LiteralPath $paths.Sibling -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $paths.WebView -Recurse -Force -ErrorAction SilentlyContinue
  if ((Test-Path -LiteralPath $paths.Parent) -and @(Get-ChildItem -LiteralPath $paths.Parent -Force).Count -eq 0) {
    Remove-Item -LiteralPath $paths.Parent -Force
  }
  if (-not $Identity.IsRelease) {
    $publisherKey = "HKCU:\Software\$($Identity.publisher)"
    Remove-Item -LiteralPath "$publisherKey\$($Identity.productName)" -Recurse -Force -ErrorAction SilentlyContinue
    if ((Test-Path -LiteralPath $publisherKey) -and @(Get-ChildItem -LiteralPath $publisherKey).Count -eq 0 -and @((Get-Item -LiteralPath $publisherKey).GetValueNames()).Count -eq 0) {
      Remove-Item -LiteralPath $publisherKey -Force
    }
  }
}

function Start-IsolatedApplication {
  param([Parameter(Mandatory)]$Executable, [Parameter(Mandatory)][string]$DataRoot)
  # The installed app must never open the real ~/.skillsmanage: point its data
  # dir override and both home variables at an empty directory.
  $profileDir = Join-Path $DataRoot "home"
  $dataDir = Join-Path $profileDir ".skillsmanage"
  New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
  $overrides = @{ SKILLPORT_DATA_DIR = $dataDir; HOME = $profileDir; USERPROFILE = $profileDir }
  $saved = @{}
  foreach ($name in $overrides.Keys) {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name, "Process")
    [Environment]::SetEnvironmentVariable($name, $overrides[$name], "Process")
  }
  try {
    return Start-Process -FilePath $Executable.FullName -WorkingDirectory $Executable.DirectoryName -PassThru -WindowStyle Hidden
  }
  finally {
    foreach ($name in $saved.Keys) {
      [Environment]::SetEnvironmentVariable($name, $saved[$name], "Process")
    }
  }
}

function Invoke-TimeoutFixture {
  $shell = (Get-Command pwsh -ErrorAction Stop).Source
  $result = Invoke-BoundedProcess -FilePath $shell -ArgumentList @("-NoProfile", "-Command", "Start-Sleep -Seconds 60") -DeadlineMs $script:FixtureHangTimeoutMs -Stage "fixture-timeout"
  $exitArgs = @{}
  if ($result.ContainsKey("exitCode")) {
    $exitArgs.ExitCode = $result.exitCode
  }
  Write-StageRecord -Stage $result.stage -Outcome $result.outcome -TimedOut $result.timedOut -CleanupOutcome $result.cleanupOutcome @exitArgs
  if (-not $result.timedOut) {
    throw "Timeout fixture did not observe a deadline."
  }
  if ($result.cleanupOutcome -ne "ok") {
    throw "Timeout fixture failed to kill the process tree."
  }
  exit 1
}

function Invoke-InstallerCase {
  if ([string]::IsNullOrWhiteSpace($ArtifactPath) -or [string]::IsNullOrWhiteSpace($ExpectedVersion) -or [string]::IsNullOrWhiteSpace($InstallRoot) -or [string]::IsNullOrWhiteSpace($SigningStatePath)) {
    throw "InstallerKind requires ArtifactPath, ExpectedVersion, InstallRoot, and SigningStatePath."
  }
  if (-not (Test-Path -LiteralPath $ArtifactPath)) {
    throw "Installer artifact was not found."
  }

  # NSIS only honours an absolute `/D=` path with backslashes (it falls back to
  # the default install dir otherwise), and the registry checks compare paths.
  $script:InstallRoot = [System.IO.Path]::GetFullPath($InstallRoot).TrimEnd([char]92)
  $signingState = Read-SigningState -Path $SigningStatePath
  $identity = $null
  if (-not [string]::IsNullOrWhiteSpace($IdentityPath)) {
    $identity = Read-PackagingIdentity -Path $IdentityPath
  }
  $dataRoot = "$($InstallRoot.TrimEnd([char]92))-appdata"
  $appDataBefore = Get-AppDataFingerprint
  $digest = (Get-FileHash -LiteralPath $ArtifactPath -Algorithm SHA256).Hash.ToLowerInvariant()
  $appProcess = $null
  $productCode = $null
  $primaryError = $null
  $cleanupFailed = $false

  Write-StageRecord -Stage "resolve" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required" -Digest $digest -InstallRootPath $InstallRoot

  try {
    New-Item -ItemType Directory -Force -Path $InstallRoot | Out-Null
    if ($null -ne $identity) {
      Initialize-LegacyWebViewData -Identity $identity
      if ($InstallerKind -eq "nsis") {
        # Stand-in for the 1.x copy an /UPDATE or silent upgrade leaves behind.
        Set-Content -LiteralPath (Join-Path $InstallRoot $script:LegacyVerifierName) -Value "skillport-smoke" -Encoding utf8
      }
    }
    $installResult = $null
    if ($InstallerKind -eq "nsis") {
      $installResult = Invoke-BoundedProcess -FilePath $ArtifactPath -ArgumentList @("/S", "/D=$InstallRoot") -DeadlineMs $TimeoutMs -Stage "install"
    }
    else {
      $msi = Get-MsiMetadata -Path $ArtifactPath
      $productCode = $msi.ProductCode
      $installResult = Invoke-BoundedProcess -FilePath "msiexec.exe" -ArgumentList @("/i", $ArtifactPath, "/qn", "/norestart", "$($msi.InstallDirProperty)=$InstallRoot") -DeadlineMs $TimeoutMs -Stage "install" -SuccessExitCodes $script:MsiSuccessExitCodes
    }
    $installExit = @{}
    if ($installResult.ContainsKey("exitCode")) {
      $installExit.ExitCode = $installResult.exitCode
    }
    Write-StageRecord -Stage $installResult.stage -Outcome $installResult.outcome -TimedOut $installResult.timedOut -CleanupOutcome $installResult.cleanupOutcome -InstallRootPath $InstallRoot @installExit
    if ($installResult.timedOut -or $installResult.outcome -ne "ok") {
      throw "Installer did not complete successfully."
    }

    $executable = Resolve-InstalledSkillPort -CaseInstallRoot $InstallRoot
    Assert-InstalledExecutable -Executable $executable -Version $ExpectedVersion -SigningState $signingState
    if ($null -ne $identity) {
      Assert-InstalledIdentity -Identity $identity -Executable $executable -Version $ExpectedVersion -ProductCode $productCode
    }

    $appProcess = Start-IsolatedApplication -Executable $executable -DataRoot $dataRoot
    if ($null -eq $appProcess) {
      throw "Failed to launch installed skillport.exe."
    }
    $launchDeadline = [datetime]::UtcNow.AddMilliseconds($script:LaunchSettleMs)
    while ([datetime]::UtcNow -lt $launchDeadline) {
      if ($appProcess.HasExited) {
        throw "Installed SkillPort exited before the smoke check."
      }
      Start-Sleep -Milliseconds 200
    }
    Write-StageRecord -Stage "launch" -Outcome "ok" -TimedOut $false -CleanupOutcome "not-required"
  }
  catch {
    $primaryError = $_
    Write-StageRecord -Stage "case" -Outcome "failed" -TimedOut $false -CleanupOutcome "pending"
  }
  finally {
    try {
      if (-not (Stop-LaunchedApplication -Process $appProcess)) {
        $cleanupFailed = $true
      }

      if ($InstallerKind -eq "nsis") {
        $uninstaller = $null
        if (Test-Path -LiteralPath $InstallRoot) {
          $uninstaller = Get-ChildItem -LiteralPath $InstallRoot -Recurse -File -Filter "uninstall.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
        }
        if ($null -eq $uninstaller -and $null -ne $identity) {
          # The installer ignored /D= and used its default directory: remove
          # that install too, found through this identity's uninstall entry.
          $registered = Get-RegistryDefault "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($identity.productName)" "UninstallString"
          if (-not [string]::IsNullOrWhiteSpace($registered)) {
            $uninstaller = Get-Item -LiteralPath ([string]$registered).Trim('"') -ErrorAction SilentlyContinue
            $cleanupFailed = $true
            Write-StageRecord -Stage "install-location" -Outcome "failed" -TimedOut $false -CleanupOutcome "pending"
          }
        }
        if ($null -ne $uninstaller) {
          $uninstallResult = Invoke-BoundedProcess -FilePath $uninstaller.FullName -ArgumentList @("/S") -DeadlineMs $TimeoutMs -Stage "uninstall"
          $uninstallExit = @{}
          if ($uninstallResult.ContainsKey("exitCode")) {
            $uninstallExit.ExitCode = $uninstallResult.exitCode
          }
          Write-StageRecord -Stage $uninstallResult.stage -Outcome $uninstallResult.outcome -TimedOut $uninstallResult.timedOut -CleanupOutcome $uninstallResult.cleanupOutcome @uninstallExit
          if ($uninstallResult.timedOut -or $uninstallResult.outcome -ne "ok") {
            $cleanupFailed = $true
          }
        }
      }
      elseif (-not [string]::IsNullOrWhiteSpace($productCode)) {
        $uninstallResult = Invoke-BoundedProcess -FilePath "msiexec.exe" -ArgumentList @("/x", $productCode, "/qn", "/norestart") -DeadlineMs $TimeoutMs -Stage "uninstall" -SuccessExitCodes $script:MsiSuccessExitCodes
        $uninstallExit = @{}
        if ($uninstallResult.ContainsKey("exitCode")) {
          $uninstallExit.ExitCode = $uninstallResult.exitCode
        }
        Write-StageRecord -Stage $uninstallResult.stage -Outcome $uninstallResult.outcome -TimedOut $uninstallResult.timedOut -CleanupOutcome $uninstallResult.cleanupOutcome @uninstallExit
        if ($uninstallResult.timedOut -or $uninstallResult.outcome -ne "ok") {
          $cleanupFailed = $true
        }
      }

      if ($null -ne $identity) {
        # The NSIS uninstaller re-launches itself from %TEMP% and the first
        # process exits at once, so wait (bounded) for the copy to finish.
        $removalDeadline = [datetime]::UtcNow.AddMilliseconds($TimeoutMs)
        do {
          $leftovers = @(Test-IdentityRemoved -Identity $identity -ProductCode $productCode)
          if ($leftovers.Count -eq 0) {
            break
          }
          Start-Sleep -Milliseconds 250
        } while ([datetime]::UtcNow -lt $removalDeadline)
        Remove-SmokeIdentityResidue -Identity $identity
        $unregistered = $(if ($leftovers.Count -eq 0) { "ok" } else { "failed" })
        Write-StageRecord -Stage "unregister" -Outcome $unregistered -TimedOut $false -CleanupOutcome $unregistered
        if ($leftovers.Count -gt 0) {
          $cleanupFailed = $true
        }
      }
      Remove-Item -LiteralPath $dataRoot -Recurse -Force -ErrorAction SilentlyContinue
      $appDataOutcome = $(if ((Get-AppDataFingerprint) -eq $appDataBefore) { "ok" } else { "failed" })
      Write-StageRecord -Stage "app-data-unchanged" -Outcome $appDataOutcome -TimedOut $false -CleanupOutcome "not-required"
      if ($appDataOutcome -ne "ok") {
        $cleanupFailed = $true
      }

      $residue = @()
      if (Test-Path -LiteralPath $InstallRoot) {
        $residue = @(Get-ChildItem -LiteralPath $InstallRoot -Recurse -File -Filter "skillport.exe" -ErrorAction SilentlyContinue)
      }
      if ($residue.Count -gt 0) {
        $cleanupFailed = $true
        Write-StageRecord -Stage "cleanup" -Outcome "failed" -TimedOut $false -CleanupOutcome "failed" -InstallRootPath $InstallRoot
      }
      else {
        $cleanupOutcome = $(if ($cleanupFailed) { "failed" } else { "ok" })
        Write-StageRecord -Stage "cleanup" -Outcome $cleanupOutcome -TimedOut $false -CleanupOutcome $cleanupOutcome -InstallRootPath $InstallRoot
      }
    }
    catch {
      $cleanupFailed = $true
      Write-StageRecord -Stage "cleanup" -Outcome "failed" -TimedOut $false -CleanupOutcome "failed" -InstallRootPath $InstallRoot
    }
  }

  if ($cleanupFailed) {
    throw "Installer case cleanup failed."
  }
  if ($null -ne $primaryError) {
    throw $primaryError
  }
}

if ($Fixture -eq "timeout") {
  Invoke-TimeoutFixture
}
elseif (-not [string]::IsNullOrWhiteSpace($InstallerKind)) {
  Invoke-InstallerCase
}
else {
  throw "Specify -Fixture timeout or -InstallerKind nsis|msi."
}

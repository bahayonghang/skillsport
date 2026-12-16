# Read-only installer metadata and identity checks. No installation, cleanup
# or machine-state writes are allowed until all of these checks have passed.

function Assert-InstalledDigests([string]$Desktop, [string]$Cli, $SigningState) {
  if ((Get-FileHash -LiteralPath $Desktop -Algorithm SHA256).Hash -ne $SigningState.files."skillport.exe".sha256) {
    throw "Installed desktop differs from the verified packaging input."
  }
  if ((Get-FileHash -LiteralPath $Cli -Algorithm SHA256).Hash -ne $SigningState.cliSha256) {
    throw "Installed CLI differs from the verified packaging input."
  }
}

function Read-PackagingIdentity {
  param([Parameter(Mandatory)][string]$Path, [switch]$AllowReleaseIdentity)
  $json = & node (Join-Path $PSScriptRoot "windows-identity.mjs") $Path
  if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($json)) {
    throw "Invalid packaging identity."
  }
  $identity = $json | ConvertFrom-Json
  $isRelease = $identity.kind -eq "release"
  if ($isRelease -and -not $AllowReleaseIdentity) {
    throw "The release identity replaces an installed SkillPort. Use -AllowReleaseIdentity only on a disposable machine."
  }
  $identity | Add-Member -NotePropertyName IsRelease -NotePropertyValue $isRelease
  return $identity
}

function Invoke-MsiQuery {
  param(
    $Database,
    [Parameter(Mandatory)][string]$Query
  )
  $view = $Database.GetType().InvokeMember("OpenView", "InvokeMethod", $null, $Database, @($Query))
  try {
    [void]$view.GetType().InvokeMember("Execute", "InvokeMethod", $null, $view, $null)
    $rows = [System.Collections.Generic.List[string[]]]::new()
    while ($true) {
      $record = $view.GetType().InvokeMember("Fetch", "InvokeMethod", $null, $view, $null)
      if ($null -eq $record) {
        break
      }
      try {
        $columnCount = [int]$record.GetType().InvokeMember("FieldCount", "GetProperty", $null, $record, $null)
        $row = [string[]]::new($columnCount)
        for ($index = 1; $index -le $columnCount; $index += 1) {
          $row[$index - 1] = [string]$record.GetType().InvokeMember("StringData", "GetProperty", $null, $record, $index)
        }
        $rows.Add($row)
      }
      finally {
        [void][System.Runtime.InteropServices.Marshal]::FinalReleaseComObject($record)
      }
    }
    return $rows.ToArray()
  }
  finally {
    if ($null -ne $view) {
      try { [void]$view.GetType().InvokeMember("Close", "InvokeMethod", $null, $view, $null) } catch {}
      [void][System.Runtime.InteropServices.Marshal]::FinalReleaseComObject($view)
    }
  }
}

function Get-MsiMetadata {
  param([Parameter(Mandatory)][string]$Path)
  $resolved = (Resolve-Path -LiteralPath $Path).Path
  $installer = New-Object -ComObject WindowsInstaller.Installer
  $database = $null
  try {
    $database = $installer.GetType().InvokeMember("OpenDatabase", "InvokeMethod", $null, $installer, @($resolved, 0))
    $properties = @{}
    foreach ($row in (Invoke-MsiQuery -Database $database -Query 'SELECT `Property`, `Value` FROM `Property`')) {
      $properties[$row[0]] = $row[1]
    }
    if ([string]::IsNullOrWhiteSpace($properties.ProductCode)) {
      throw "MSI ProductCode is missing."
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
      ProductCode = $properties.ProductCode
      ProductName = $properties.ProductName
      ProductVersion = $properties.ProductVersion
      IdentityHash = $properties["SkillPortIdentityHash"]
      UpgradeCode = $properties.UpgradeCode
      Manufacturer = $properties.Manufacturer
      InstallDirProperty = $directoryProperties[0]
    }
  }
  finally {
    if ($null -ne $database) {
      [void][System.Runtime.InteropServices.Marshal]::FinalReleaseComObject($database)
    }
    if ($null -ne $installer) {
      [void][System.Runtime.InteropServices.Marshal]::FinalReleaseComObject($installer)
    }
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
    [GC]::Collect()
  }
}

function Get-InstallerMetadata {
  param([Parameter(Mandatory)][string]$Kind, [Parameter(Mandatory)][string]$Path)
  if ($Kind -eq "msi") {
    return Get-MsiMetadata -Path $Path
  }
  $versionInfo = [System.Diagnostics.FileVersionInfo]::GetVersionInfo((Resolve-Path -LiteralPath $Path).Path)
  $hash = if ($versionInfo.Comments -cmatch '^SkillPort:([0-9a-f]{64})$') { $Matches[1] }
  return [pscustomobject]@{
    ProductName = $versionInfo.ProductName
    ProductVersion = $versionInfo.ProductVersion
    IdentityHash = $hash
  }
}

function Assert-InstallerIdentity {
  param(
    [Parameter(Mandatory)][string]$Kind,
    [Parameter(Mandatory)]$Metadata,
    [Parameter(Mandatory)][string]$ExpectedVersion,
    $Identity
  )
  if ($null -eq $Identity) {
    # Tauri 1.x has no identity stamp and keeps its original workflow invocation.
    if ($Metadata.ProductVersion -notmatch '^1\.' -or $ExpectedVersion -notmatch '^1\.' -or $Metadata.IdentityHash) {
      throw "GPUI installers require a matching -IdentityPath."
    }
    return
  }
  if ($Metadata.IdentityHash -cnotmatch '^[0-9a-f]{64}$' -or $Metadata.IdentityHash -cne $Identity.identitySha256 -or
      $Metadata.ProductName -cne $Identity.productName) {
    throw "Installer metadata does not match the supplied packaging identity."
  }
  if ($Kind -eq "msi") {
    if ([guid]$Metadata.UpgradeCode -ne [guid]$Identity.wix.upgradeCode -or $Metadata.Manufacturer -cne $Identity.publisher) {
      throw "MSI upgrade code or manufacturer does not match the supplied packaging identity."
    }
    # wixVersion maps a numeric build or pre-release suffix to the fourth component.
    $ExpectedVersion = $ExpectedVersion -replace '(?:-\d+)?\+(\d+)$', '.$1' -replace '-(\d+)$', '.$1'
  }
  if ($Metadata.ProductVersion -cne $ExpectedVersion) {
    throw "Installer metadata does not match the expected version."
  }
}

# Only the installer's own schemes in its own hive may change. A different
# hive can shadow the install, and an isolated launch must never repair the
# production scheme. Keep existing values private and never try to restore them.
function Get-ProtectedProtocolSnapshot {
  param(
    [Parameter(Mandatory)][string]$Kind,
    [Parameter(Mandatory)]$Identity,
    [scriptblock]$Read = {
      param($Key)
      if (Test-Path -LiteralPath $Key) {
        return [ordered]@{
          Name = Get-RegistryDefault $Key
          Protocol = Get-RegistryDefault $Key "URL Protocol"
          Icon = Get-RegistryDefault "$Key\DefaultIcon"
          Command = Get-RegistryDefault "$Key\shell\open\command"
        }
      }
    }
  )
  $owner = if ($Kind -eq "msi") { "HKLM" } else { "HKCU" }
  $releasePath = Join-Path $PSScriptRoot "..\..\packaging\windows\skillport.json"
  $release = Get-Content -LiteralPath $releasePath -Raw -Encoding utf8 | ConvertFrom-Json
  $schemes = @($release.deepLinkSchemes) + @($Identity.deepLinkSchemes) | Sort-Object -Unique
  $values = [ordered]@{}
  foreach ($scheme in $schemes) {
    foreach ($hive in @("HKCU", "HKLM")) {
      if ($hive -eq $owner -and $scheme -in $Identity.deepLinkSchemes) { continue }
      $key = "${hive}:\Software\Classes\$scheme"
      $values[$key] = & $Read $key
    }
  }
  return ($values | ConvertTo-Json -Compress -Depth 4)
}

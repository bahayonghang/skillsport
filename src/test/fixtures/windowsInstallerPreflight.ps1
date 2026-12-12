$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
$root = Join-Path $PSScriptRoot "..\..\.."
. (Join-Path $root "scripts\release\windows-installer-preflight.ps1")

# No installer or registry access. These are the fields returned by the read-only
# Windows metadata adapters, independent of the installer file name.
$smoke = Read-PackagingIdentity (Join-Path $root "packaging\windows\smoke-identity.json")
$releasePath = Join-Path $root "packaging\windows\skillport.json"
$release = Read-PackagingIdentity $releasePath -AllowReleaseIdentity
function Assert-Rejected([scriptblock]$Run) {
  try { & $Run } catch { return }
  throw "Unsafe installer metadata was accepted."
}
Assert-Rejected { Read-PackagingIdentity $releasePath }
foreach ($kind in @("nsis", "msi")) {
  $metadata = [pscustomobject]@{
    ProductName = $smoke.productName
    ProductVersion = "2.0.0"
    IdentityHash = $smoke.identitySha256
    Manufacturer = $smoke.publisher
    UpgradeCode = "{$($smoke.wix.upgradeCode)}"
  }
  Assert-InstallerIdentity $kind $metadata "2.0.0" $smoke
  Assert-Rejected { Assert-InstallerIdentity $kind $metadata "2.0.0" $null }
  Assert-Rejected { Assert-InstallerIdentity $kind $metadata "1.1.4" $null }
  Assert-Rejected { Assert-InstallerIdentity $kind $metadata "2.0.1" $smoke }
  $metadata.IdentityHash = $release.identitySha256
  Assert-Rejected { Assert-InstallerIdentity $kind $metadata "2.0.0" $smoke }
  $metadata.ProductName = $release.productName
  $metadata.Manufacturer = $release.publisher
  $metadata.UpgradeCode = "{$($release.wix.upgradeCode)}"
  Assert-Rejected { Assert-InstallerIdentity $kind $metadata "2.0.0" $smoke }
  Assert-InstallerIdentity $kind $metadata "2.0.0" $release
  if ($kind -eq "msi") {
    $metadata.UpgradeCode = $smoke.wix.upgradeCode
    Assert-Rejected { Assert-InstallerIdentity $kind $metadata "2.0.0" $release }
  }
  $metadata.IdentityHash = ""
  Assert-Rejected { Assert-InstallerIdentity $kind $metadata "2.0.0" $smoke }
  $metadata.ProductVersion = "1.1.4"
  Assert-InstallerIdentity $kind $metadata "1.1.4" $null
}
Write-Output "Installer preflight fixtures passed."

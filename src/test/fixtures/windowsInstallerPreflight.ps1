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
$appDigest = (Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash
$cliDigest = (Get-FileHash -LiteralPath $releasePath -Algorithm SHA256).Hash
$state = @{ files = @{ "skillport.exe" = @{ sha256 = $appDigest } }; cliSha256 = $cliDigest }
Assert-InstalledDigests $PSCommandPath $releasePath $state
Assert-Rejected { Assert-InstalledDigests $PSCommandPath $PSCommandPath $state }
Assert-Rejected { Assert-InstalledDigests $releasePath $releasePath $state }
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
# A machine-wide MSI must not create a per-user override. Neither test
# installer may claim the release URL, even when the registration was stale.
foreach ($kind in @("nsis", "msi")) {
  $shadow = if ($kind -eq "msi") { "HKCU" } else { "HKLM" }
  $registry = @{ "HKCU:\Software\Classes\skillport" = "stale" }
  $read = { param($key) $registry[$key] }
  $before = Get-ProtectedProtocolSnapshot $kind $smoke $read
  foreach ($path in @(
    "HKCU:\Software\Classes\skillport",
    "HKLM:\Software\Classes\skillport",
    "${shadow}:\Software\Classes\skillport-smoke"
  )) {
    $registry[$path] = "temporary installer"
    if ($before -ceq (Get-ProtectedProtocolSnapshot $kind $smoke $read)) {
      throw "Undetected protocol change at $path."
    }
    $registry = @{ "HKCU:\Software\Classes\skillport" = "stale" }
  }
  $own = if ($kind -eq "msi") { "HKLM" } else { "HKCU" }
  $registry["${own}:\Software\Classes\skillport-smoke"] = "installed"
  if ($before -cne (Get-ProtectedProtocolSnapshot $kind $smoke $read)) {
    throw "The installer's own protocol registration should be checked separately."
  }
}
Write-Output "Installer preflight fixtures passed."

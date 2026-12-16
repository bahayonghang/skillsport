# Only on a clean Windows release runner. Use the archives and checksums
# pinned in the locked @tauri-apps/cli 2.13.0 Windows x64 bundler.
$ErrorActionPreference = "Stop"
$tools = Join-Path $env:LOCALAPPDATA "tauri"
$work = Join-Path $env:RUNNER_TEMP "skillport-toolchain"
New-Item -ItemType Directory -Path $work | Out-Null

function Expand-VerifiedTool {
  param([string]$Name, [string]$Url, [string]$Algorithm, [string]$Digest, [string]$RequiredFile, [string]$Destination)
  $zip = Join-Path $work "$Name.zip"
  Invoke-WebRequest -Uri $Url -OutFile $zip
  if ((Get-FileHash -LiteralPath $zip -Algorithm $Algorithm).Hash -ne $Digest) {
    throw "Unexpected $Name archive digest."
  }
  $dir = Join-Path $work $Name
  Expand-Archive -LiteralPath $zip -DestinationPath $dir
  $matchesFound = @(Get-ChildItem -LiteralPath $dir -Filter $RequiredFile -File -Recurse)
  if ($Name -eq "Plugin") {
    $matchesFound = @($matchesFound | Where-Object {
      (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash -eq "FC918620B9B0CF5166BF2D341E961C60A10B27161F668225E6BFF41E5371A8B9"
    })
  }
  if ($matchesFound.Count -ne 1) { throw "Expected one $RequiredFile in $Name." }
  New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Destination) | Out-Null
  if (Test-Path -LiteralPath $Destination) { throw "Unexpected existing $Name installation." }
  Copy-Item -LiteralPath $matchesFound[0].DirectoryName -Destination $Destination -Recurse
}

Expand-VerifiedTool NSIS "https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip" SHA1 "DB14F8AF2EA346B786C6AE19343F61AAF5E09B8E" "NSIS.exe" (Join-Path $tools "NSIS-3.13")
Expand-VerifiedTool WiX "https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip" SHA256 "6AC824E1642D6F7277D0ED7EA09411A508F6116BA6FAE0AA5F2C7DAA2FF43D31" "candle.exe" (Join-Path $tools "WixTools-3.14.1")
Expand-VerifiedTool Plugin "https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.6.1/nsis_tauri_utils.zip" SHA256 "83AEDE92017AC290A7F2BD606B01950CAB2C0E88093D5F2DC9D2AE83BD94DB96" "nsis_tauri_utils.dll" (Join-Path $tools "NSIS-plugins/nsis_tauri_utils-0.6.1/Plugins/x86-unicode")

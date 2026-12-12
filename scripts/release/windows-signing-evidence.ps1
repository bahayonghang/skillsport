# Run at each signing boundary on the Windows release runner.
param(
  [Parameter(Mandatory)][ValidateSet("Desktop", "Installers", "Finalize")][string]$Phase,
  [ValidateSet("valid", "not-configured")][string]$Authenticode,
  [string]$BinaryDir = "target/release",
  [string]$AssetDir = "release-assets",
  [string]$Evidence = "windows-signing.json",
  [string]$Config = "release-updater-config.json"
)
$ErrorActionPreference = "Stop"
$desktop = Join-Path $BinaryDir "skillport-desktop.exe"
$cli = Join-Path $BinaryDir "skillport-cli.exe"

function Get-Digest([string]$Path) {
  return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-SignatureResult([string]$Path, [string]$Expected) {
  $signature = Get-AuthenticodeSignature -LiteralPath $Path
  $status = $signature.Status.ToString()
  $signer = $signature.SignerCertificate.Subject
  $timestamp = $null -ne $signature.TimeStamperCertificate
  if ($Expected -eq "valid") {
    if ($status -ne "Valid" -or [string]::IsNullOrWhiteSpace($signer) -or !$timestamp) {
      throw "Expected valid timestamped Authenticode for $Path."
    }
  } elseif ($Expected -ne "not-configured" -or $status -ne "NotSigned") {
    throw "Expected NotSigned for unsigned rehearsal of $Path."
  }
  return @{ status = $status; signer = $signer; timestamp = $timestamp; sha256 = Get-Digest $Path }
}

if ($Phase -eq "Desktop") {
  $state = @{
    authenticode = $Authenticode
    files = @{ "skillport.exe" = Get-SignatureResult $desktop $Authenticode }
    cliSha256 = Get-Digest $cli
  }
} else {
  $state = Get-Content -LiteralPath $Evidence -Raw | ConvertFrom-Json -AsHashtable
  $version = (Get-Content -LiteralPath "package.json" -Raw | ConvertFrom-Json).version
  $base = Join-Path $AssetDir "skillport_${version}_windows_x64"
  $nsis = "${base}_nsis.exe"
  $msi = "$base.msi"
  $zip = "$base.zip"
  if ($Phase -eq "Installers") {
    $state.files.nsis = Get-SignatureResult $nsis $state.authenticode
    $state.files.msi = Get-SignatureResult $msi $state.authenticode
    $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $zip).Path)
    try {
      if ($archive.Entries.Count -ne 1 -or $archive.Entries[0].FullName -cne "skillport.exe") {
        throw "Expected exactly skillport.exe at the portable ZIP root."
      }
      $stream = $archive.Entries[0].Open()
      try {
        $portable = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
        if ($portable -ne $state.files."skillport.exe".sha256) { throw "ZIP executable digest mismatch." }
      } finally { $stream.Dispose() }
    } finally { $archive.Dispose() }
    $state.digests = @{}
    $state.digests[(Split-Path $nsis -Leaf)] = $state.files.nsis.sha256
    $state.digests[(Split-Path $msi -Leaf)] = $state.files.msi.sha256
    $state.digests[(Split-Path $zip -Leaf)] = Get-Digest $zip
  } else {
    cargo run -p skillport-release-verifier --locked --quiet -- --installer $nsis --signature "$nsis.sig" --config $Config
    if ($LASTEXITCODE -ne 0) { throw "Final NSIS signature verification failed." }
    $state.updaterSignature = "valid"
    $state.digests[(Split-Path "$nsis.sig" -Leaf)] = Get-Digest "$nsis.sig"
    $state.digests["latest.json"] = Get-Digest (Join-Path $AssetDir "latest.json")
  }
}
$state | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $Evidence -Encoding utf8

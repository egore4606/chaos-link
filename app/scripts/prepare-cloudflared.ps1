[CmdletBinding()]
param(
    [string]$CacheDir = (Join-Path $PSScriptRoot '..\.cache')
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$cloudflaredVersion = '2026.5.2'
$cloudflaredSha256 = '20B9638F685333D623798E733EFFBAD2487093F15BA592F6C7752360FF3B7AB7'
$uri = "https://github.com/cloudflare/cloudflared/releases/download/$cloudflaredVersion/cloudflared-windows-amd64.exe"

$resourcesDir = Join-Path $PSScriptRoot '..\src-tauri\resources'
$destination = Join-Path $resourcesDir 'cloudflared.exe'
$cachedFile = Join-Path $CacheDir "cloudflared-windows-amd64-$cloudflaredVersion.exe"

New-Item -ItemType Directory -Force -Path $CacheDir, $resourcesDir | Out-Null

function Test-Sha256([string]$Path, [string]$Expected) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
    return $actual.Equals($Expected, [StringComparison]::OrdinalIgnoreCase)
}

if (-not (Test-Sha256 $cachedFile $cloudflaredSha256)) {
    $partial = "$cachedFile.partial"
    Remove-Item -LiteralPath $partial -Force -ErrorAction SilentlyContinue
    try {
        Write-Host "Downloading cloudflared $cloudflaredVersion..."
        Invoke-WebRequest -Uri $uri -OutFile $partial -UseBasicParsing -TimeoutSec 180
        $actualHash = (Get-FileHash -LiteralPath $partial -Algorithm SHA256).Hash
        if (-not $actualHash.Equals($cloudflaredSha256, [StringComparison]::OrdinalIgnoreCase)) {
            throw "cloudflared SHA-256 mismatch! Expected $cloudflaredSha256, got $actualHash"
        }
        Move-Item -LiteralPath $partial -Destination $cachedFile -Force
    } finally {
        Remove-Item -LiteralPath $partial -Force -ErrorAction SilentlyContinue
    }
}

Copy-Item -LiteralPath $cachedFile -Destination $destination -Force
if (-not (Test-Sha256 $destination $cloudflaredSha256)) {
    throw "Copied cloudflared.exe failed SHA-256 verification."
}

$licensePath = Join-Path $resourcesDir 'LICENSE-cloudflared.txt'
if (-not (Test-Path -LiteralPath $licensePath -PathType Leaf)) {
    throw "Missing bundled cloudflared license file: $licensePath"
}

Write-Host "Verified cloudflared $cloudflaredVersion ($cloudflaredSha256) -> $destination"

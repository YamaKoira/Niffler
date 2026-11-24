# Downloads the pinned gallery-dl.exe into dist\bin (next to niffler.exe), if missing,
# and checks its SHA-256. The version and hash live in tools\gallery-dl-pin.txt; the same
# two values are written into scripts\install-local.bat (make-release.bat checks they match).
param([string]$Bin = "dist\bin")
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"   # much faster downloads
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
New-Item -ItemType Directory -Force -Path $Bin | Out-Null

$url = "https://github.com/gdl-org/builds/releases/download/2026.11.23/gallery-dl_windows.exe"
$sha = "af774766da8a5c4da34c6b094c74a38636995cadf8941d40e792d4f50d9d0ef5"

$gdl = Join-Path $Bin "gallery-dl.exe"
if (-not (Test-Path $gdl)) {
    Write-Host "Downloading gallery-dl.exe (about 23 MB) ..."
    $part = $gdl + ".part"
    Invoke-WebRequest -UseBasicParsing $url -OutFile $part
    $got = (Get-FileHash -Algorithm SHA256 -LiteralPath $part).Hash.ToLower()
    if ($got -ne $sha) {
        Remove-Item -Force $part
        throw "gallery-dl.exe does not match the pinned checksum (got $got). Not installed."
    }
    Move-Item -Force $part $gdl
}
Write-Host "Tools ready in $Bin"

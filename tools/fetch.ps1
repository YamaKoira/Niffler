# Downloads the pinned gallery-dl.exe and ffmpeg.exe into dist\bin (next to niffler.exe), if missing.
# gallery-dl is checked against a SHA-256 checksum. The version and hash live in tools\gallery-dl-pin.txt; the same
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
# ffmpeg is only needed to turn Pixiv ugoira (animations) into a video or an animated image. It is the same
# build Reynard uses; unlike gallery-dl it is the latest one, so there is no fixed checksum.
$ffmpeg = Join-Path $Bin "ffmpeg.exe"
if (-not (Test-Path $ffmpeg)) {
    Write-Host "Downloading ffmpeg (100-150 MB, this takes a minute) ..."
    $zip = Join-Path $Bin "_ffmpeg.zip"
    $tmp = Join-Path $Bin "_ffmpeg"
    Invoke-WebRequest -UseBasicParsing "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip" -OutFile $zip
    if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
    Expand-Archive -Path $zip -DestinationPath $tmp -Force
    $f = Get-ChildItem -Path $tmp -Recurse -Filter "ffmpeg.exe" | Select-Object -First 1
    Copy-Item $f.FullName $ffmpeg
    Remove-Item -Recurse -Force $tmp, $zip
}
Write-Host "Tools ready in $Bin"

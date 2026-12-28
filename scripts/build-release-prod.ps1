$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $PSScriptRoot
Set-Location $RootDir

# Canli Render URL'si ile derlemeden once lokal degiskenleri temizle
Remove-Item Env:VOICES_API_BASE -ErrorAction SilentlyContinue
Remove-Item Env:VOICES_WS_BASE -ErrorAction SilentlyContinue

Write-Host "[1/2] Frontend + Voices.exe (Canli Render) release derleniyor..." -ForegroundColor Cyan
cargo tauri build --no-bundle
if ($LASTEXITCODE -ne 0) {
    throw "Uygulama derlemesi basarisiz oldu."
}

$ExePath = Join-Path $RootDir "target\release\Voices.exe"
Write-Host "[2/2] Voices.exe aciliyor: $ExePath" -ForegroundColor Green
Start-Process -FilePath $ExePath

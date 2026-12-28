$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $PSScriptRoot
Set-Location $RootDir

# Frontend ve masaustu uygulamasini lokal backend'e yonlendir
$env:VOICES_API_BASE = "http://localhost:8080/api/v1"
$env:VOICES_WS_BASE = "ws://localhost:8080/ws"

try {
    Write-Host "[1/2] Frontend + Voices.exe (Lokal Backend) release derleniyor..." -ForegroundColor Cyan
    cargo tauri build --no-bundle
    if ($LASTEXITCODE -ne 0) {
        throw "Uygulama derlemesi basarisiz oldu."
    }

    $ExePath = Join-Path $RootDir "target\release\Voices.exe"
    Write-Host "[2/2] Voices.exe aciliyor: $ExePath" -ForegroundColor Green
    Start-Process -FilePath $ExePath
}
finally {
    Remove-Item Env:VOICES_API_BASE -ErrorAction SilentlyContinue
    Remove-Item Env:VOICES_WS_BASE -ErrorAction SilentlyContinue
}

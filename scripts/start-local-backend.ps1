$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $PSScriptRoot
Set-Location $RootDir

$PgCtl = Join-Path $RootDir ".local-pg\bin\pg_ctl.exe"
$PgData = Join-Path $RootDir ".local-pg\data"
$PgLog = Join-Path $RootDir ".local-pg\postgres.log"

if ((Test-Path $PgCtl) -and (Test-Path (Join-Path $PgData "PG_VERSION"))) {
    & $PgCtl -D $PgData status | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "[1/3] Lokal PostgreSQL baslatiliyor..." -ForegroundColor Cyan
        & $PgCtl -D $PgData -l $PgLog start
        if ($LASTEXITCODE -ne 0) {
            throw "PostgreSQL baslatilamadi."
        }
    } else {
        Write-Host "[1/3] Lokal PostgreSQL zaten calisiyor." -ForegroundColor Green
    }
}

Write-Host "[2/3] Backend release olarak derleniyor..." -ForegroundColor Cyan
cargo build --release -p voices-backend
if ($LASTEXITCODE -ne 0) {
    throw "Backend derlemesi basarisiz oldu."
}

Write-Host "[3/3] Backend baslatiliyor (http://localhost:8080)..." -ForegroundColor Green
& (Join-Path $RootDir "target\release\voices-backend.exe")

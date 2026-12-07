param(
    [switch]$Fix,
    [switch]$CheckOnly
)

$ErrorActionPreference = "Stop"

if ($env:SSL_CERT_FILE -and -not $env:CARGO_HTTP_CAINFO) {
    $env:CARGO_HTTP_CAINFO = $env:SSL_CERT_FILE
    $env:CARGO_HTTP_CHECK_REVOKE = "false"
}

if ($Fix) {
    Write-Host "==> Formatting code (cargo fmt)..." -ForegroundColor Cyan
    cargo fmt
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "==> Checking formatting..." -ForegroundColor Cyan
cargo fmt --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Running clippy..." -ForegroundColor Cyan
cargo clippy --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Running tests..." -ForegroundColor Cyan
cargo test
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> All local checks passed." -ForegroundColor Green

if (-not $CheckOnly) {
    Write-Host "==> Starting gustavo-hub..." -ForegroundColor Cyan
    cargo run
    exit $LASTEXITCODE
}

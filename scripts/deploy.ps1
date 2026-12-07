param(
    [string]$Tag = "",
    [switch]$SkipChecks
)

$ErrorActionPreference = "Stop"

if (-not $SkipChecks) {
    & (Join-Path $PSScriptRoot "develop.ps1") -CheckOnly
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

$dirty = git status --porcelain
if ($dirty) {
    Write-Error "Working tree has uncommitted changes. Commit or stash them before deploying."
    exit 1
}

$branch = (git rev-parse --abbrev-ref HEAD).Trim()
if ($branch -ne "main") {
    Write-Error "Deploy must run from 'main' (currently on '$branch')."
    exit 1
}

Write-Host "==> Pushing main to origin (GitHub Actions will build gustavo-hub-linux-amd64)..." -ForegroundColor Cyan
git push origin main
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($Tag) {
    Write-Host "==> Creating and pushing release tag $Tag..." -ForegroundColor Cyan
    git tag $Tag
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    git push origin $Tag
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "==> Push complete. Track the musl build & release in GitHub Actions." -ForegroundColor Green

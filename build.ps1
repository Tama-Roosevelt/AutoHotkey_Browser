$ErrorActionPreference = "Stop"
$ProjectRoot = $PSScriptRoot
$DistDir = Join-Path $ProjectRoot "dist"
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"

if (Test-Path -LiteralPath $CargoBin) {
    $env:PATH = "$CargoBin;$env:PATH"
}

Push-Location $ProjectRoot
try {
    Write-Host "Checking formatting..."
    cargo fmt --check
    if ($LASTEXITCODE -ne 0) { throw "cargo fmt --check failed." }

    Write-Host "Running Clippy..."
    cargo clippy --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed." }

    Write-Host "Running unit tests..."
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed." }

    Write-Host "Building release binary..."
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed." }

    $ReleaseExe = Join-Path $ProjectRoot "target\release\AutoHotkey-Browser.exe"
    if (-not (Test-Path -LiteralPath $ReleaseExe)) {
        throw "Release binary not found: $ReleaseExe"
    }

    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
    $DistExe = Join-Path $DistDir "AutoHotkey-Browser.exe"
    Copy-Item -LiteralPath $ReleaseExe -Destination $DistExe -Force

    $Item = Get-Item -LiteralPath $DistExe
    $SizeKb = [math]::Round($Item.Length / 1KB, 2)
    $SizeMb = [math]::Round($Item.Length / 1MB, 3)
    Write-Host "Build succeeded: $DistExe ($SizeKb KB / $SizeMb MB)"
}
finally {
    Pop-Location
}

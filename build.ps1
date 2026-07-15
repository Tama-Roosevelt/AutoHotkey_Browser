param(
    [string]$Version = "1.1.1",
    [string]$Runtime = "win-x64",
    [switch]$SkipInstaller
)

$ErrorActionPreference = "Stop"
$ProjectRoot = $PSScriptRoot
$PublishDir = Join-Path $ProjectRoot "artifacts\publish"
$DistDir = Join-Path $ProjectRoot "dist"

if (Test-Path -LiteralPath $PublishDir) {
    $ResolvedProjectRoot = [IO.Path]::GetFullPath($ProjectRoot)
    $ResolvedPublishDir = [IO.Path]::GetFullPath((Resolve-Path -LiteralPath $PublishDir).Path)
    if (-not $ResolvedPublishDir.StartsWith($ResolvedProjectRoot, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Folder publish berada di luar proyek: $ResolvedPublishDir"
    }
    Remove-Item -LiteralPath $ResolvedPublishDir -Recurse -Force
}

Write-Host "Publishing AutoHotkey-Browser $Version ($Runtime)..."
dotnet publish (Join-Path $ProjectRoot "AutoHotkey-Browser.csproj") `
    --configuration Release `
    --runtime $Runtime `
    --self-contained true `
    --output $PublishDir `
    -p:PublishSingleFile=true `
    -p:Version=$Version `
    -p:FileVersion="$Version.0" `
    -p:AssemblyVersion="$Version.0"

if ($LASTEXITCODE -ne 0) {
    throw "dotnet publish gagal dengan exit code $LASTEXITCODE."
}

$AppExe = Join-Path $PublishDir "AutoHotkey-Browser.exe"
if (-not (Test-Path -LiteralPath $AppExe)) {
    throw "Hasil publish tidak ditemukan: $AppExe"
}

Write-Host "Aplikasi siap: $AppExe"

if ($SkipInstaller) {
    return
}

$IsccCandidates = @(
    (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
    (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe")
)
$Iscc = $IsccCandidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1

if (-not $Iscc) {
    throw "Inno Setup 6 tidak ditemukan. Install Inno Setup, lalu jalankan build.ps1 kembali. Gunakan -SkipInstaller jika hanya memerlukan EXE aplikasi."
}

New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
Write-Host "Building installer..."
& $Iscc "/DMyAppVersion=$Version" (Join-Path $ProjectRoot "installer\AutoHotkey-Browser.iss")

if ($LASTEXITCODE -ne 0) {
    throw "Pembuatan installer gagal dengan exit code $LASTEXITCODE."
}

$SetupExe = Join-Path $DistDir "AutoHotkey-Browser-Setup-$Version.exe"
if (-not (Test-Path -LiteralPath $SetupExe)) {
    throw "Installer tidak ditemukan: $SetupExe"
}

Write-Host "Installer siap: $SetupExe"

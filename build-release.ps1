# One script for both build types. It asks whether you want a dev or release
# build instead of taking a flag.
#
# Dev output:     release\zona-installer-dev.zip
# Release output: release\zona-installer.zip + release\zona-installer.zip.asc

$ProjectRoot = $PSScriptRoot
$releaseDir = Join-Path $ProjectRoot "release"

$Release = $false
do {
    $buildType = Read-Host "Build type: d(ev) or r(elease) [d]"
    switch ($buildType.Trim().ToLowerInvariant()) {
        ""  { $valid = $true }
        "d"  { $valid = $true }
        "dev" { $valid = $true }
        "r"  { $Release = $true; $valid = $true }
        "release" { $Release = $true; $valid = $true }
        default { $valid = $false; Write-Host "Invalid choice. Enter d (dev) or r (release)." -ForegroundColor Yellow }
    }
} while (-not $valid)

if ($Release) {
    $stagingDir = Join-Path $releaseDir "installer"
    $zipPath = Join-Path $releaseDir "zona-installer.zip"
} else {
    $stagingDir = Join-Path $releaseDir "dev-installer"
    $zipPath = Join-Path $releaseDir "zona-installer-dev.zip"
}

$version = Read-Host "Enter version (e.g., v0.0.0)"
if ([string]::IsNullOrWhiteSpace($version)) {
    Write-Error "Version cannot be empty."
    exit 1
}
$version = $version.Trim()

$signKey = ""
if ($Release) {
    $signKey = Read-Host "Enter PGP signing key (id or fingerprint)"
    if ([string]::IsNullOrWhiteSpace($signKey)) {
        Write-Error "A release build must be signed; enter a signing key."
        exit 1
    }
    $signKey = $signKey.Trim()
}

if (-not (Test-Path $releaseDir)) {
    New-Item -ItemType Directory -Path $releaseDir | Out-Null
}

# The update helper verifies releases against this key at runtime, and the file
# is shipped inside the zip. Export it with gpg's --output (NOT a PowerShell
# `>` redirect, which would write UTF-16 and break parsing):
#   gpg --armor --export --output dependencies\public-key.asc <keyid>
$publicKey = Join-Path $ProjectRoot "dependencies\public-key.asc"
if (-not (Test-Path $publicKey)) {
    Write-Warning "dependencies\public-key.asc is missing; the update helper will refuse to verify releases."
}

# update.exe is pinned: built once and re-shipped byte-identical every build so
# its SHA-256 (and the Defender/SmartScreen whitelist) stays stable. It is NOT
# rebuilt here. If src\bin\update.rs changes, rebuild it manually
# (cargo build --release --bin update), copy the new binary here, and resubmit
# the new hash to Microsoft.
$pinnedUpdateExe = Join-Path $ProjectRoot "release\builds\update.exe"
if (-not (Test-Path $pinnedUpdateExe)) {
    Write-Error "Pinned update.exe is missing at release\builds\update.exe. Build it once and copy it there."
    exit 1
}

Push-Location $ProjectRoot
cargo build --release --bin zona-installer
$buildExitCode = $LASTEXITCODE
Pop-Location

if ($buildExitCode -ne 0) {
    Write-Error "Cargo build failed."
    exit 1
}

if (Test-Path $stagingDir) {
    Remove-Item -Recurse -Force $stagingDir
}
New-Item -ItemType Directory -Path "$stagingDir\dependencies" | Out-Null

$sourceExe = Join-Path $ProjectRoot "target\release\zona-installer.exe"
$sourceDeps = Join-Path $ProjectRoot "dependencies\*"

Copy-Item $sourceExe -Destination "$stagingDir\"
Copy-Item $pinnedUpdateExe -Destination "$stagingDir\dependencies\"
Copy-Item $sourceDeps -Destination "$stagingDir\dependencies\" -Recurse

$configFile = Join-Path $stagingDir "dependencies\config.yaml"
if (Test-Path $configFile) {
    $content = Get-Content $configFile -Raw
    $content = $content -replace '\{\{VERSION\}\}', $version
    Set-Content -Path $configFile -Value $content -NoNewline
    Write-Host "Updated config.yaml with version: $version" -ForegroundColor Cyan
}

if (Test-Path $zipPath) {
    Remove-Item $zipPath
}
Compress-Archive -Path $stagingDir -DestinationPath $zipPath

if ($Release) {
    $sigPath = "$zipPath.asc"
    if (Test-Path $sigPath) {
        Remove-Item $sigPath
    }
    & gpg --armor --detach-sign --local-user $signKey --output $sigPath $zipPath
    if ($LASTEXITCODE -ne 0) {
        Write-Error "gpg signing failed."
        exit 1
    }
    Write-Host "Signed: $sigPath" -ForegroundColor Cyan
}

Write-Host "Success! Created $zipPath" -ForegroundColor Green
param(
    [string]$Version = "0.1.0",
    [switch]$SkipAndroid
)

$ErrorActionPreference = "Stop"
$Root = Resolve-Path "$PSScriptRoot\.."
$ReleaseDir = "$Root\dist\release"
New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null

Write-Host "=== 1. Bundling adb & scrcpy sidecars ==="
& "$PSScriptRoot\bundle-sidecars.ps1"

Write-Host "=== 2. Building Windows Tauri v2 Desktop App ==="
Push-Location "$Root\desktop"
npm install
npm run tauri build
Pop-Location

$BundleDir = "$Root\desktop\src-tauri\target\release\bundle"
Get-ChildItem "$BundleDir" -Recurse -Include *.msi, *.exe | ForEach-Object {
    Copy-Item $_.FullName "$ReleaseDir\$($_.Name)" -Force
}

if (-not $SkipAndroid) {
    Write-Host "=== 3. Building Android Companion APK ==="
    Push-Location "$Root\android"
    if (Test-Path ".\gradlew.bat") {
        .\gradlew.bat assembleRelease
        $Apk = Get-ChildItem "app\build\outputs\apk\release\*.apk" -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($Apk) {
            Copy-Item $Apk.FullName "$ReleaseDir\pixel-mirror-companion-v$Version.apk" -Force
        }
    } else {
        Write-Warning "gradlew.bat not found in /android. Open /android in Android Studio or run 'gradle wrapper' with Android SDK configured."
    }
    Pop-Location
}

Write-Host "=== 4. Generating SHA-256 Checksums ==="
Get-ChildItem $ReleaseDir -File | ForEach-Object {
    $hash = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
    "$hash  $($_.Name)"
} | Out-File "$ReleaseDir\SHA256SUMS.txt" -Encoding utf8

Write-Host "Release artifacts ready in $ReleaseDir"

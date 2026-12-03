param(
    [string]$TargetDir = "$PSScriptRoot\..\desktop\src-tauri\binaries"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $TargetDir | Out-Null

function Find-ToolDir([string]$ExeName) {
    $cmd = Get-Command $ExeName -ErrorAction SilentlyContinue
    if ($cmd) { return Split-Path $cmd.Source -Parent }
    return $null
}

$scrcpyDir = Find-ToolDir "scrcpy.exe"
$adbDir = Find-ToolDir "adb.exe"

if (-not $scrcpyDir) {
    Write-Error "scrcpy.exe not found in PATH. Install via: winget install Genymobile.scrcpy"
}

Write-Host "Bundling scrcpy & adb sidecars from $scrcpyDir -> $TargetDir"

Copy-Item "$scrcpyDir\scrcpy.exe" "$TargetDir\scrcpy-x86_64-pc-windows-msvc.exe" -Force
Copy-Item "$scrcpyDir\scrcpy.exe" "$TargetDir\scrcpy.exe" -Force

if (Test-Path "$scrcpyDir\scrcpy-server") {
    Copy-Item "$scrcpyDir\scrcpy-server" "$TargetDir\scrcpy-server" -Force
}

$adbSource = if (Test-Path "$scrcpyDir\adb.exe") { $scrcpyDir } else { $adbDir }
if ($adbSource -and (Test-Path "$adbSource\adb.exe")) {
    Copy-Item "$adbSource\adb.exe" "$TargetDir\adb-x86_64-pc-windows-msvc.exe" -Force
    Copy-Item "$adbSource\adb.exe" "$TargetDir\adb.exe" -Force
}

# Copy supporting DLLs (SDL2, avcodec, AdbWinApi, etc.)
Get-ChildItem "$scrcpyDir\*.dll" -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName "$TargetDir\$($_.Name)" -Force
}

Write-Host "Sidecar bundling complete."

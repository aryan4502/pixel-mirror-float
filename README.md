# Pixel Mirror Float

Ultra-lightweight wireless Android-to-PC floating hardware mockup & companion app (**Rust + Tauri v2** on Windows 11, **Kotlin + Jetpack Compose** on Android), calibrated for the **Google Pixel 9a**.

---

## Downloads (Latest Release)

> [!IMPORTANT]
> Both the **Windows Desktop App** and the **Android Companion APK** receive **OTA updates** directly from this repository's [GitHub Releases](https://github.com/aryan4502/pixel-mirror-float/releases/latest).

| Platform | Download | Notes |
| :--- | :--- | :--- |
| **Windows 11 (Installer .exe)** | [**Download PixelMirrorFloat Setup (.exe)**](https://github.com/aryan4502/pixel-mirror-float/releases/latest/download/PixelMirrorFloat-0.1.3-setup.exe) | Recommended NSIS installer with built-in OTA updater |
| **Windows 11 (MSI)** | [**Download PixelMirrorFloat (.msi)**](https://github.com/aryan4502/pixel-mirror-float/releases/latest/download/PixelMirrorFloat-0.1.3.msi) | Enterprise / MSI package |
| **Android Companion (.apk)** | [**Download PixelMirrorCompanion (.apk)**](https://github.com/aryan4502/pixel-mirror-float/releases/latest/download/PixelMirrorCompanion-v0.1.2.apk) | Signed APK with QR pairing & in-app OTA self-updater |

---

## Monorepo Structure
- `/config/app.config.json` — Central configuration (`aryan4502/pixel-mirror-float` for GitHub Releases OTA, ports, and Pixel 9a default telemetry).
- `/desktop` — Rust + Tauri v2 frameless transparent floating hardware mockup wrapping `adb` and `scrcpy`, with parametric device frame rendering, `--turn-screen-off` lock-screen unlock, orientation auto-rotation, Cinema Mode, and GitHub Releases OTA updater.
- `/android` — Minimalist Kotlin + Jetpack Compose companion APK with CameraX/MLKit one-time QR pairing, `WindowInsets` cutout/corner-radius telemetry extraction, foreground auto-connect service, and in-app GitHub APK OTA self-updater.
- `/scripts` — PowerShell scripts to bundle `adb` + `scrcpy` sidecars and package Windows + Android release artifacts.

## Quick Start

### 1. Bundle `adb` & `scrcpy` Sidecars
```powershell
.\scripts\bundle-sidecars.ps1
```

### 2. Run Desktop App (Dev)
```powershell
cd desktop
npm install
npm run tauri dev
```

### 3. Build Release Artifacts (Windows + Android)
```powershell
.\scripts\build-release.ps1 -Version 0.1.0
```

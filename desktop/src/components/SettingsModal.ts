import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import QRCode from "qrcode";
import type { Preferences, QrPairingInfo, UpdateCheckResult, UpdateProgress } from "../types";

export function openSettingsModal(
  prefs: Preferences,
  appVersion: string,
  onSaved: (next: Preferences) => void,
  onForgotten: () => void,
  autoShowQr = false
): void {
  const existing = document.querySelector(".settings-backdrop");
  if (existing) existing.remove();

  // Hide embedded scrcpy HWND while Settings modal is open
  invoke("set_stream_visible", { visible: false }).catch(() => {});

  const backdrop = document.createElement("div");
  backdrop.className = "settings-backdrop";
  backdrop.innerHTML = `
    <div class="settings-card" role="dialog" aria-modal="true" aria-label="Settings">
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <span style="font-family:var(--font-display);font-weight:700;font-size:1rem;">Settings</span>
        <span class="badge-orange">v${appVersion}</span>
      </div>

      <div class="settings-row">
        <label for="cfgRepo">GitHub Repository (owner/repo)</label>
        <input id="cfgRepo" type="text" value="${prefs.github_owner}/${prefs.github_repo}" />
      </div>

      <div class="settings-row">
        <label for="cfgStartup">Default Startup Behavior</label>
        <select id="cfgStartup">
          <option value="auto_reconnect" ${prefs.startup_behavior === "auto_reconnect" ? "selected" : ""}>Auto-Reconnect &amp; Float</option>
          <option value="tray_only" ${prefs.startup_behavior === "tray_only" ? "selected" : ""}>Listen Silently in Tray</option>
        </select>
      </div>

      <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
        <div class="settings-row">
          <label for="cfgBitrate">Bitrate (Mbps)</label>
          <select id="cfgBitrate">
            <option value="8" ${prefs.video_bitrate_mbps === 8 ? "selected" : ""}>8 Mbps</option>
            <option value="16" ${prefs.video_bitrate_mbps === 16 ? "selected" : ""}>16 Mbps</option>
            <option value="24" ${prefs.video_bitrate_mbps === 24 ? "selected" : ""}>24 Mbps</option>
          </select>
        </div>
        <div class="settings-row">
          <label for="cfgFps">Max FPS</label>
          <select id="cfgFps">
            <option value="30" ${prefs.max_fps === 30 ? "selected" : ""}>30 fps</option>
            <option value="60" ${prefs.max_fps === 60 ? "selected" : ""}>60 fps</option>
            <option value="90" ${prefs.max_fps === 90 ? "selected" : ""}>90 fps</option>
          </select>
        </div>
      </div>

      <label class="settings-toggle">
        <span>Audio Forwarding</span>
        <input id="cfgAudio" type="checkbox" ${prefs.audio_forwarding ? "checked" : ""} />
      </label>
      <label class="settings-toggle">
        <span>Turn Phone Screen Off</span>
        <input id="cfgScreenOff" type="checkbox" ${prefs.turn_screen_off ? "checked" : ""} />
      </label>
      <label class="settings-toggle">
        <span>Auto-Check Updates</span>
        <input id="cfgAutoUpdate" type="checkbox" ${prefs.auto_check_updates ? "checked" : ""} />
      </label>

      <div style="border-top:1px solid var(--border-subtle);padding-top:10px;display:flex;flex-direction:column;gap:8px;">
        <button class="btn-secondary" id="btnShowQr" type="button">Show Pairing QR Code</button>
        <div id="settingsQrBox" style="display:none;flex-direction:column;align-items:center;gap:6px;background:#fff;padding:10px;border-radius:10px;border:1px solid var(--border-subtle);">
          <div id="settingsQrSvg"></div>
          <div id="settingsQrMeta" style="font-family:var(--font-mono);font-size:0.68rem;color:var(--text-muted);"></div>
        </div>
      </div>

      <div style="border-top:1px solid var(--border-subtle);padding-top:10px;display:flex;flex-direction:column;gap:8px;">
        <button class="btn-secondary" id="btnCheckUpdates" type="button">Check for Updates (GitHub)</button>
        <div id="updateStatus" style="font-size:0.74rem;color:var(--text-muted);"></div>
        <div class="progress-track" id="updateTrack" style="display:none;">
          <div class="progress-fill" id="updateFill"></div>
        </div>
        <button class="btn-primary" id="btnInstallUpdate" type="button" style="display:none;">Download &amp; Install Update</button>
      </div>

      <div style="display:flex;justify-content:space-between;gap:8px;margin-top:4px;">
        <button class="btn-secondary" id="btnForget" type="button" style="color:#dc2626;border-color:rgba(220,38,38,0.3);">Forget Device</button>
        <div style="display:flex;gap:6px;">
          <button class="btn-secondary" id="btnClose" type="button">Cancel</button>
          <button class="btn-primary" id="btnSave" type="button">Save</button>
        </div>
      </div>
    </div>
  `;

  document.body.appendChild(backdrop);

  const statusEl = backdrop.querySelector<HTMLElement>("#updateStatus")!;
  const trackEl = backdrop.querySelector<HTMLElement>("#updateTrack")!;
  const fillEl = backdrop.querySelector<HTMLElement>("#updateFill")!;
  const installBtn = backdrop.querySelector<HTMLButtonElement>("#btnInstallUpdate")!;

  let unlistenProgress: (() => void) | null = null;
  const close = () => {
    unlistenProgress?.();
    backdrop.remove();
    invoke("set_stream_visible", { visible: true }).catch(() => {});
  };

  const qrBox = backdrop.querySelector<HTMLElement>("#settingsQrBox")!;
  const qrSvg = backdrop.querySelector<HTMLElement>("#settingsQrSvg")!;
  const qrMeta = backdrop.querySelector<HTMLElement>("#settingsQrMeta")!;

  const loadQr = async () => {
    qrBox.style.display = "flex";
    qrMeta.textContent = "Generating QR…";
    try {
      const info = await invoke<QrPairingInfo>("start_qr_pairing");
      qrSvg.innerHTML = await QRCode.toString(JSON.stringify(info), {
        type: "svg",
        margin: 1,
        width: 170,
        color: { dark: "#1a1b1e", light: "#ffffff" },
      });
      qrMeta.textContent = `${info.ip}:${info.port} • Scan with Android app`;
    } catch (err) {
      qrMeta.textContent = `QR Error: ${String(err)}`;
    }
  };

  backdrop.querySelector("#btnShowQr")?.addEventListener("click", loadQr);
  if (autoShowQr) {
    loadQr();
  }

  backdrop.querySelector("#btnClose")?.addEventListener("click", close);

  backdrop.querySelector("#btnSave")?.addEventListener("click", async () => {
    const repoVal = backdrop.querySelector<HTMLInputElement>("#cfgRepo")!.value.trim();
    const [owner, repo] = repoVal.includes("/") ? repoVal.split("/") : [prefs.github_owner, prefs.github_repo];
    const next: Preferences = {
      ...prefs,
      github_owner: owner.trim(),
      github_repo: repo.trim(),
      startup_behavior: backdrop.querySelector<HTMLSelectElement>("#cfgStartup")!.value,
      video_bitrate_mbps: Number(backdrop.querySelector<HTMLSelectElement>("#cfgBitrate")!.value),
      max_fps: Number(backdrop.querySelector<HTMLSelectElement>("#cfgFps")!.value),
      audio_forwarding: backdrop.querySelector<HTMLInputElement>("#cfgAudio")!.checked,
      turn_screen_off: backdrop.querySelector<HTMLInputElement>("#cfgScreenOff")!.checked,
      auto_check_updates: backdrop.querySelector<HTMLInputElement>("#cfgAutoUpdate")!.checked,
    };
    await invoke("save_preferences", { prefs: next });
    onSaved(next);
    close();
  });

  backdrop.querySelector("#btnForget")?.addEventListener("click", async () => {
    await invoke("forget_paired_device");
    onForgotten();
    close();
  });

  backdrop.querySelector("#btnCheckUpdates")?.addEventListener("click", async () => {
    statusEl.textContent = "Checking GitHub Releases…";
    try {
      const res = await invoke<UpdateCheckResult>("check_for_updates");
      if (res.update_available && res.download_url && res.asset_name) {
        statusEl.textContent = `Update v${res.latest_version} available! ${res.release_notes.slice(0, 120)}`;
        installBtn.style.display = "block";
        installBtn.onclick = async () => {
          trackEl.style.display = "block";
          unlistenProgress = await listen<UpdateProgress>("update-progress", (e) => {
            fillEl.style.width = `${Math.round(e.payload.percent)}%`;
          });
          await invoke("install_update", {
            downloadUrl: res.download_url,
            assetName: res.asset_name,
          });
          statusEl.textContent = "Installer launched. Restarting…";
        };
      } else {
        statusEl.textContent = `You are on the latest version (v${res.current_version}).`;
      }
    } catch (err) {
      statusEl.textContent = `Update check failed: ${String(err)}`;
    }
  });
}

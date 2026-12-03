import QRCode from "qrcode";
import type { QrPairingInfo } from "../types";

export async function renderQrPairingCard(
  container: HTMLElement,
  info: QrPairingInfo,
  onOpenSettings: () => void
): Promise<void> {
  const payload = JSON.stringify(info);
  const svgMarkup = await QRCode.toString(payload, {
    type: "svg",
    margin: 1,
    width: 196,
    color: {
      dark: "#1a1b1e",
      light: "#ffffff",
    },
  });

  container.innerHTML = `
    <div class="qr-card" role="region" aria-label="QR Pairing Card">
      <div class="qr-header">
        <span class="qr-title">Pair Android Device</span>
        <span class="badge-orange">1ST LAUNCH</span>
      </div>
      <div class="qr-frame">${svgMarkup}</div>
      <p class="qr-subtitle">
        Scan once with the <strong>Pixel Mirror</strong> Android companion to exchange hardware telemetry and establish Wireless ADB.
      </p>
      <div class="qr-telemetry">
        <span>${info.ip}:${info.port}</span>
        <span>${info.token.slice(0, 8)}…</span>
      </div>
      <div style="display:flex;justify-content:flex-end;">
        <button class="btn-secondary" id="qrSettingsBtn" type="button">Settings</button>
      </div>
    </div>
  `;

  container
    .querySelector<HTMLButtonElement>("#qrSettingsBtn")
    ?.addEventListener("click", onOpenSettings);
}

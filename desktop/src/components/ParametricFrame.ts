import type { DeviceTelemetry } from "../types";

export interface FrameController {
  setLandscape: (landscape: boolean) => void;
  setCinemaMode: (cinema: boolean) => void;
  setStatusText: (title: string, subtitle: string, hidden?: boolean) => void;
  showWirelessPairPrompt: (
    ipAddress: string,
    onPair: (pairPort: number, pairCode: string, connectPort?: number) => Promise<void>
  ) => void;
  getCanvas: () => HTMLCanvasElement | null;
}

/**
 * Modular parametric hardware frame renderer.
 * Calibrated by default for Google Pixel 9a (1080x2424, 420dpi, 28dp corners, top-center punch-hole)
 * and dynamically adapts aspect ratio, corner radius, and cutout geometry for any Android telemetry.
 */
export function renderParametricFrame(
  host: HTMLElement,
  telemetry: DeviceTelemetry,
  onHardwareKey: (keycode: number) => void
): FrameController {
  const aspect = telemetry.screen_width_px / Math.max(1, telemetry.screen_height_px);
  const frameHeight = 610;
  const frameWidth = Math.round(frameHeight * aspect);

  // Convert dp corner radius to scaled preview pixels
  const scaleFactor = frameWidth / (telemetry.screen_width_px / (telemetry.density_dpi / 160));
  const cornerPx = Math.max(12, Math.min(44, Math.round(telemetry.corner_radius_dp * scaleFactor)));
  const bezelPx = 10;

  // Compute proportional camera cutout
  let cutoutHtml = "";
  if (telemetry.camera_cutout_type !== "none") {
    const cutoutW = Math.max(
      10,
      Math.round((telemetry.camera_cutout_bounds.width / telemetry.screen_width_px) * frameWidth)
    );
    const cutoutH = Math.max(
      10,
      Math.round((telemetry.camera_cutout_bounds.height / telemetry.screen_height_px) * frameHeight)
    );
    const cutoutTop = Math.max(
      8,
      Math.round((telemetry.camera_cutout_bounds.y / telemetry.screen_height_px) * frameHeight)
    );
    const radius = telemetry.camera_cutout_type === "pill" ? "999px" : "50%";
    cutoutHtml = `<div class="camera-cutout" style="top:${cutoutTop}px;width:${cutoutW}px;height:${cutoutH}px;border-radius:${radius};"></div>`;
  }

  host.innerHTML = `
    <div class="device-chassis" id="deviceChassis"
         style="width:${frameWidth + bezelPx * 2}px;height:${frameHeight + bezelPx * 2}px;padding:${bezelPx}px;border-radius:${cornerPx + 8}px;">
      <button class="side-hw-btn" id="hwPowerBtn" title="Power / Lock (KEYCODE_POWER)" style="top:145px;height:40px;" aria-label="Power button"></button>
      <button class="side-hw-btn" id="hwVolUpBtn" title="Volume Up (KEYCODE_VOLUME_UP)" style="top:210px;height:36px;" aria-label="Volume Up button"></button>
      <button class="side-hw-btn" id="hwVolDownBtn" title="Volume Down (KEYCODE_VOLUME_DOWN)" style="top:254px;height:36px;" aria-label="Volume Down button"></button>

      <div class="device-screen" style="border-radius:${cornerPx}px;">
        ${cutoutHtml}
        <canvas class="video-canvas" id="mirrorCanvas" width="${telemetry.screen_width_px}" height="${telemetry.screen_height_px}"></canvas>
        <div class="stream-overlay" id="streamOverlay" style="pointer-events:auto;">
          <span class="badge-orange">${telemetry.manufacturer} ${telemetry.model_name}</span>
          <div style="font-family:var(--font-display);font-size:1rem;font-weight:600;" id="overlayTitle">
            Connecting…
          </div>
          <div style="font-size:0.75rem;color:#9ca3af;max-width:220px;" id="overlaySub">
            Physical screen stays off (--turn-screen-off). Unlock directly from Windows.
          </div>
          <div id="wirelessPairBox" style="display:none;width:100%;max-width:230px;margin-top:8px;flex-direction:column;gap:6px;text-align:left;">
            <div style="font-size:0.7rem;color:#d1d5db;line-height:1.35;">
              Turn on <strong>Developer Options → Wireless Debugging</strong> on phone:
            </div>
            <input id="wpPairPort" type="number" placeholder="Pair Port (e.g. 37123)" style="padding:6px 8px;border-radius:6px;border:1px solid rgba(255,255,255,0.18);background:#16181d;color:#f4f2ed;font-size:0.75rem;" />
            <input id="wpPairCode" type="text" placeholder="6-digit Pair Code" style="padding:6px 8px;border-radius:6px;border:1px solid rgba(255,255,255,0.18);background:#16181d;color:#f4f2ed;font-size:0.75rem;" />
            <input id="wpConnPort" type="number" placeholder="Connect Port (optional)" style="padding:6px 8px;border-radius:6px;border:1px solid rgba(255,255,255,0.18);background:#16181d;color:#f4f2ed;font-size:0.75rem;" />
            <button id="wpPairBtn" class="btn-primary" type="button" style="width:100%;margin-top:2px;">Pair &amp; Connect</button>
            <div id="wpErr" style="font-size:0.68rem;color:#f87171;"></div>
          </div>
        </div>
      </div>
    </div>
  `;

  // Android KeyEvents: POWER=26, VOLUME_UP=24, VOLUME_DOWN=25
  host.querySelector("#hwPowerBtn")?.addEventListener("click", () => onHardwareKey(26));
  host.querySelector("#hwVolUpBtn")?.addEventListener("click", () => onHardwareKey(24));
  host.querySelector("#hwVolDownBtn")?.addEventListener("click", () => onHardwareKey(25));

  const chassis = host.querySelector<HTMLElement>("#deviceChassis");
  const overlay = host.querySelector<HTMLElement>("#streamOverlay");
  const overlayTitle = host.querySelector<HTMLElement>("#overlayTitle");
  const overlaySub = host.querySelector<HTMLElement>("#overlaySub");
  const pairBox = host.querySelector<HTMLElement>("#wirelessPairBox");
  const pairBtn = host.querySelector<HTMLButtonElement>("#wpPairBtn");
  const pairPortInput = host.querySelector<HTMLInputElement>("#wpPairPort");
  const pairCodeInput = host.querySelector<HTMLInputElement>("#wpPairCode");
  const connPortInput = host.querySelector<HTMLInputElement>("#wpConnPort");
  const pairErr = host.querySelector<HTMLElement>("#wpErr");
  const canvas = host.querySelector<HTMLCanvasElement>("#mirrorCanvas");

  // Initialize hardware-accelerated WebCodecs VideoDecoder if supported
  if (canvas && "VideoDecoder" in window) {
    initWebCodecsSurface(canvas);
  }

  return {
    setLandscape(landscape: boolean) {
      if (!chassis) return;
      if (!chassis.classList.contains("cinema")) {
        chassis.classList.toggle("landscape", landscape);
      }
    },
    setCinemaMode(cinema: boolean) {
      if (!chassis) return;
      chassis.classList.toggle("cinema", cinema);
      if (cinema) chassis.classList.remove("landscape");
    },
    setStatusText(title: string, subtitle: string, hidden = false) {
      if (overlayTitle) overlayTitle.textContent = title;
      if (overlaySub) overlaySub.textContent = subtitle;
      if (overlay) overlay.classList.toggle("hidden", hidden);
      if (hidden && pairBox) pairBox.style.display = "none";
    },
    showWirelessPairPrompt(ipAddress, onPair) {
      if (overlay) overlay.classList.remove("hidden");
      if (overlayTitle) overlayTitle.textContent = `Wireless ADB (${ipAddress})`;
      if (overlaySub) {
        overlaySub.textContent = "Enter Wireless Debugging pairing code once, or connect USB and run 'adb tcpip 5555'.";
      }
      if (pairBox) pairBox.style.display = "flex";
      if (pairBtn) {
        pairBtn.onclick = async () => {
          const pPort = Number(pairPortInput?.value || 0);
          const pCode = (pairCodeInput?.value || "").trim();
          const cPort = connPortInput?.value ? Number(connPortInput.value) : undefined;
          if (!pPort || !pCode) {
            if (pairErr) pairErr.textContent = "Enter Pair Port and 6-digit code.";
            return;
          }
          if (pairErr) pairErr.textContent = "";
          pairBtn.disabled = true;
          pairBtn.textContent = "Pairing…";
          try {
            await onPair(pPort, pCode, cPort);
          } catch (err) {
            if (pairErr) pairErr.textContent = String(err);
          } finally {
            pairBtn.disabled = false;
            pairBtn.textContent = "Pair & Connect";
          }
        };
      }
    },
    getCanvas: () => canvas,
  };
}

function initWebCodecsSurface(canvas: HTMLCanvasElement): void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  try {
    const decoder = new VideoDecoder({
      output: (frame) => {
        ctx.drawImage(frame, 0, 0, canvas.width, canvas.height);
        frame.close();
      },
      error: (err) => {
        console.warn("WebCodecs decoder warning:", err);
      },
    });
    decoder.configure({ codec: "avc1.42E01E", optimizeForLatency: true });
  } catch {
    // Native scrcpy GPU window handles rendering when raw WebSocket stream is not active
  }
}

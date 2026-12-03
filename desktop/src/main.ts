import "./styles/main.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import type { AppConfig, PairedDevice, QrPairingInfo } from "./types";
import { renderQrPairingCard } from "./components/QrPairingCard";
import { renderParametricFrame, type FrameController } from "./components/ParametricFrame";
import { renderHoverPill } from "./components/HoverPill";
import { openSettingsModal } from "./components/SettingsModal";

const APP_VERSION = "0.1.4";

async function bootstrap(): Promise<void> {
  const root = document.querySelector<HTMLElement>("#app");
  if (!root) return;

  let config = await invoke<AppConfig>("get_app_state");
  let frameCtrl: FrameController | null = null;
  let isCinema = false;
  let isPinned = config.preferences.always_on_top;

  const win = getCurrentWindow();
  await win.setAlwaysOnTop(isPinned);

  const syncEmbeddedRect = () => {
    const screenEl = document.querySelector<HTMLElement>(".device-screen");
    if (!screenEl) return;
    const rect = screenEl.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    invoke("sync_stream_rect", {
      x: Math.round(rect.left * dpr),
      y: Math.round(rect.top * dpr),
      width: Math.round(rect.width * dpr),
      height: Math.round(rect.height * dpr),
    }).catch(() => {});
  };

  window.addEventListener("resize", () => {
    requestAnimationFrame(syncEmbeddedRect);
  });

  const openSettings = (showQr = false) => {
    openSettingsModal(
      config.preferences,
      APP_VERSION,
      (nextPrefs) => {
        config.preferences = nextPrefs;
      },
      async () => {
        config.paired_device = null;
        await renderCurrentState();
      },
      showQr
    );
  };

  // Right-click context menu opens Settings cleanly without cluttering the floating mockup
  window.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    openSettings();
  });

  async function renderCurrentState(): Promise<void> {
    if (!root) return;

    if (!config.paired_device) {
      await win.setSize(new LogicalSize(340, 440));
      const qrInfo = await invoke<QrPairingInfo>("start_qr_pairing");
      await renderQrPairingCard(root, qrInfo, openSettings);
      return;
    }

    await win.setSize(new LogicalSize(360, 740));
    root.innerHTML = `
      <div class="mockup-stage">
        <div id="frameMount"></div>
        <div id="pillMount"></div>
      </div>
    `;

    const frameMount = root.querySelector<HTMLElement>("#frameMount")!;
    const pillMount = root.querySelector<HTMLElement>("#pillMount")!;

    frameCtrl = renderParametricFrame(
      frameMount,
      config.paired_device.telemetry,
      (keycode) => {
        invoke("send_android_key", { keycode }).catch(console.error);
      }
    );

    renderHoverPill(pillMount, isPinned, {
      onToggleCinema: () => {
        isCinema = !isCinema;
        frameCtrl?.setCinemaMode(isCinema);
        if (isCinema) {
          win.setSize(new LogicalSize(960, 580)).then(() => setTimeout(syncEmbeddedRect, 120)).catch(console.error);
        } else {
          win.setSize(new LogicalSize(360, 740)).then(() => setTimeout(syncEmbeddedRect, 120)).catch(console.error);
        }
        return isCinema;
      },
      onTogglePin: async () => {
        isPinned = !isPinned;
        await win.setAlwaysOnTop(isPinned);
        return isPinned;
      },
      onKey: (keycode) => {
        invoke("send_android_key", { keycode }).catch(console.error);
      },
      onOpenSettings: (showQr) => openSettings(showQr),
    });

    requestAnimationFrame(syncEmbeddedRect);

    invoke("connect_paired_device").catch(() => {
      if (config.paired_device) {
        frameCtrl?.showWirelessPairPrompt(
          config.paired_device.ip_address,
          async (pairPort, pairCode, connectPort) => {
            await invoke("pair_wireless_adb", {
              pairPort,
              pairCode,
              connectPort: connectPort ?? null,
            });
          }
        );
      }
    });
  }

  await listen<PairedDevice>("device-paired", async (event) => {
    config.paired_device = event.payload;
    await renderCurrentState();
  });

  await listen<boolean>("orientation-changed", (event) => {
    frameCtrl?.setLandscape(event.payload);
    setTimeout(syncEmbeddedRect, 200);
  });

  await listen<string>("mirror-status", (event) => {
    if (event.payload === "connected") {
      syncEmbeddedRect();
      frameCtrl?.setStatusText("Connected", "Wireless ADB stream active", true);
    }
  });

  await listen("mirror-disconnected", () => {
    if (config.paired_device) {
      frameCtrl?.showWirelessPairPrompt(
        config.paired_device.ip_address,
        async (pairPort, pairCode, connectPort) => {
          await invoke("pair_wireless_adb", {
            pairPort,
            pairCode,
            connectPort: connectPort ?? null,
          });
        }
      );
    }
  });

  await listen("open-settings", () => openSettings(false));

  await renderCurrentState();
}

bootstrap().catch(console.error);

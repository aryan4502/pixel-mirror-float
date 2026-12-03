export interface HoverPillActions {
  onToggleCinema: () => boolean;
  onTogglePin: () => Promise<boolean>;
  onKey: (keycode: number) => void;
  onOpenSettings: (showQr?: boolean) => void;
}

export function renderHoverPill(
  host: HTMLElement,
  initialPinned: boolean,
  actions: HoverPillActions
): void {
  host.innerHTML = `
    <div class="hover-pill" role="toolbar" aria-label="Floating device controls">
      <button class="pill-btn" id="pillCinema" title="Cinema / Full-View Mode">Cinema</button>
      <button class="pill-btn ${initialPinned ? "active" : ""}" id="pillPin" title="Toggle Always-on-Top">Pin</button>
      <button class="pill-btn" id="pillVolDown" title="Volume Down">Vol-</button>
      <button class="pill-btn" id="pillVolUp" title="Volume Up">Vol+</button>
      <button class="pill-btn" id="pillPower" title="Power / Lock">Lock</button>
      <button class="pill-btn" id="pillBack" title="Back">Back</button>
      <button class="pill-btn" id="pillHome" title="Home">Home</button>
      <button class="pill-btn" id="pillQr" title="Show Pairing QR Code">QR</button>
      <button class="pill-btn" id="pillSettings" title="Settings">⚙</button>
    </div>
  `;

  const cinemaBtn = host.querySelector<HTMLButtonElement>("#pillCinema");
  const pinBtn = host.querySelector<HTMLButtonElement>("#pillPin");

  cinemaBtn?.addEventListener("click", () => {
    const active = actions.onToggleCinema();
    cinemaBtn.classList.toggle("active", active);
  });

  pinBtn?.addEventListener("click", async () => {
    const pinned = await actions.onTogglePin();
    pinBtn.classList.toggle("active", pinned);
  });

  host.querySelector("#pillVolDown")?.addEventListener("click", () => actions.onKey(25));
  host.querySelector("#pillVolUp")?.addEventListener("click", () => actions.onKey(24));
  host.querySelector("#pillPower")?.addEventListener("click", () => actions.onKey(26));
  host.querySelector("#pillBack")?.addEventListener("click", () => actions.onKey(4));
  host.querySelector("#pillHome")?.addEventListener("click", () => actions.onKey(3));
  host.querySelector("#pillQr")?.addEventListener("click", () => actions.onOpenSettings(true));
  host.querySelector("#pillSettings")?.addEventListener("click", () => actions.onOpenSettings(false));
}

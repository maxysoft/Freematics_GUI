// Dashboard view: tab bar (Live Data, Network, Server, Hardware, Backup) + content
// area. Polls getLiveData every 1s on the Live tab and renders gauges for
// BATT/RSSI/SAT/SPD. Other tabs render their respective form views.

import "../components/gauge";
import { appState } from "../lib/state";
import { getConfig, getLiveData, getFirmwareVersion, type DeviceConfig, type LiveData } from "../lib/tauri";
import { escapeText } from "../lib/html";
import { createNetworkView } from "./network";
import type { FormView } from "./form-shared";
import { createServerView } from "./server";
import { createHardwareView } from "./hardware";
import { createBackupView } from "./backup";

export type DashboardTab = "live" | "network" | "server" | "hardware" | "backup";

export interface DashboardViewOptions {
  portPath: string;
  config: DeviceConfig;
  onConfigChanged?: (cfg: DeviceConfig) => void;
  onDisconnect?: () => void;
  onOpenFlashWizard?: () => void;
  /** When true, live polling is suspended (e.g. flash wizard open). */
  pollingPaused?: () => boolean;
}

export interface DashboardView {
  el: HTMLElement;
  unmount(): void;
  refreshConfig(config: DeviceConfig): void;
  pausePolling(): void;
  resumePolling(): void;
}

const FORMS = { network: createNetworkView, server: createServerView, hardware: createHardwareView };

const TABS: Array<{ id: DashboardTab; label: string }> = [
  { id: "live", label: "Live Data" },
  { id: "network", label: "Network" },
  { id: "server", label: "Server" },
  { id: "hardware", label: "Hardware" },
  { id: "backup", label: "Backup" },
];

export function createDashboardView(opts: DashboardViewOptions): DashboardView {
  const el = document.createElement("section");
  el.className = "dashboard";
  el.setAttribute("aria-label", "Device dashboard");
  let active: DashboardTab = "live";
  let config: DeviceConfig = { ...opts.config };
  let live: LiveData | null = null;
  let firmware = appState.firmwareVersion;
  let timer: number | null = null;
  let livePolling = false;
  // Separate from live polling: a slow heartbeat on config tabs so the device's
  // keep-awake window (firmware fcmAwake) never lapses and it can't drop into
  // standby() mid-configuration. On the live tab the 3s poll already covers it.
  let keepAliveTimer: number | null = null;
  const formViews: Partial<Record<DashboardTab, FormView | { el: HTMLElement; refresh(): void }>> = {};
  // Set from import start until the post-import re-read succeeds.
  let configStale = false;
  const latest = (): DeviceConfig => config;
  const blocked = (): string | null =>
    configStale ? "Device config is being re-read after import — wait, or reconnect if it failed." : null;
  const onApplied = (c: DeviceConfig): void => {
    config = c;
    opts.onConfigChanged?.(c);
  };

  function render(): void {
    el.innerHTML = `
      <div class="dashboard-toolbar">
        <div class="tabbar" role="tablist">
          ${TABS.map(
            (t) => `
            <button class="tab" role="tab" id="tab-${t.id}" aria-selected="${t.id === active}" data-tab="${t.id}" tabindex="${t.id === active ? 0 : -1}">
              ${t.label}
            </button>`
          ).join("")}
        </div>
        <button class="btn primary" id="flash-fw-btn" type="button" aria-label="Flash Firmware">⚡ Flash Firmware</button>
      </div>
      <div class="tab-panel" role="tabpanel" id="panel-${active}"></div>
    `;
    el.querySelectorAll<HTMLButtonElement>(".tab").forEach((btn) => {
      btn.addEventListener("click", () => switchTab(btn.dataset.tab as DashboardTab));
      btn.addEventListener("keydown", (e) => onTabKey(e));
    });
    el.querySelector("#flash-fw-btn")?.addEventListener("click", () => {
      opts.onOpenFlashWizard?.();
    });
    renderPanel();
  }

  function onTabKey(e: KeyboardEvent): void {
    const tabs = Array.from(el.querySelectorAll<HTMLButtonElement>(".tab"));
    const idx = tabs.findIndex((t) => t.dataset.tab === active);
    let next = idx;
    if (e.key === "ArrowRight") next = (idx + 1) % tabs.length;
    else if (e.key === "ArrowLeft") next = (idx - 1 + tabs.length) % tabs.length;
    else return;
    e.preventDefault();
    switchTab(tabs[next].dataset.tab as DashboardTab);
    tabs[next].focus();
  }

  function switchTab(tab: DashboardTab): void {
    active = tab;
    render();
  }

  function renderPanel(): void {
    const panel = el.querySelector(".tab-panel") as HTMLElement;
    panel.innerHTML = "";
    if (active === "live") {
      panel.appendChild(renderLive());
      startLivePolling();
    } else if (active === "backup") {
      const v = formViews.backup ?? createBackupView({
        portPath: opts.portPath,
        onImporting: () => {
          configStale = true;
        },
        onImported: reloadConfig,
      });
      formViews.backup = v;
      panel.appendChild(v.el);
      stopLivePolling();
    } else {
      const v = formViews[active] ?? FORMS[active](opts.portPath, config, onApplied, latest, blocked);
      formViews[active] = v;
      panel.appendChild(v.el);
      stopLivePolling();
    }
  }

  // An import rewrites the device config; re-read it so no tab re-sends pre-import values.
  async function reloadConfig(): Promise<void> {
    const cfg = await getConfig(opts.portPath);
    refreshConfig(cfg);
    configStale = false;
    opts.onConfigChanged?.(cfg);
  }

  function renderLive(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "live-grid";
    const l = live;
    // `||` not `??`: the modem reports RSSI 0 when it has no reading.
    wrap.innerHTML = `
      <article class="card gauge-card">
        <fm-gauge label="Battery" unit="V" min="0" max="15" precision="1" value="${l?.battery_v ?? 0}"></fm-gauge>
      </article>
      <article class="card gauge-card">
        <fm-gauge label="RSSI" unit="dBm" min="-120" max="-30" precision="0" value="${l?.rssi || -120}"></fm-gauge>
      </article>
      <article class="card gauge-card">
        <fm-gauge label="Satellites" min="0" max="20" precision="0" value="${l?.sat ?? 0}"></fm-gauge>
      </article>
      <article class="card gauge-card">
        <fm-gauge label="Speed" unit="km/h" min="0" max="200" precision="0" value="${l?.spd ?? 0}"></fm-gauge>
      </article>
      <article class="card live-detail">
        <h3>Telemetry</h3>
        <dl>
          <dt>VIN</dt><dd>${escapeText(orDash(l?.vin))}</dd>
          <dt>Lat / Lng</dt><dd>${l ? `${l.lat.toFixed(5)}, ${l.lng.toFixed(5)}` : "—"}</dd>
          <dt>Altitude</dt><dd>${l ? `${l.alt.toFixed(1)} m` : "—"}</dd>
          <dt>Course</dt><dd>${l ? `${l.crs.toFixed(0)}°` : "—"}</dd>
          <dt>Firmware</dt><dd>${escapeText(formatFirmware(firmware))}</dd>
          <dt>Uptime</dt><dd>${l ? formatUptime(l.uptime_ms) : "—"}</dd>
          <dt>Operator</dt><dd>${escapeText(orDash(l?.net_op))}</dd>
          <dt>IP</dt><dd>${escapeText(orDash(l?.net_ip))}</dd>
        </dl>
        <p class="muted live-note">Live values are reported by the device only while it is powered and running (engine on for OBD/battery, clear sky for GPS, modem registered for signal/operator). Fields with no current reading show 0 or “—”.</p>
      </article>
    `;
    return wrap;
  }

  function startLivePolling(): void {
    if (livePolling) return;
    livePolling = true;
    void pollLive();
    // 3s cadence: each poll reopens the port and the firmware shares this serial
    // line, so polling too fast contends with the device's own output.
    timer = window.setInterval(() => void pollLive(), 3000);
  }

  function stopLivePolling(): void {
    livePolling = false;
    if (timer !== null) {
      window.clearInterval(timer);
      timer = null;
    }
  }

  function startKeepAlive(): void {
    if (keepAliveTimer !== null) return;
    keepAliveTimer = window.setInterval(() => void keepAlive(), 20000);
  }

  function stopKeepAlive(): void {
    if (keepAliveTimer !== null) {
      window.clearInterval(keepAliveTimer);
      keepAliveTimer = null;
    }
  }

  // Heartbeat to keep the device awake while parked on a config tab. The live
  // tab's own poll already does this, so skip there; never run while paused
  // (flash wizard) — the port must be free. The reply is ignored.
  async function keepAlive(): Promise<void> {
    if (active === "live") return;
    if (opts.pollingPaused && opts.pollingPaused()) return;
    try {
      await getLiveData(opts.portPath);
    } catch {
      /* keep-alive is best-effort */
    }
  }

  /** Pause all serial activity (e.g. while the flash wizard is open). */
  function pausePolling(): void {
    stopLivePolling();
    stopKeepAlive();
  }

  /** Resume polling/heartbeat after a pause. */
  function resumePolling(): void {
    if (active === "live") startLivePolling();
    startKeepAlive();
    // closeFlashWizard clears the cache: the device may run new firmware now.
    if (appState.firmwareVersion === undefined) {
      firmware = undefined;
      void loadFirmware();
    }
  }

  async function pollLive(): Promise<void> {
    if (!livePolling) return;
    if (opts.pollingPaused && opts.pollingPaused()) {
      return;
    }
    try {
      live = await getLiveData(opts.portPath);
    } catch {
      live = null;
    }
    refreshLivePanel();
  }

  function refreshLivePanel(): void {
    if (active !== "live") return;
    const panel = el.querySelector(".tab-panel") as HTMLElement | null;
    if (panel) {
      panel.innerHTML = "";
      panel.appendChild(renderLive());
    }
  }

  async function loadFirmware(): Promise<void> {
    if (firmware !== undefined) return;
    try {
      firmware = await getFirmwareVersion(opts.portPath);
    } catch {
      return;
    }
    appState.firmwareVersion = firmware;
    refreshLivePanel();
  }

  function refreshConfig(cfg: DeviceConfig): void {
    config = { ...cfg };
    for (const t of ["network", "server", "hardware"] as const) (formViews[t] as FormView | undefined)?.refresh(config);
  }

  function unmount(): void {
    stopLivePolling();
    stopKeepAlive();
  }

  render();
  startKeepAlive();
  if (!(opts.pollingPaused && opts.pollingPaused())) void loadFirmware();
  return { el, unmount, refreshConfig, pausePolling, resumePolling };
}

function formatUptime(ms: number): string {
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  return `${h}h ${m}m ${sec}s`;
}

export const MIN_FW_WITH_VERSION = "1.5.0-beta";

// undefined = not queried yet; null = firmware too old to answer FW_VER.
export function formatFirmware(v: string | null | undefined): string {
  if (v === undefined) return "—";
  return v ?? `older than ${MIN_FW_WITH_VERSION}`;
}

// Empty / whitespace (e.g. firmware "N/A" mapped to "") renders as an em dash.
function orDash(s: string | null | undefined): string {
  return s && s.trim() ? s : "—";
}


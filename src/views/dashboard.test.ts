import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("../lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/tauri")>()),
  getLiveData: vi.fn().mockRejectedValue(new Error("no data")),
  getFirmwareVersion: vi.fn(),
  getConfig: vi.fn(),
  setConfig: vi.fn(),
  importConfig: vi.fn(),
  getFirmwareInfo: vi.fn().mockRejectedValue(new Error("none")),
}));

import "../components/form-field";
import { createDashboardView, formatFirmware, type DashboardView } from "./dashboard";
import { getConfig, getFirmwareVersion, getLiveData, importConfig, setConfig } from "../lib/tauri";
import { appState } from "../lib/state";
import type { DeviceConfig } from "../lib/tauri";

const mockedFw = getFirmwareVersion as ReturnType<typeof vi.fn>;
const mockedLive = getLiveData as ReturnType<typeof vi.fn>;
const mockedGet = getConfig as ReturnType<typeof vi.fn>;
const mockedSet = setConfig as ReturnType<typeof vi.fn>;
const mockedImport = importConfig as ReturnType<typeof vi.fn>;
const flush = () => new Promise((r) => setTimeout(r, 0));

function mount() {
  const view = createDashboardView({ portPath: "/dev/ttyUSB0", config: {} as DeviceConfig });
  document.body.appendChild(view.el);
  return view;
}

describe("dashboard firmware version", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockedFw.mockReset();
    appState.firmwareVersion = undefined;
  });

  it("shows the version reported by the device", async () => {
    mockedFw.mockResolvedValue("1.5.0-beta");
    const view = mount();
    await flush();
    expect(view.el.textContent).toContain("1.5.0-beta");
    view.unmount();
  });

  it("shows older-than when the device does not know FW_VER", async () => {
    mockedFw.mockResolvedValue(null);
    const view = mount();
    await flush();
    expect(view.el.textContent).toContain("older than 1.5.0-beta");
    view.unmount();
  });

  it("queries once per connection and retries after a failed query", async () => {
    mockedFw.mockRejectedValueOnce(new Error("timeout")).mockResolvedValue("1.5.0-beta");
    mount().unmount();
    await flush();
    expect(appState.firmwareVersion).toBeUndefined();
    mount().unmount();
    await flush();
    expect(appState.firmwareVersion).toBe("1.5.0-beta");
    mount().unmount();
    await flush();
    expect(mockedFw).toHaveBeenCalledTimes(2);
    appState.disconnect();
    expect(appState.firmwareVersion).toBeUndefined();
  });

  it("resumePolling retries the version read when the first one failed", async () => {
    mockedFw.mockRejectedValueOnce(new Error("timeout")).mockResolvedValue("1.5.0-beta");
    const view = mount();
    await flush();
    expect(view.el.textContent).not.toContain("1.5.0-beta");
    view.resumePolling();
    await flush();
    expect(view.el.textContent).toContain("1.5.0-beta");
    view.unmount();
  });

  it("formatFirmware shows a dash until queried", () => {
    expect(formatFirmware(undefined)).toBe("—");
  });
});

function fullConfig(): DeviceConfig {
  return {
    cell_apn: "internet",
    wifi_ssid: "",
    wifi_password: "",
    server_host: "old.example",
    server_port: 5055,
    server_protocol: "udp",
    server_path: "",
    gnss_mode: "standalone",
    storage: "none",
    enable_obd: true,
    enable_mems: true,
    enable_wifi: false,
    enable_ble: false,
    enable_httpd: false,
    sim_pin: "",
    apn_username: "",
    apn_password: "",
    wifi_ap_ssid: "",
    wifi_ap_password: "",
    motion_threshold: 0.4,
    jumpstart_voltage: 14500,
    ignition_from_rpm: false,
    tow_speed: 10,
    tow_delay: 5,
    report_dtcs: true,
    cooling_down_temp: 80,
    gnss_always_on: false,
    gnss_reset_timeout: 0,
    max_obd_errors: 5,
    server_sync_interval: 30,
    ping_back_interval: 0,
    low_battery_alarm_voltage: 12000,
    low_battery_cutoff_voltage: 11800,
    board_has_psram: false,
  };
}

function tab(view: DashboardView, id: string): void {
  (view.el.querySelector(`#tab-${id}`) as HTMLButtonElement).click();
}

function edit(view: DashboardView, name: string, value: string): void {
  const input = view.el.querySelector(`fm-field[name="${name}"] input`) as HTMLInputElement;
  input.value = value;
  input.dispatchEvent(new Event("change"));
}

async function apply(view: DashboardView): Promise<void> {
  view.el.querySelector("#cfg-form")?.dispatchEvent(new Event("submit", { cancelable: true }));
  await flush();
  await flush();
}

describe("dashboard config tabs", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockedSet.mockReset();
    mockedSet.mockResolvedValue(undefined);
    mockedGet.mockReset();
    mockedImport.mockReset();
  });

  it("Apply on Server, then on Network, keeps Server change", async () => {
    const view = createDashboardView({ portPath: "/dev/ttyUSB0", config: fullConfig() });
    document.body.appendChild(view.el);
    tab(view, "network");
    tab(view, "server");
    edit(view, "server_host", "new.example");
    await apply(view);
    tab(view, "network");
    edit(view, "cell_apn", "apn2");
    await apply(view);
    expect(mockedSet).toHaveBeenCalledTimes(2);
    const sent = mockedSet.mock.calls[1][1] as DeviceConfig;
    expect(sent.server_host).toBe("new.example");
    expect(sent.cell_apn).toBe("apn2");
    view.unmount();
  });

  it("after an import, the next Apply sends the imported config, not the pre-import one", async () => {
    const imported = { ...fullConfig(), server_host: "imported.example", cell_apn: "imported-apn" };
    mockedImport.mockResolvedValue("success");
    mockedGet.mockResolvedValue(imported);
    const onConfigChanged = vi.fn();
    const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
    const view = createDashboardView({ portPath: "/dev/ttyUSB0", config: fullConfig(), onConfigChanged });
    document.body.appendChild(view.el);
    tab(view, "network");
    tab(view, "backup");
    await flush();
    const input = view.el.querySelector("#import-file") as HTMLInputElement;
    const file = new File(["{}"], "backup.json", { type: "application/json" });
    Object.defineProperty(input, "files", { value: [file], configurable: true });
    input.dispatchEvent(new Event("change"));
    await flush();
    await flush();
    expect(onConfigChanged).toHaveBeenCalledWith(imported);
    tab(view, "network");
    await apply(view);
    expect(mockedSet.mock.calls[0][1]).toEqual(imported);
    confirmSpy.mockRestore();
    view.unmount();
  });
});

describe("dashboard unsaved edits", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockedSet.mockReset();
    mockedSet.mockResolvedValue(undefined);
  });

  it("unsaved edits on one tab are not written by Apply on another", async () => {
    const view = createDashboardView({ portPath: "/dev/ttyUSB0", config: fullConfig() });
    document.body.appendChild(view.el);
    tab(view, "server");
    edit(view, "server_host", "applied.example");
    await apply(view);
    edit(view, "server_host", "unsaved.example");
    tab(view, "network");
    edit(view, "cell_apn", "apn2");
    await apply(view);
    const sent = mockedSet.mock.calls[1][1] as DeviceConfig;
    expect(sent.server_host).toBe("applied.example");
    expect(sent.cell_apn).toBe("apn2");
    view.unmount();
  });
});

describe("dashboard Apply during import re-read", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockedSet.mockReset();
    mockedSet.mockResolvedValue(undefined);
    mockedGet.mockReset();
    mockedImport.mockReset();
    mockedImport.mockResolvedValue("success");
    vi.spyOn(window, "confirm").mockReturnValue(true);
  });

  async function startImport(view: DashboardView): Promise<void> {
    tab(view, "backup");
    await flush();
    const input = view.el.querySelector("#import-file") as HTMLInputElement;
    const file = new File(["{}"], "backup.json", { type: "application/json" });
    Object.defineProperty(input, "files", { value: [file], configurable: true });
    input.dispatchEvent(new Event("change"));
    await flush();
    await flush();
  }

  async function applyNetwork(view: DashboardView): Promise<string> {
    tab(view, "network");
    await apply(view);
    return view.el.querySelector(".form-status")?.textContent ?? "";
  }

  it("blocks Apply while the re-read is pending, allows it after success", async () => {
    let resolveGet!: (c: DeviceConfig) => void;
    mockedGet.mockReturnValue(new Promise<DeviceConfig>((r) => (resolveGet = r)));
    const view = createDashboardView({ portPath: "/dev/ttyUSB0", config: fullConfig() });
    document.body.appendChild(view.el);
    await startImport(view);
    expect(await applyNetwork(view)).toContain("re-read");
    expect(mockedSet).not.toHaveBeenCalled();
    resolveGet({ ...fullConfig(), cell_apn: "imported-apn" });
    await flush();
    await flush();
    await applyNetwork(view);
    expect(mockedSet).toHaveBeenCalledTimes(1);
    view.unmount();
  });

  it("stays blocked after the re-read fails", async () => {
    mockedGet.mockRejectedValue(new Error("timeout"));
    const view = createDashboardView({ portPath: "/dev/ttyUSB0", config: fullConfig() });
    document.body.appendChild(view.el);
    await startImport(view);
    expect(await applyNetwork(view)).toContain("re-read");
    expect(mockedSet).not.toHaveBeenCalled();
    view.unmount();
  });
});

describe("dashboard live gauges", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("shows RSSI 0 (no reading) as no signal, not a full bar", async () => {
    mockedLive.mockResolvedValueOnce({
      battery_v: 12.4, rssi: 0, vin: "", lat: 0, lng: 0, alt: 0, sat: 0, spd: 0, crs: 0,
      uptime_ms: 1000, net_op: "", net_ip: "",
    });
    const view = mount();
    await flush();
    expect(mockedLive).toHaveBeenCalled();
    expect(view.el.querySelector('fm-gauge[label="RSSI"]')?.getAttribute("value")).toBe("-120");
    view.unmount();
  });
});

import { describe, it, expect, beforeEach, vi } from "vitest";
import "../components/form-field";

vi.mock("../lib/tauri", () => ({
  setConfig: vi.fn(),
}));

import { createServerView } from "./server";
import { setConfig } from "../lib/tauri";
import type { DeviceConfig } from "../lib/tauri";

const mockedSetConfig = setConfig as ReturnType<typeof vi.fn>;

function sampleConfig(): DeviceConfig {
  return {
    cell_apn: "internet",
    wifi_ssid: "ssid",
    wifi_password: "password123",
    server_host: "h",
    server_port: 8080,
    server_protocol: "udp",
    server_path: "/api",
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
    wifi_ap_ssid: "Freematics",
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
    ping_back_interval: 300,
    low_battery_alarm_voltage: 12000,
    low_battery_cutoff_voltage: 11800,
    board_has_psram: false,
  };
}

function emitFieldChange(root: HTMLElement, name: string, value: string): void {
  root
    .querySelector(`fm-field[name="${name}"]`)
    ?.dispatchEvent(new CustomEvent("change", { detail: { name, value }, bubbles: true }));
}

async function submit(view: { el: HTMLElement }): Promise<void> {
  const form = view.el.querySelector("#cfg-form") as HTMLFormElement;
  form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  await new Promise((r) => setTimeout(r, 0));
  await new Promise((r) => setTimeout(r, 0));
}

describe("server view low-battery validation", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockedSetConfig.mockReset();
    mockedSetConfig.mockResolvedValue(undefined);
  });

  it("places the low-battery fields after the parked heartbeat interval", () => {
    const view = createServerView("/dev/ttyUSB0", sampleConfig());
    document.body.appendChild(view.el);
    const names = Array.from(view.el.querySelectorAll("fm-field")).map((f) => f.getAttribute("name"));
    const i = names.indexOf("ping_back_interval");
    expect(names.slice(i + 1, i + 3)).toEqual(["low_battery_alarm_voltage", "low_battery_cutoff_voltage"]);
  });

  it("rejects an alarm voltage at or below the cut-off voltage", async () => {
    const view = createServerView("/dev/ttyUSB0", sampleConfig());
    document.body.appendChild(view.el);
    emitFieldChange(view.el, "low_battery_alarm_voltage", "11800");
    await submit(view);
    expect(mockedSetConfig).not.toHaveBeenCalled();
    const field = view.el.querySelector('fm-field[name="low_battery_alarm_voltage"]');
    expect(field?.getAttribute("error")).toContain("above the cut-off");
  });

  it("allows alarm above cut-off, and either one set to 0", async () => {
    for (const [alarm, cut] of [["12000", "11800"], ["0", "11800"], ["11000", "0"], ["0", "0"]]) {
      mockedSetConfig.mockClear();
      document.body.innerHTML = "";
      const view = createServerView("/dev/ttyUSB0", sampleConfig());
      document.body.appendChild(view.el);
      emitFieldChange(view.el, "low_battery_alarm_voltage", alarm);
      emitFieldChange(view.el, "low_battery_cutoff_voltage", cut);
      await submit(view);
      expect(mockedSetConfig, `${alarm}/${cut}`).toHaveBeenCalledTimes(1);
    }
  });
});

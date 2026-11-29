import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("../lib/tauri", () => ({
  getLiveData: vi.fn().mockRejectedValue(new Error("no data")),
  getFirmwareVersion: vi.fn(),
}));

import { createDashboardView, formatFirmware } from "./dashboard";
import { getFirmwareVersion } from "../lib/tauri";
import { appState } from "../lib/state";
import type { DeviceConfig } from "../lib/tauri";

const mockedFw = getFirmwareVersion as ReturnType<typeof vi.fn>;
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

  it("formatFirmware shows a dash until queried", () => {
    expect(formatFirmware(undefined)).toBe("—");
  });
});

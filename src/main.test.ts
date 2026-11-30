import { describe, it, expect, vi } from "vitest";
import type { DeviceConfig } from "./lib/tauri";

describe("app version", () => {
  it("shows the package.json version in the footer", async () => {
    vi.resetModules();
    document.body.innerHTML = '<div id="app"></div>';
    await import("./main");
    expect(document.querySelector(".app-footer")?.textContent).toContain(`v${__APP_VERSION__}`);
    expect(__APP_VERSION__).toMatch(/^\d+\.\d+\.\d+/);
  });
});

describe("app root", () => {
  it("renders an h1 containing Freematics into #app", async () => {
    vi.resetModules();
    document.body.innerHTML = '<div id="app"></div>';
    await import("./main");
    const h1 = document.querySelector("h1");
    expect(h1?.textContent).toContain("Freematics");
  });
});

describe("flash wizard over the dashboard", () => {
  it("keeps unsaved tab edits when the wizard opens and is cancelled", async () => {
    vi.resetModules();
    document.body.innerHTML = '<div id="app"></div>';
    await import("./main");
    const { appState } = await import("./lib/state");
    appState.connect("/dev/ttyUSB0", { server_host: "old.example" } as DeviceConfig);
    (document.querySelector("#tab-server") as HTMLButtonElement).click();
    const host = () => document.querySelector('fm-field[name="server_host"] input') as HTMLInputElement;
    host().value = "new.example";
    host().dispatchEvent(new Event("change"));
    appState.openFlashWizard();
    expect(document.querySelector(".wizard-overlay")).not.toBeNull();
    (document.querySelector("#wizard-cancel") as HTMLButtonElement).click();
    expect(document.querySelector(".wizard-overlay")).toBeNull();
    expect(host().value).toBe("new.example");
    appState.disconnect();
  });
});

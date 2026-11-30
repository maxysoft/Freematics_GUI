import { describe, it, expect, beforeEach, vi } from "vitest";
import "../components/gauge";
import "../components/form-field";

vi.mock("../lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/tauri")>()),
  exportConfig: vi.fn(),
  importConfig: vi.fn(),
  flashFirmware: vi.fn(),
  getFirmwareInfo: vi.fn(),
  pickFirmwarePath: vi.fn(),
  pickSavePath: vi.fn(),
}));

vi.mock("../lib/events", () => ({
  listenFlashProgress: vi.fn(),
}));

import { createFlashWizardView } from "./flash-wizard";
import {
  exportConfig,
  importConfig,
  flashFirmware,
} from "../lib/tauri";
import { listenFlashProgress } from "../lib/events";

const mockedExport = exportConfig as ReturnType<typeof vi.fn>;
const mockedImport = importConfig as ReturnType<typeof vi.fn>;
const mockedFlash = flashFirmware as ReturnType<typeof vi.fn>;
const mockedListen = listenFlashProgress as ReturnType<typeof vi.fn>;
let resolveFlash: () => void;
let rejectFlash: (e: Error) => void;

function flush(): Promise<void> {
  return new Promise((r) => setTimeout(r, 0));
}

function setChecked(view: { el: HTMLElement }, checked: boolean): void {
  const box = view.el.querySelector("#ack-check") as HTMLInputElement;
  box.checked = checked;
  box.dispatchEvent(new Event("change"));
}

function clickNext(view: { el: HTMLElement }): void {
  view.el.querySelector("#wizard-next")?.dispatchEvent(new Event("click"));
}

describe("flash wizard", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockedExport.mockReset();
    mockedImport.mockReset();
    mockedFlash.mockReset();
    mockedListen.mockReset();
    mockedExport.mockResolvedValue(undefined);
    mockedImport.mockResolvedValue("success");
    // flashFirmware stays pending so the wizard remains on the flash step
    // until the test resolves or rejects it.
    mockedFlash.mockImplementation(
      () =>
        new Promise<void>((res, rej) => {
          resolveFlash = () => res();
          rejectFlash = rej;
        })
    );
    // Capture the progress callback so tests can drive it manually.
    mockedListen.mockImplementation((cb: (p: { percentage: number; stage: string }) => void) => {
      (mockedListen as unknown as { _cb: typeof cb })._cb = cb;
      return () => {};
    });
  });

  it("shows warning first", () => {
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    expect(view.el.textContent).toContain("reflash your device firmware");
    expect(view.el.querySelector("#ack-check")).not.toBeNull();
    const next = view.el.querySelector("#wizard-next") as HTMLButtonElement;
    expect(next.disabled).toBe(true);
  });

  it("disables next until checkbox checked", () => {
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    let next = view.el.querySelector("#wizard-next") as HTMLButtonElement;
    expect(next.disabled).toBe(true);
    setChecked(view, true);
    next = view.el.querySelector("#wizard-next") as HTMLButtonElement;
    expect(next.disabled).toBe(false);
    setChecked(view, false);
    next = view.el.querySelector("#wizard-next") as HTMLButtonElement;
    expect(next.disabled).toBe(true);
  });

  it("disables cancel during flash", async () => {
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // step 0 -> 1, auto backup
    await flush();
    await flush();
    await flush();
    expect(view.el.textContent).toContain("Backup complete");
    clickNext(view); // step 1 -> 2, starts flash
    await flush();
    await flush();
    expect(view.el.querySelector(".wizard-flash")).not.toBeNull();
    const cancel = view.el.querySelector("#wizard-cancel") as HTMLButtonElement;
    expect(cancel.disabled).toBe(true);
  });

  it("displays progress bar and updates on flash://progress event", async () => {
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1 backup
    await flush();
    await flush();
    await flush();
    clickNext(view); // -> step 2 flash
    await flush();
    await flush();

    expect(view.el.querySelector(".progress-bar")).not.toBeNull();
    const cb = (mockedListen as unknown as { _cb: (p: { percentage: number; stage: string }) => void })._cb;
    cb({ percentage: 50, stage: "writing" });
    const bar = view.el.querySelector(".progress-bar") as HTMLElement;
    expect(bar.style.width).toBe("50%");
    expect(view.el.textContent).toContain("writing");
  });

  it("calls exportConfig on backup step", async () => {
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      backupPath: "/tmp/bk.json",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1, auto backup
    await flush();
    await flush();
    await flush();
    expect(mockedExport).toHaveBeenCalledWith("/dev/ttyUSB0", "/tmp/bk.json");
    expect(view.el.textContent).toContain("Backup complete");
  });

  it("calls importConfig on restore step", async () => {
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      backupPath: "/tmp/bk.json",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1 backup
    await flush();
    await flush();
    await flush();
    clickNext(view); // -> step 2 flash
    await flush();
    await flush();
    resolveFlash();
    await flush();
    await flush();
    await flush();
    expect(mockedImport).toHaveBeenCalledWith("/dev/ttyUSB0", "/tmp/bk.json", true);
    expect(view.el.textContent).toContain("Restore complete");
  });

  it("closes on Done after restore", async () => {
    const onClose = vi.fn();
    const onRestored = vi.fn();
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      backupPath: "/tmp/bk.json",
      onClose,
      onRestored,
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view);
    await flush();
    await flush();
    await flush();
    clickNext(view);
    await flush();
    await flush();
    resolveFlash();
    await flush();
    await flush();
    await flush();
    const done = view.el.querySelector("#wizard-done") as HTMLButtonElement;
    expect(done.disabled).toBe(false);
    done.dispatchEvent(new Event("click"));
    expect(onRestored).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("flashes without backup when the backup fails", async () => {
    // Simulate a device with no patched firmware: the pre-flash backup fails.
    mockedExport.mockRejectedValue(new Error("no response from device"));
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      backupPath: "/tmp/bk.json",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1, auto backup (fails)
    await flush();
    await flush();
    await flush();

    // Failure path: the error is surfaced AND a "Skip backup" affordance is
    // present (it is hidden once a backup succeeds, so this proves the failure).
    expect(view.el.textContent).toContain("Backup failed");
    const skip = view.el.querySelector("#wizard-skip-backup") as HTMLButtonElement;
    expect(skip).not.toBeNull();
    skip.dispatchEvent(new Event("click")); // -> step 2 flash
    await flush();
    await flush();

    resolveFlash();
    await flush();
    await flush();
    await flush();

    // Restore is skipped (no backup), Done is enabled, importConfig never ran.
    expect(mockedImport).not.toHaveBeenCalled();
    expect(view.el.textContent).toContain("Backup was skipped");
    const done = view.el.querySelector("#wizard-done") as HTMLButtonElement;
    expect(done).not.toBeNull();
    expect(done.disabled).toBe(false);
  });

  it("hides Skip backup once the backup succeeds", async () => {
    mockedExport.mockResolvedValue(undefined);
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      backupPath: "/tmp/bk.json",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1, backup succeeds
    await flush();
    await flush();
    await flush();
    expect(view.el.textContent).toContain("Backup complete");
    // A good backup must not be discardable via Skip; only Next (-> restore).
    expect(view.el.querySelector("#wizard-skip-backup")).toBeNull();
    const next = view.el.querySelector("#wizard-next") as HTMLButtonElement;
    expect(next.disabled).toBe(false);
  });

  it("restore failure still lets the user finish (no dead-end)", async () => {
    mockedExport.mockResolvedValue(undefined);
    mockedImport.mockRejectedValue(new Error("device busy"));
    const onClose = vi.fn();
    const onRestored = vi.fn();
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      backupPath: "/tmp/bk.json",
      onClose,
      onRestored,
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1 backup (succeeds)
    await flush();
    await flush();
    await flush();
    clickNext(view); // -> step 2 flash
    await flush();
    await flush();
    resolveFlash(); // -> step 3 restore (rejects)
    await flush();
    await flush();
    await flush();
    // Restore failed: a Retry and an enabled "Finish anyway" exit must exist.
    expect(view.el.querySelector("#wizard-retry-restore")).not.toBeNull();
    const done = view.el.querySelector("#wizard-done") as HTMLButtonElement;
    expect(done).not.toBeNull();
    expect(done.disabled).toBe(false);
    done.dispatchEvent(new Event("click"));
    expect(onClose).toHaveBeenCalled();
  });

  it("progress 100% alone does not start restore before the flash finishes", async () => {
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      backupPath: "/tmp/bk.json",
      onClose: () => {},
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1 backup
    await flush();
    await flush();
    await flush();
    clickNext(view); // -> step 2 flash
    await flush();
    const cb = (mockedListen as unknown as { _cb: (p: { percentage: number; stage: string }) => void })._cb;
    cb({ percentage: 100, stage: "writing" });
    await flush();
    expect(mockedImport).not.toHaveBeenCalled();
    expect(view.el.querySelector(".wizard-flash")).not.toBeNull();
    resolveFlash();
    await flush();
    await flush();
    expect(mockedImport).toHaveBeenCalledWith("/dev/ttyUSB0", "/tmp/bk.json", true);
  });

  it("flash failure offers Retry and an enabled Cancel (no dead-end)", async () => {
    const onClose = vi.fn();
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      skipBackup: true,
      onClose,
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // skipBackup -> step 2 flash
    await flush();
    rejectFlash(new Error("port busy"));
    await flush();
    await flush();
    expect(view.el.textContent).toContain("Flash failed");
    const retry = view.el.querySelector("#wizard-retry-flash") as HTMLButtonElement;
    expect(retry).not.toBeNull();
    retry.dispatchEvent(new Event("click"));
    await flush();
    expect(mockedFlash).toHaveBeenCalledTimes(2);
    rejectFlash(new Error("port busy"));
    await flush();
    await flush();
    const cancel = view.el.querySelector("#wizard-cancel") as HTMLButtonElement;
    expect(cancel.disabled).toBe(false);
    cancel.dispatchEvent(new Event("click"));
    expect(onClose).toHaveBeenCalled();
    expect(mockedImport).not.toHaveBeenCalled();
  });

  it("cancel on step 1 closes wizard", () => {
    const onClose = vi.fn();
    const view = createFlashWizardView({
      portPath: "/dev/ttyUSB0",
      onClose,
    });
    document.body.appendChild(view.el);
    setChecked(view, true);
    clickNext(view); // -> step 1
    view.el.querySelector("#wizard-cancel")?.dispatchEvent(new Event("click"));
    expect(onClose).toHaveBeenCalled();
  });
});

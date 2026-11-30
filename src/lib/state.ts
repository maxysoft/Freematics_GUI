// Minimal observable app state store. No framework.
//
// Holds the active port, connection flag, current config snapshot and flash
// wizard state. Views subscribe via `onChange` and read the getters.

import type { DeviceConfig } from "./tauri";

export type AppView = "connect" | "dashboard";

export type StateListener = () => void;

export class AppState {
  private portPath: string | null = null;
  private connected = false;
  private config: DeviceConfig | null = null;
  private view: AppView = "connect";
  private flashWizardOpen = false;
  private backupPath: string | null = null;
  private listeners = new Set<StateListener>();

  get currentPort(): string | null {
    return this.portPath;
  }

  get isConnected(): boolean {
    return this.connected;
  }

  get currentConfig(): DeviceConfig | null {
    return this.config;
  }

  get currentView(): AppView {
    return this.view;
  }

  get isFlashWizardOpen(): boolean {
    return this.flashWizardOpen;
  }

  get currentBackupPath(): string | null {
    return this.backupPath;
  }

  onChange(listener: StateListener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  connect(portPath: string, config: DeviceConfig | null = null): void {
    this.portPath = portPath;
    this.connected = true;
    this.config = config;
    this.view = "dashboard";
    this.firmwareVersion = undefined;
    this.emit();
  }

  disconnect(): void {
    this.portPath = null;
    this.connected = false;
    this.config = null;
    this.view = "connect";
    this.firmwareVersion = undefined;
    this.emit();
  }

  /**
   * Update the config snapshot WITHOUT notifying listeners. Any emit makes
   * main.ts re-render the shell, which destroys the just-revealed "Restart
   * device now" button and status one frame after Apply. The dashboard already
   * holds the applied values, so only the stored snapshot must stay current.
   */
  setConfigQuiet(config: DeviceConfig): void {
    this.config = config;
  }

  /**
   * True while the app is restarting the device and waiting for it to boot.
   * Dashboard polling/keep-alive must pause: each serial open toggles DTR/RTS,
   * which can reset the ESP32 again mid-boot. Not emitted — polling reads it
   * on each tick.
   */
  deviceRestarting = false;

  /** Per-connection FW_VER cache: undefined = not fetched, null = firmware too old. */
  firmwareVersion: string | null | undefined = undefined;

  openFlashWizard(backupPath: string | null = null): void {
    this.flashWizardOpen = true;
    this.backupPath = backupPath;
    this.emit();
  }

  /// First-run setup: a device is present but has no patched firmware. Adopt
  /// the port (without "connecting") and open the flash wizard so it can be
  /// set up before any config read. Stays on the connect view underneath.
  beginSetup(portPath: string): void {
    this.portPath = portPath;
    this.connected = false;
    this.view = "connect";
    this.flashWizardOpen = true;
    this.backupPath = null;
    this.emit();
  }

  closeFlashWizard(): void {
    this.flashWizardOpen = false;
    this.backupPath = null;
    this.firmwareVersion = undefined;
    this.emit();
  }

  private emit(): void {
    for (const l of this.listeners) l();
  }
}

export const appState = new AppState();

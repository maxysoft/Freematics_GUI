// Server config form: server_host, server_port, server_protocol (select),
// server_path, server_sync_interval, ping_back_interval, low_battery_alarm_voltage,
// low_battery_cutoff_voltage.
// Validation: host non-empty, port 0-65535, alarm voltage above cut-off voltage.

import type { DeviceConfig, ServerProtocol } from "../lib/tauri";
import { createFormView, type FormView, type Validator } from "./form-shared";

const PROTOCOL_OPTIONS: Array<[string, string]> = [
  ["udp", "UDP"],
  ["https_get", "HTTPS GET"],
  ["https_post", "HTTPS POST"],
];

const validators: Partial<Record<keyof DeviceConfig, Validator>> = {
  server_host: (v) => {
    const s = String(v).trim();
    if (s.length === 0) return "Host required";
    return null;
  },
  server_port: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 65535) return "Port 0-65535";
    return null;
  },
  // Both stored as int16_t on the device — bound them so a large value can't
  // wrap negative (the firmware also rejects out-of-range with ERR now).
  server_sync_interval: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 32767) return "0-32767 seconds";
    return null;
  },
  ping_back_interval: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 32767) return "0-32767 seconds";
    return null;
  },
  low_battery_alarm_voltage: (v, cfg) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 30000) return "0-30000 mV";
    const cut = Number(cfg.low_battery_cutoff_voltage);
    if (n > 0 && cut > 0 && n <= cut) return "Must be above the cut-off voltage, or parked heartbeats never carry the alarm";
    return null;
  },
  low_battery_cutoff_voltage: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 30000) return "0-30000 mV";
    return null;
  },
};

export function createServerView(
  portPath: string,
  config: DeviceConfig,
  onApplied?: (cfg: DeviceConfig) => void
): FormView {
  return createFormView({
    portPath,
    config,
    title: "Server",
    validators,
    onApplied,
    fields: [
      { name: "server_host", label: "Server Host", type: "text", placeholder: "telemetry.example.com", desc: "Hostname or IP of the telemetry server the device uploads to (e.g. hub.freematics.com or your own server). Applied on the next device restart." },
      { name: "server_port", label: "Server Port", type: "number", min: 0, max: 65535, step: 1, desc: "Network port on the telemetry server. Freematics Hub uses 8081 (UDP); HTTPS typically 443. Leave 0 for the protocol default. Applied on restart." },
      {
        name: "server_protocol",
        label: "Protocol",
        type: "select",
        options: PROTOCOL_OPTIONS,
        desc: "How data is sent: UDP (lowest overhead, default) or HTTPS GET/POST (encrypted, higher overhead). Applied on the next device restart.",
      },
      { name: "server_path", label: "Server Path", type: "text", placeholder: "/api/telemetry", desc: "URL path for the HTTPS modes (e.g. /push). Ignored for UDP. Applied on restart." },
      { name: "server_sync_interval", label: "Sync Interval (s)", type: "number", min: 0, step: 1, desc: "Seconds between data uploads to the server. Lower means more frequent updates and more data usage." },
      { name: "ping_back_interval", label: "Parked heartbeat interval (s)", type: "number", min: 0, step: 1, desc: "While parked, the device wakes the modem every N seconds and sends its last known location, battery voltage, ignition, device temperature and signal strength. 0 disables. Default 300. Shorter intervals drain the car battery more." },
      { name: "low_battery_alarm_voltage", label: "Low-battery alarm (mV)", type: "number", min: 0, max: 30000, step: 100, help: "Millivolts — e.g. 12000 = 12.0 V", desc: "Sends a low-battery flag to the server (Traccar alarm lowBattery) when the battery stays below this voltage for 30 s while awake, or at any parked heartbeat. 12000 = 12.0 V. 0 disables. Applied on restart." },
      { name: "low_battery_cutoff_voltage", label: "Heartbeat cut-off (mV)", type: "number", min: 0, max: 30000, step: 100, help: "Millivolts — e.g. 11800 = 11.8 V", desc: "While parked, skips the heartbeat (the modem stays off) when the battery is below this voltage, to protect the car battery. Resumes by itself when the voltage recovers. 11800 = 11.8 V. 0 disables. Keep it below the low-battery alarm voltage. Applied on restart." },
    ],
  });
}

export function protocolLabel(p: ServerProtocol): string {
  return PROTOCOL_OPTIONS.find(([v]) => v === p)?.[1] ?? p;
}

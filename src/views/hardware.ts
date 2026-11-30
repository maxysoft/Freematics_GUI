// Hardware config form: enable_obd, enable_mems, enable_httpd, gnss_mode (select),
// storage (select), board_has_psram, motion_threshold, jumpstart_voltage,
// ignition_from_rpm, tow_speed, tow_delay, report_dtcs, cooling_down_temp, gnss_always_on, gnss_reset_timeout, max_obd_errors.

import type { DeviceConfig } from "../lib/tauri";
import { createFormView, type FormView, type Validator } from "./form-shared";

const GNSS_OPTIONS: Array<[string, string]> = [
  ["none", "Off"],
  ["standalone", "Standalone GPS"],
  ["cellular", "Assisted (Cellular)"],
];

const STORAGE_OPTIONS: Array<[string, string]> = [
  ["none", "None"],
  ["spiffs", "SPIFFS (flash)"],
  ["sd", "SD Card"],
];

// Upper bound for values the firmware stores as int16_t — anything larger
// would be rejected by the device (and used to silently wrap negative).
const I16_MAX = 32767;

const validators: Partial<Record<keyof DeviceConfig, Validator>> = {
  motion_threshold: (v) => {
    const n = Number(v);
    if (Number.isNaN(n) || n < 0) return "Must be non-negative";
    return null;
  },
  jumpstart_voltage: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 30000) return "0-30000 mV";
    return null;
  },
  tow_speed: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 250) return "0-250 km/h";
    return null;
  },
  tow_delay: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > 3600) return "0-3600 seconds";
    return null;
  },
  cooling_down_temp: (v) => {
    // Stored as a whole °C (i32 app-side, int16 on the device) — a fractional
    // value would fail serde deserialization with a cryptic error.
    const n = Number(v);
    if (!Number.isInteger(n) || n < -40 || n > 150) return "Whole °C, -40-150";
    return null;
  },
  gnss_reset_timeout: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > I16_MAX) return `0-${I16_MAX} seconds`;
    return null;
  },
  max_obd_errors: (v) => {
    const n = Number(v);
    if (!Number.isInteger(n) || n < 0 || n > I16_MAX) return `0-${I16_MAX}`;
    return null;
  },
};

export function createHardwareView(
  portPath: string,
  config: DeviceConfig,
  onApplied?: (cfg: DeviceConfig) => void,
  latest?: () => DeviceConfig,
  blocked?: () => string | null
): FormView {
  return createFormView({
    portPath,
    config,
    title: "Hardware",
    validators,
    onApplied,
    latest,
    blocked,
    fields: [
      { name: "enable_obd", label: "Enable OBD-II", type: "checkbox", desc: "Read vehicle data over the OBD-II port (RPM, speed, coolant temp, etc.). Also used as the wake-up source (jump-start voltage) when MEMS is off. Applied on the next device restart." },
      { name: "enable_mems", label: "Enable MEMS (IMU)", type: "checkbox", desc: "Use the on-board motion sensor for motion/crash detection and motion-based wake-up. Applied on restart." },
      { name: "enable_httpd", label: "Enable HTTP Server", type: "checkbox", desc: "Run a small HTTP server on the device (starts its own WiFi hotspot) for local access and log browsing. Applied on restart." },
      { name: "gnss_mode", label: "GNSS Mode", type: "select", options: GNSS_OPTIONS, desc: "GPS source: Off, Standalone (the device's own GPS chip), or Assisted via the cellular module. Applied on the next device restart." },
      { name: "storage", label: "Storage", type: "select", options: STORAGE_OPTIONS, desc: "Where data is logged locally: none, internal flash (SPIFFS), or an SD card. Applied on restart." },
      { name: "board_has_psram", label: "Board has PSRAM", type: "checkbox", readonly: true, help: "Read-only flag from device", desc: "Indicates the ESP32 module has extra PSRAM. A hardware fact — informational only." },
      { name: "motion_threshold", label: "Motion Threshold", type: "number", min: 0, step: 0.01, desc: "G-force change that counts as motion, used to decide sleep/wake. Higher values are less sensitive. Applied on restart." },
      { name: "jumpstart_voltage", label: "Jump-start Voltage (mV)", type: "number", min: 0, max: 30000, step: 100, help: "Millivolts — e.g. 14500 = 14.5 V", desc: "Battery voltage in millivolts above which the device assumes the engine just started / is charging (e.g. 14500 = 14.5 V). Applied on restart." },
      { name: "ignition_from_rpm", label: "Ignition from engine RPM", type: "checkbox", desc: "When on, ignition = engine RPM > 0 whenever the ECU answers; the jump-start voltage rule is used only when there is no RPM reading. Recommended when the car charges below the jump-start voltage. Applied on restart." },
      { name: "tow_speed", label: "Tow alarm speed (km/h)", type: "number", min: 0, max: 250, step: 1, desc: "GPS speed that counts as moving for the tow alarm. 0 = use only the accelerometer. Applied on restart." },
      { name: "tow_delay", label: "Tow alarm delay (s)", type: "number", min: 0, max: 3600, step: 1, desc: "Raises a tow alarm when the car keeps moving (GPS speed or accelerometer motion) for this many seconds while the ECU does not answer and the battery is at or below the jump-start voltage. With OBD off only the voltage counts, so set the jump-start voltage below your car's charging voltage. 0 disables. Applied on restart." },
      { name: "report_dtcs", label: "Report fault codes", type: "checkbox", desc: "Reads the engine fault codes (DTCs) once when the engine starts and once at the first engine stop while the ECU still answers, and sends them to the server (Traccar attribute dtcs). Needs OBD. Applied on restart." },
      { name: "cooling_down_temp", label: "Cool-down Temp (°C)", type: "number", min: -40, max: 150, step: 1, desc: "Device temperature in whole °C at which it pauses to cool down and avoid overheating. Applied on restart." },
      { name: "gnss_always_on", label: "GNSS Always On", type: "checkbox", desc: "Keep the GPS powered during standby for faster position fixes, at higher power cost. Applied on restart." },
      { name: "gnss_reset_timeout", label: "GNSS Reset Timeout (s)", type: "number", min: 0, step: 1, desc: "Seconds without a GPS fix before the GPS module is reset to recover. 0 keeps the firmware default. Applied on restart." },
      { name: "max_obd_errors", label: "Max OBD Errors", type: "number", min: 0, step: 1, desc: "Consecutive OBD read failures tolerated before the device re-initialises the OBD-II link. Applied on restart." },
    ],
  });
}

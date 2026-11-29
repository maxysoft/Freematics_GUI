# Patched Freematics Telelogger Firmware

> ⚠️ **Personal use / experimental.** This firmware patch is built for personal use and may be unstable. Use at your own risk.

This directory builds a **patched** version of the Freematics `firmware_v5/telelogger`
firmware that adds a serial command handler (`processSerial`) mirroring the existing
`processBLE()`, extends NVS storage to **all 34 config parameters**, adds the
`CFG_DUMP` / `CFG_LOAD` / `CFG_SAVE` / `CFG=key=val` / `REBOOT` commands, and makes
**every parameter take effect at runtime** — all features are compiled in and
selected/tuned from the stored config at boot (see
[What the config changes](#what-the-config-changes)).

Beyond the config protocol the patch also adds: a **config window** (`fcmInConfig`)
that quiets the shared UART while a config command is in flight, a **keep-awake
window** (`fcmAwake`) so a connected configurator can't drop into `standby()` — and
the standby wait loops themselves service the serial link, so a serial command
**wakes a sleeping device** — and a **live-telemetry hook** (`fcmLiveQuery`) backing
`BATT`/`RSSI`/`GPS`/`NET_*` queries without blocking modem calls.

## Approach (vendored patched sources)

The overlay carries **fully patched copies** of the five upstream files we modify;
`build.sh` clones upstream at a **pinned commit** (for the libraries and build
system), copies the overlay over it, and builds. With the amount of runtime-config
surgery involved, vendored files are the only maintainable form — the earlier
`sed`/`awk` patching approach was retired. Bumping the pinned ref means re-deriving
the vendored files against the new upstream.

1. `firmware/Dockerfile` — base `python:3.11-slim`, installs PlatformIO + git.
2. `firmware/overlay/` — our additions:
   - `configstore.h` / `configstore.cpp` — `Config` struct (29 fields, mirrors
     `src-tauri/src/protocol/types.rs` `DeviceConfig`) with `load()` / `save()` /
     `dump()` over NVS namespace `"cfg"`.
   - `serial_handler.h` / `serial_handler.cpp` — `processSerial(Config&)` command
     dispatcher (config protocol, live queries, `REBOOT`, config/keep-awake windows).

   …and the vendored patched upstream files:
   - `telelogger.ino` — runtime selection globals (`fcm*`), pointer-based
     client/logger, runtime feature gates, standby/wake restructure,
     `fcmApplyConfig()` + `fcmLiveQuery()`.
   - `teleclient.h` — base-class virtuals (`connect(bool)`, `ping`, `shutdown`,
     `cellClient()`/`wifiClient()` accessors) so UDP vs HTTPS is a runtime choice.
   - `teleclient.cpp` — `SERVER_HOST/PORT/PATH` macros → runtime variables; fixes
     the upstream HTTPS-GET branch (wrote to an undeclared buffer) and makes
     GET vs POST a runtime flag.
   - `telestore.h` — virtual `begin()` on `FileLogger` so SD/SPIFFS/none is a
     runtime choice through a base pointer.
   - `dataserver.cpp` — runtime storage branches, config-driven soft-AP
     credentials, and a started-flag so `serverProcess()` degrades to `delay()`
     when the HTTP server is off.
3. `firmware/build.sh` — clone at pinned ref → copy overlay → append build flags
   (`ENABLE_OBD/MEMS/BLE/HTTPD=1`, `STORAGE=2`, `GNSS=1`; all runtime-gated) →
   host-side `g++` unit tests → `pio run -e esp32dev`.
4. `firmware/test/` — host-side unit tests with mock NVS + mock Serial, plus
   `device_smoke.py`, an on-device protocol test (set/save/`REBOOT`/verify over
   the real serial port; see `docker-compose.device.yml` at the repo root).
5. `firmware/copy_artifact.sh` — copies the built `.bin` into `firmware/dist/` and
   refreshes `manifest.json` (SHA256, commit, date). The app bundles that `.bin`.

## Config keys (34)

`apn`, `ssid`, `wpwd`, `srv_host`, `srv_port`, `srv_proto`, `srv_path`, `gnss`,
`storage`, `obd`, `mems`, `wifi`, `ble`, `httpd`, `sim_pin`, `apn_user`, `apn_pass`,
`ap_ssid`, `ap_pwd`, `motion_thr`, `jumpstart_v`, `ign_rpm`, `cooling_t`,
`gnss_always`, `gnss_reset_t`, `max_obd_err`, `srv_sync_int`, `pingback_int`,
`lowbat_v`, `lowbat_cut`, `tow_kph`, `tow_sec`, `dtc`, `psram`.

Defaults match `DeviceConfig::default()` in `src-tauri/src/protocol/types.rs`.

## What the config changes

**Every key except `psram` takes effect at runtime**, applied once at boot by
`cfg.load()` + `fcmApplyConfig(cfg)` in `setup()`. Change → `CFG_SAVE` → `REBOOT`
(the app's *Restart device* button) and the new behavior is live:

- **Credentials:** `apn`, `apn_user`, `apn_pass`, `sim_pin`, `ssid`, `wpwd`
  (a non-empty `ssid` makes the device join WiFi).
- **Server endpoint:** `srv_host`, `srv_port` (0 = protocol default),
  `srv_proto` (selects the UDP or HTTPS client at boot; `https_get` vs
  `https_post` switches the HTTP method), `srv_path`.
- **Feature toggles:** `obd`, `mems`, `ble`, `httpd` (with `ap_ssid`/`ap_pwd`
  for its soft-AP), `gnss` (none/standalone/cellular), `gnss_always`,
  `storage` (none/spiffs/sd), `ign_rpm` (ignition from engine RPM, see
  "Traccar integration").
- **Tunables (0 = keep firmware default):** `motion_thr`, `jumpstart_v` (mV→V),
  `cooling_t`, `gnss_reset_t`, `max_obd_err`, `srv_sync_int`.
- **`pingback_int`:** seconds between parked heartbeats, default 300. 0 =
  heartbeat **disabled** (matches the app's docs).
- **Alarms (0 = off, not "keep default"):** `lowbat_v` (low-battery alarm, mV,
  default 12000), `lowbat_cut` (heartbeat cut-off, mV, default 11800),
  `tow_kph` (GPS speed that counts as moving, default 10; 0 = accelerometer
  only), `tow_sec` (tow alarm delay, s, default 5), `dtc` (report fault codes,
  default 1). See "Traccar integration".
- **Hardware fact (read-only):** `psram`.

Strings override only when non-empty and numerics only when > 0, so an unset or
corrupted store can never brick the device — it falls back to compile-time
defaults. The MEMS/OBD wake strategy in `standby()` follows the toggles
(MEMS motion-wake → OBD jump-start voltage → 5 s poll), and the standby wait
loops service the serial link so a configurator wakes a sleeping device.

## Serial protocol

All commands `\r` or `\n` terminated; all responses `\r\n` terminated.

| Command | Response |
|---|---|
| `CFG_DUMP` | all `key=value\n` lines + `OK` |
| `CFG_SAVE` | `OK` (persists to NVS) |
| `CFG_LOAD` | `OK` (reloads from NVS) |
| `CFG=key=val` | `OK` or `ERR` (unknown key / no `=`) |
| `APN?` / `SSID?` / `WPWD?` | current value |
| `APN=val` / `SSID=val` / `WPWD=val` | `OK` |
| `REBOOT` | `OK`, then the device restarts (applies saved config) |
| `BATT` `RSSI` `VIN` `LAT` `LNG` `ALT` `SAT` `SPD` `CRS` `UPTIME` `NET_OP` `NET_IP` | live value, or `N/A` when not yet available |
| unknown | `ERROR` |

Live queries read the telelogger's own globals (`batteryVoltage`, `rssi`, `gd`,
`netop`, the connection-time `ip`, …). `NET_IP` returns the **cached** IP rather than
calling the modem's blocking `getIP()`, so a down modem can't stall the serial link.

## Traccar integration (ported from soshial/Freematics `traccar_integration`)

- **Device temperature** (PID 0x82) is sent in tenths of a degree — Traccar's
  decoder divides by 10, so raw degrees displayed as one-tenth the real value.
- **Ignition flag** (PID 0x92) arrives in Traccar as attribute `io146` — map it
  with a computed attribute: `ignition = io146 == 1`. Default rule: battery
  voltage above the configured jump-start threshold. With `ign_rpm=1` the
  firmware uses engine RPM > 0 whenever the RPM reading is at most 10 s old
  (OBD link up), and the voltage rule only without one. Use it when the car
  charges below the jump-start voltage.
- **Fuel level** (PID 0x2F, lowest-frequency OBD tier) arrives as `io303`.
- **Parked heartbeat**: every `pingback_int` seconds in standby the telemetry
  task connects, pings, and sends a fresh frame: battery voltage, ignition
  (voltage rule; no RPM while parked), device temperature ×10, signal strength,
  and the last GNSS fix since boot (lat/lng/alt/satellites). It never sends GPS
  date/time, so Traccar stamps server time and battery charts stay correct.
  Without a fix since boot the frame has no location and Traccar copies the
  last stored one. The loop task refreshes battery and temperature every 30 s
  while parked: it owns the OBD UART and MEMS I2C, the telemetry task owns the
  modem only. With `srv_proto=https_get` the same values go out as an OsmAnd
  query (`battery`, `ignition`, `deviceTemp`, `rssi`, `lat`, `lon`, `altitude`,
  `sat`, no `timestamp`).
- **Parked current, not yet measured:** on boards that read the battery through
  the OBD co-processor (`devType` 12 or lower) the 30 s refresh sends `ATRV`
  after the co-processor entered low power, which may wake it. Boards above 12
  read the ADC and send no command. If parked drain rises on such a board, read
  the battery once per heartbeat and re-enter low power after the read.
- **Alarm and fault-code PIDs.** Traccar stores unknown PIDs as `io<decimal>`
  raw strings:

  | PID | Traccar attribute | Value | Sent when |
  |---|---|---|---|
  | 0x93 | `io147` | `1` | low battery |
  | 0x94 | `io148` | `1` | tow alarm active |
  | 0x95 | `io149` | codes, `;`-separated (`P0133;P0420`) | a DTC read finds 1 or more codes |

  Map them with two computed attributes:
  - `alarm` (String): `(io148 ?? null) == 1 ? "tow" : ((io147 ?? null) == 1 ? "lowBattery" : null)`
  - `dtcs` (String): `(io149 ?? null)`
- **Ignition state for tow and fault codes** ignores `ign_rpm`; the ignition
  flag `io146` keeps its own rule. A fresh RPM reading of any value (the ECU
  answers) or a battery above `jumpstart_v` means ignition on.
- **Low battery** (`lowbat_v`): working frames carry `io147=1` after the battery
  stays below the threshold for 30 s (engine cranking dips to about 10 V); it
  clears as soon as the voltage is back at or above it. Parked heartbeats carry
  it without delay (resting voltage). With `srv_proto=https_get` the heartbeat
  query gets `&io147=1`, so one Traccar expression covers both.
- **Heartbeat cut-off** (`lowbat_cut`): while parked, the first heartbeat with
  the battery below the cut-off still goes out (with `io147=1` when also below
  `lowbat_v`). Later ones are skipped and the modem stays off (log
  `[BATT] <V>V below cut-off, heartbeat skipped`) until the voltage is back at
  or above the cut-off. Keep it below `lowbat_v`.
- **Tow alarm** (working mode only):
  - Hits: an accelerometer sample over `motion_thr` (same test as the standby
    motion wake, sampled at least every 50 ms) or a GPS speed of at least
    `tow_kph`. Hits less than 10 s apart form one streak. The alarm needs the
    streak to last `tow_sec` seconds (first to latest hit), so a single spike
    or a single GPS glitch never fires. `io148=1` stays on every frame until
    10 s after the last hit or until ignition on; the log shows `[TOW]` once.
  - Engine off: no fresh RPM reading and a battery above 0 and at or below
    `jumpstart_v`. With `obd=1` the ECU must also not answer: the firmware
    re-probes it every frame while the OBD link is down, and an answer means
    ignition on. With `obd=0` only the voltage rule applies, so set
    `jumpstart_v` below the car's charging voltage.
  - The accelerometer does not keep the device awake: without GPS or OBD speed
    it still parks after the stationary timeout, and wakes on the next motion.
- **Fault codes** (`dtc=1`): at most two reads per working session (boot or
  wake): one when the OBD link first reports the engine on (RPM above 0 or
  charging voltage), one at the first RPM 0 reading after it while the ECU
  still answers. With start-stop that is engine start and the first auto-stop,
  nothing after. Cars whose ECU stops answering at key-off get no off-read.
  It never reads without a fresh RPM reading: on a dead ECU a read blocks the
  OBD link for up to 60 s. Up to 6 codes; the log shows `DTC:<n>`. The library
  decodes the reply as CAN (cars from about 2008); older protocols may report
  wrong codes.
- **`https_get` limit:** GET working frames carry only the position fields
  (`lat`, `lon`, `altitude`, `speed`, `heading`), no PIDs. Tow, fault codes and
  the working-frame low-battery flag therefore reach Traccar only over `udp` or
  `https_post`; with `https_get` only the parked-heartbeat `io147` arrives.

## Build (Docker only)

```bash
# Build the firmware image
docker compose build firmware

# Build the ESP32 firmware (clones Freematics repo, runs g++ host tests, then
# pio run -e esp32dev). Needs network on first run for the repo + pio packages.
docker compose run --rm firmware bash build.sh

# Copy the built .bin into firmware/dist/ + refresh manifest.json
docker compose run --rm firmware bash copy_artifact.sh
```

Output `.bin`: `firmware/repo/firmware_v5/telelogger/.pio/build/esp32dev/firmware.bin`,
copied to `firmware/dist/telelogger-patched.bin` (committed + bundled).

## Flashing

The desktop app flashes natively via the [`espflash`](https://crates.io/crates/espflash)
library compiled into it (no `esptool.py`/Python). The patched `.bin` from
`firmware/dist/` is embedded in the app at build time (`include_bytes!`), so flashing
works fully offline — just use **⚡ Flash Firmware** in the app.

Manual flashing (optional, if you have `esptool.py` installed) targets offset
`0x10000`:

```bash
esptool.py --port /dev/ttyUSB0 --baud 921600 write_flash 0x10000 telelogger-patched.bin
```

## Pinned Freematics ref

Pinned to commit `9b0a68d` (the tree the vendored overlay files were derived
from). Overridable via the `FREEMATICS_REF` env var, but bumping it requires
re-deriving the vendored `telelogger.ino` / `teleclient.*` / `telestore.h` /
`dataserver.cpp` against the new upstream:

```bash
docker compose run --rm -e FREEMATICS_REF=<commit-sha> firmware bash build.sh
```

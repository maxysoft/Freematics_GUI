# Changelog

## [1.3.1-beta] - 2026-11-30
App 1.3.1-beta bundles firmware 1.5.1-beta. Fixes from audit round 5.
### Fixed
- Firmware: after about 25 days of uptime the device no longer gets stuck as if the app were connected. Before, a car parked that long stopped tracking and the low-battery cut-off froze. The config and keep-awake windows now survive the `millis()` wrap, with host tests.
- Firmware: the telemetry task no longer busy-spins while the app is connected and the car is parked.
- Apply on one tab no longer reverts changes applied on another tab, and unsaved edits on a tab are never sent by another tab's Apply.
- After a backup import, every tab shows the imported values. Apply is blocked until the device config has been read back, so a quick Apply cannot undo the import.
- A clean backup import no longer shows "Import failed", and import warnings are shown again.
- Reading the device config requires a complete dump (first and last key plus `OK`). Partial replies, boot chatter, a stray `OK` or a garbled command are retried instead of loading defaults, and a reply line without newline can no longer hang the serial port.
- The app validates every setting before writing it to the device, and the cool-down temperature field accepts -40 to 150 °C, as the backend does.
- Opening and cancelling the flash wizard keeps unsaved tab edits.
- A failed flash offers Retry and Cancel. The config restore starts only after flashing succeeds.
- Form fields no longer snap back to the old value after Apply.
- RSSI 0 (no reading) shows as no signal, not a full bar.
- Flashing verifies the written image. A custom `.bin` must be an ESP32 app image that fits the 3 MB app partition.
- The pre-flash config backup (holds Wi-Fi, APN and SIM PIN secrets) now goes to a random file in an owner-only app data folder. It is deleted after a successful restore and kept, with its path in the error, if the restore fails. Exported backups are written readable only by the owner (0600), also when overwriting an existing file.
- Device detection lists every CH340/CH341 port, not only the first.
- `scripts/test.sh`, `firmware/build.sh` and CI fail when a test fails to compile or run.
### Changed
- CI: a test workflow runs vitest, `tsc`, `cargo test` and the firmware host tests on push and pull request, and gates the release. The release workflow builds the firmware once and commits it only when firmware sources changed.
- Removed dead code: legacy `esptool` flasher, unused serial helpers and commands, the `nusb` dependency, unused scripts and TypeScript helpers.

## [1.3.0-beta] - 2026-11-30
App 1.3.0-beta bundles firmware 1.5.0-beta.
### Added
- The app version is shown in the footer of every view.
- The Live Data tab shows the firmware version reported by the device (`FW_VER` serial command). Firmware older than 1.5.0-beta shows "older than 1.5.0-beta".
- Firmware: `FW_VER` serial command and a `FW:<version>` boot log line. The version comes from `firmware/dist/manifest.json` at build time.
- Firmware: with `https_get`, working frames now carry their PIDs as query parameters, so tow (`io148`), fault codes (`io149`) and the awake low-battery flag (`io147`) reach Traccar in that mode too. PIDs that Traccar names over UDP use the same names and scaling (`battery`, `rpm`, `obdSpeed`, `engineLoad`, `coolantTemp`, `throttle`, `rssi`, `deviceTemp`, `acceleration`, `sat`, `hdop`); others are sent as `io<decimal PID>`. Alarm and fault-code parameters go first; if the URL is full, lower-priority parameters are dropped and the device logs `[HTTP] params dropped`.
- CI: `checks.yml` runs the version check and an osv-scanner lockfile scan on push, pull request and weekly.
### Changed
- Firmware: fault codes are read with one request and a new parser. It handles multi-frame replies, codes split across frames and several ECUs answering (for example an automatic gearbox), and removes duplicates. Replies it cannot attribute safely (two ECUs both sending multi-frame replies, non-CAN replies) give fewer or no codes instead of wrong ones. A read now blocks at most about 10 s (plus 10 s while the adapter searches for the protocol) instead of up to 60 s. Decoding stays CAN only, which covers Peugeot and other EU cars from 2016.
- Firmware: the periodic re-login when Traccar sends no sync reply now logs `[NET] Keepalive` instead of `[NET] Poor connection`, and counts a network timeout only when the re-login fails.
- Firmware: devices updated from older firmware that stored `pingback_int=0` get the 300 s parked heartbeat once. A 0 set later in the app stays.
- CI: all GitHub Actions are pinned by commit SHA, base images by digest, and Rust (1.100.1), Node (22.23.5) and the Tauri CLI (2.11.5) by exact version. Workflows default to read-only tokens; only the release and firmware-commit jobs can write.
- Dependencies with security fixes: tokio 1.54.1, url 2.5.9, rustix 1.1.6, cookie 0.18.3; dev tooling vite 6.4.6, postcss 8.5.34, nanoid 3.3.20, source-map-js 1.3.0. Advisories without a compatible fix (vitest 3 dev tooling, tauri-pinned glib/quick-xml, unmaintained notices) are listed with reasons in `osv-scanner.toml` until 2027-03-01.
- CI: the firmware is built from the pinned upstream commit, not upstream `master`. The firmware workflow commits rebuilt binaries only on the `release` branch.
### Fixed
- The release workflow can create the GitHub Release again (its job had no checkout and failed reading `package.json`).
- Four TypeScript type errors (`npx tsc --noEmit` is clean).

## [1.2.0-beta] - 2026-11-29

App 1.2.0-beta bundles firmware 1.4.0-beta.

### Added
- **Low-battery alarm** (Server view, `lowbat_v`, default 12000 mV = 12.0 V, 0 = off). The firmware sends PID 0x93 = 1 (Traccar `io147`) on parked heartbeats while the battery is below the threshold, and on frames while awake once the battery has stayed below it for 30 s, so engine cranking dips don't count. A Traccar computed attribute turns it into alarm `lowBattery`.
- **Heartbeat cut-off** (Server view, `lowbat_cut`, default 11800 mV = 11.8 V, 0 = off). While parked, the first heartbeat below the cut-off still goes out (with the low-battery flag); after that the device skips heartbeats and keeps the modem off until the voltage recovers. The app and backup import refuse an alarm voltage at or below the cut-off.
- **Tow alarm** (Hardware view, `tow_kph` default 10 km/h, `tow_sec` default 5 s, `tow_sec` 0 = off). Hits are accelerometer samples above the motion threshold (sampled every 50 ms while awake) and GPS speeds at or above `tow_kph`. Hits less than 10 s apart form one streak; the alarm fires when a streak spans at least `tow_sec`, so a single bump or GPS glitch never fires it. It needs the ECU not answering (checked every frame) and the battery at or below the jump-start voltage. The firmware then sends PID 0x94 = 1 (Traccar `io148`, alarm `tow`).
- **Fault codes** (Hardware view, `dtc`, on by default). The firmware reads the engine fault codes once when the engine starts and once at the first engine stop while the ECU still answers, at most once each per wake, and sends them as PID 0x95 (Traccar `io149`, for example `P0133;P0420`), mapped to `dtcs`. Cars whose ECU stops answering at key-off get only the start read. Decoding assumes CAN (cars from about 2008).
- `scripts/test.sh` runs the Docker test and build commands under one lock, so only one toolchain build runs at a time.

### Changed
- Devices updated from older firmware get the new defaults too: low-battery alarm 12.0 V, cut-off 11.8 V, tow alarm on, fault codes on. Set them to 0 / off in the app if you don't want them.
- Firmware: the DTC read at OBD connect, which only printed a count, is replaced by the engine-on read.
- With `https_get`, working frames carry no PIDs (unchanged), so only the heartbeat low-battery flag (`io147=1`) reaches Traccar.

### Fixed
- The app refuses a setting value that contains a line break instead of writing it to the device. A crafted backup file could otherwise send extra serial commands.

## [1.1.0-beta] - 2026-11-29

App 1.1.0-beta bundles firmware 1.3.0-beta.

### Added
- Hardware setting **Ignition from engine RPM** (`ign_rpm`, off by default). When on, the firmware reports ignition (PID 0x92, Traccar `io146`) as engine RPM > 0 whenever the ECU answered in the last 10 s. Without an RPM reading it falls back to the jump-start voltage rule. Use it when the car charges below the jump-start voltage.
- `scripts/check-version.sh` fails when `package.json`, `package-lock.json`, `Cargo.toml`, `Cargo.lock`, `tauri.conf.json` and the newest CHANGELOG heading disagree. The release workflow runs it before the build.

### Changed
- Firmware: the parked ping-back is now a fresh heartbeat. While parked, the device wakes the modem every `pingback_int` seconds, pings, and sends a new frame with battery voltage, ignition (voltage rule), device temperature, signal strength and the last GNSS fix since boot. The frame has no GPS date/time, so Traccar stamps server time. The device no longer re-sends a copy of the last driving frame with stale values.
- Firmware: while parked, the loop task refreshes battery voltage and device temperature at most every 30 s.
- The heartbeat interval defaults to 300 s (was 0 = off) in the firmware config store and in the app. 0 still disables it. The Server field is now called **Parked heartbeat interval (s)**.
- When the device rejects a setting, the error names the key and says the device firmware may be older than the app. Flash the bundled firmware, then apply again.

## [1.0.1-beta] - 2026-11-29

App 1.0.1-beta bundles firmware 1.2.1-beta.

### Fixed
- Firmware: the UDP client no longer leaves the cellular modem stuck when DNS is slow or failing. Upstream waited only 10 s for `AT+CDNSGIP`, but the SIM7600 answers only after its own lookup ends (about 52 s on failure). Every later AT command timed out, so login always failed and the modem was power-cycled. The client now waits for the DNS result, keeps the last resolved address if a lookup fails, and skips DNS when the server host is an IP address.
- Firmware build: pinned the ESP32 platform to `espressif32@6.12.0`. Upstream leaves it unpinned, and `espressif32` 8.x (Arduino-ESP32 3.x) no longer compiles the Freematics libraries.

### Changed
- App, Tauri and Cargo versions aligned to 1.0.1-beta (Cargo was 0.1.0).

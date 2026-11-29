# Changelog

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

# Changelog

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

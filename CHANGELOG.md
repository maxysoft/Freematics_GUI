# Changelog

## [1.0.1-beta] - 2026-11-29

App 1.0.1-beta bundles firmware 1.2.1-beta.

### Fixed
- Firmware: the UDP client no longer leaves the cellular modem stuck when DNS is slow or failing. Upstream waited only 10 s for `AT+CDNSGIP`, but the SIM7600 answers only after its own lookup ends (about 52 s on failure). Every later AT command timed out, so login always failed and the modem was power-cycled. The client now waits for the DNS result, keeps the last resolved address if a lookup fails, and skips DNS when the server host is an IP address.
- Firmware build: pinned the ESP32 platform to `espressif32@6.12.0`. Upstream leaves it unpinned, and `espressif32` 8.x (Arduino-ESP32 3.x) no longer compiles the Freematics libraries.

### Changed
- App, Tauri and Cargo versions aligned to 1.0.1-beta (Cargo was 0.1.0).

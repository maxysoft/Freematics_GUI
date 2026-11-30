# Host-side tests

Plain `g++ -std=c++17` builds against the mocks below — no ESP32 hardware, no PlatformIO.

## What they test

- `configstore_test.cpp` — `Config::load()` returns defaults on empty NVS,
  `save()` → `load()` round-trips all 34 fields, `dump()` produces all 34
  `key=value` lines, `set()`/`get()` round-trip.
- `fcm_alarms_test.cpp` — `overlay/fcm_alarms.h`: DTC text, low-battery 30 s
  debounce, tow timer, DTC read on engine transitions, motion formula.
- `serial_handler_test.cpp` — `processSerial()` dispatch: `CFG_DUMP`, `CFG_SAVE`,
  `CFG_LOAD`, `CFG=key=val`, `APN?`/`APN=`, `SSID?`/`SSID=`, `WPWD?`/`WPWD=`,
  live-data queries (`N/A`), unknown (`ERROR`), empty line (no response),
  config/keep-awake window timing across the `millis()` wrap.

## Mocks

- `mock_nvs.h` — backs `nvs_open`/`nvs_get_str`/`nvs_set_str`/`nvs_get_u8`/
  `nvs_set_u8`/`nvs_get_i16`/`nvs_set_i16` with `std::unordered_map`.
- `mock_serial.h` — `MockSerial` buffers input/output.
- `Arduino.h` — `String` shim plus `millis()`, driven by `fcmMockMillis`.

## Run

```bash
scripts/test.sh fw
```

Runs each `*_test.cpp` in the `firmware` container; compile and run are separate steps, so a failed compile fails the run. `firmware/build.sh` runs the same tests before the PlatformIO build.

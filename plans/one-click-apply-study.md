# Study: one-click apply flow (2026-11-08)

Goal: open the app, connect the dongle, change any setting, press Apply. The app decides what the change needs (live, restart, reflash, recompile), asks once, and does it. No manual steps.

Sources: `.audit/2026-11-08/study-firmware.md`, `.audit/2026-11-08/study-app.md` (static reading, no hardware). Severities rated by Jev; the two low-confidence calls were settled by Astra.

## Conclusions

1. **Recompile is never needed.** No setting the app exposes is compile-time. In-app compilation (Docker + PlatformIO + ~1 GB toolchain) is not viable for a portable app and is not planned. The two compile-time options users may want (upload interval, standby timeout) become runtime settings in a one-time firmware change that ships as the embedded binary.
2. **Every setting needs a restart.** The firmware applies the whole config once in `setup()` (`fcmApplyConfig`, `telelogger.ino:1687`). There is no "live" class today, so Apply = save + one confirmation + restart. Making keys live is not worth the firmware risk.
3. **Reflash is detectable only after a firmware change.** The firmware has no version query. Add a `fw_version=X` line to the `CFG_DUMP` reply. The app already sends `CFG_DUMP` on connect, so a missing line means "outdated firmware, offer update".
4. **Flashing already works without Python.** The binary is embedded in the app and written with native espflash to the app partition only, so saved settings survive.
5. **Most "settings that don't work" are app bugs**, not the protocol. See the next section.

## Why some settings don't work

| ID | Where | Effect | Severity |
|---|---|---|---|
| A1 | `src/views/dashboard.ts:104-126` | Each tab keeps the config it loaded when first opened. Apply on one tab resends its stale copy of all 28 keys and silently reverts changes applied from another tab. | HIGH |
| A2 | `src/views/dashboard.ts:128-131` | After a backup import, forms keep old values; the next Apply undoes the import. `refreshConfig` is never called. | HIGH |
| A3 | `src/views/form-shared.ts:160`, `src/components/form-field.ts:65,161` | Apply sets `error` on every field, which re-renders it from the original `value` attribute. Edits look reverted on screen. | MEDIUM |
| A4 | `.github/workflows/release.yml:23`, `build-firmware.yml:34` | CI passes `FREEMATICS_REF=master`, overriding the validated pin `9b0a68d`. Releases can ship untested firmware. | HIGH |
| F1 | `telelogger.ino:67,1733` | Blank AP password gives the soft-AP the well-known password `PASSWORD`, not an open AP as the UI says. | CRITICAL |
| F2 | `telelogger.ino:1142` | `srv_sync_int` is only a reconnect watchdog, not the upload interval the UI describes. Real interval is compile-time. | HIGH |
| F3 | `telelogger.ino:67,139` | Wi-Fi and AP passwords are cut to 31 chars; the app allows 63. Long passwords fail with no error. | HIGH |
| F4 | `telelogger.ino:1683-1733`, `1313-1322` | Clearing APN/SSID/password does not clear them: firmware falls back to legacy stock-firmware NVS values. | HIGH |
| F5 | `telelogger.ino:1228`, `1663-1669` | Connecting the app to a sleeping device leaves `STATE_STANDBY` set after `initialize()`: logging resumes, uploads stay parked, and a buffer is shared across tasks. | HIGH |
| F6 | `serial_handler.cpp:83-87` | `CFG_DUMP` shows RAM values, not the running config, until restart. | MEDIUM |

Smaller items: no max-length validators for apn/srv_host/srv_path/sim_pin/apn_user/apn_pass (firmware truncates silently); `CFG_SAVE` always replies `OK`; ping-back defaults to off (stock: 900 s); jump-start default 14.5 V doubles as the ignition flag threshold; cellular GNSS stops when Wi-Fi connects; `psram` is shown as a device flag but is only the stored value; MEMS motion is ignored while driving (upstream `#if 0`, `telelogger.ino:489`).

## Target flow

1. **Connect.** Auto-detect the CH340 dongle. If nothing is found, show a manual port picker and, depending on the OS, a driver hint (Windows CH340) or a permission hint (Linux `dialout`/`uucp`).
2. **Version check.** Read `fw_version` from `CFG_DUMP`. Missing or older than the embedded binary: banner "Firmware update available (settings are kept)". One click runs backup, flash, restart, reconnect and verify.
3. **Edit.** One shared config store for all tabs. Changed fields are marked, and the Apply bar shows "N changes".
4. **Apply.** One dialog lists the changes: "Apply N changes? The device restarts (about 10 s)." Then:
   - send only the changed keys;
   - `CFG_SAVE`;
   - `CFG_DUMP` read-back to verify;
   - `REBOOT`;
   - wait for the device;
   - re-read and refresh every tab;
   - show "Settings active".
5. **Errors.** Show the field label, not the raw key. Nothing is saved when any key fails. Offer a Retry button.

## Implementation plan

**Phase A: app only. Needs no dongle; unit tests in Docker.**
- One shared config store; `refresh` on every form after apply, import and reboot (A1, A2).
- Keep each field's `value` attribute in sync on change (A3).
- Diff-only apply, read-back verify, combined apply-and-restart dialog, field labels in errors.
- Length validators matching firmware limits (31/63/15 chars) until the firmware buffers grow.
- Manual port picker (the backend `list_ports` already exists), driver and permission hints, a connect error that doesn't offer flashing for every failure.
- Fix the CI firmware pin and the `main`/`master` trigger (A4).
- Fix the `srv_sync_int` label and description (F2, text only).

**Phase B: firmware. Needs a Docker rebuild plus on-device validation.**
- `fw_version` line in `CFG_DUMP`, injected by `build.sh` from the same source as `manifest.json`.
- Fix the blank AP password (F1), 64-byte password buffers (F3), empty value clears the stored credential (F4), standby return (F5), `CFG_SAVE` error reply.
- Optional: runtime keys for upload interval and standby timeout.
- App side: compare versions, run the update flow from the banner, and check that the device's partition table fits the binary before flashing.

**Phase C: hardware validation.** Run `firmware/test/device_smoke.py` plus a manual pass of the target flow on a real ONE+.

## Repo gaps (found once)

- No `CHANGELOG.md`. `src-tauri/Cargo.toml` says `0.1.0` while `package.json`/`tauri.conf.json` say `1.0.0-beta`; tags go to `v1.0.0-beta.15`. No `scripts/check-version.sh`. The app version is not shown in the UI.
- `firmware/dist/manifest.json` `built_from_commit` records the upstream pin, not our overlay commit.

## Decisions (owner, 2026-11-08)

- **AP password:** a blank password is not allowed. The app blocks Apply while the soft-AP/HTTP server is enabled and the password has fewer than 8 characters. The firmware no longer falls back to `PASSWORD` (Phase B).
- **New settings:** add runtime keys for the upload interval and the standby timeout (Phase B). Phase A only relabels `srv_sync_int`.
- **Defaults:** go back to stock values: ping-back 900 s, jump-start 14.0 V. Applies to fresh devices; saved values are kept.
- **Order:** Phase A first, in a new session. Phase B is built when the dongle is available for validation.

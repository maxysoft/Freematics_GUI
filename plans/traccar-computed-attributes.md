# Traccar: map Freematics custom PIDs with computed attributes

Planned 2026-11-29. Step 2 (rehearsal) done 2026-11-30: expressions proven unchanged. Steps 1, 3-5 open.

## Decision

- **No Traccar fork, no Traccar code.** User decision 2026-11-29. Rejected options: upstream PR to traccar/traccar, interim patched Docker image, permanent fork.
- **Why it works:** stock Traccar 6.18.0 `FreematicsProtocolDecoder` stores every PID it doesn't know as attribute `io<PID in decimal>`, value = raw string (`default -> position.set(Position.PREFIX_IO + key, value)`). Nothing is dropped. Computed attributes rename and type them.
- **Accepted cost:** the device re-logs in once per `srv_sync_int`. Firmware refreshes `lastSyncTime` only on an inbound packet containing `EV=` (`firmware/overlay/teleclient.cpp:522-532`). Freematics' own server answers data packets with `<id>#EV=3,RX=n,TX=n` at most every 30 s (`firmware/repo/server/teleserver/udpserver.c:246-258`); Traccar answers only `EV=` messages. Fixing that needs Traccar code, so it stays as is (one small extra packet per interval, Traccar accepts every login).
- **Reference checkout** `/home/maxysoft/Work/MaxyNetwork/traccar` (`server` + `web`, tag `v6.18.0`, clean): read-only reference. No edits there.

## What Traccar receives today (firmware 1.2.1-beta)

Key = PID in hex as sent; Traccar parses it as hex, unknown keys get the decimal number.

| PID | Source in `firmware/overlay/telelogger.ino` | Frequency | Traccar attribute today |
|---|---|---|---|
| 0x92 | ignition flag, `batteryVoltage > fcmJumpstartV` (line 768) | every frame with a battery voltage | `io146` = `"0"`/`"1"` |
| 0x12F | OBD fuel level, % | tier 3 (rare) | `io303` |
| 0x10F | OBD intake air temp, °C | tier 3 | `io271` |
| 0x10A | OBD fuel pressure, kPa | tier 2 | `io266` |
| 0x10E | OBD timing advance, ° | tier 2 | `io270` |
| 0x10C, 0x10D, 0x111, 0x104, 0x105 | OBD rpm, speed, throttle, load, coolant | tier 1/3 | native: `rpm`, `obdSpeed`, `throttle`, `engineLoad`, `coolantTemp` |
| 0x24 | battery voltage ×100 | every frame | native `battery` (V) |
| 0x81, 0x82, 0x20 | signal, device temp ×10, accelerometer | every frame | native `rssi`, `deviceTemp`, `acceleration` |
| 0x93 | low-battery flag `1` (fw 1.4.0-beta, `lowbat_v`) | heartbeats below threshold; awake frames after 30 s below | `io147` |
| 0x94 | tow flag `1` (fw 1.4.0-beta, `tow_kph`/`tow_sec`) | while moving with engine off past the delay | `io148` |
| 0x95 | DTC codes `P0133;P0420` (fw 1.4.0-beta, `dtc`) | engine on + engine off, only when ≥1 code | `io149` |

OBD values arrive already in physical units (Freematics OBD library converts them).

## Target computed attributes

| Attribute | Type | Expression |
|---|---|---|
| `ignition` | boolean | see "Ignition decision" |
| `fuelLevel` | number | `(io303 ?? null) == null ? null : io303 * 1` |
| `intakeTemp` | number | `(io271 ?? null) == null ? null : io271 * 1` |
| `fuelPressure` | number | `(io266 ?? null) == null ? null : io266 * 1` |
| `timingAdvance` | number | `(io270 ?? null) == null ? null : io270 * 1` |
| `alarm` | string | `(io148 ?? null) == 1 ? "tow" : ((io147 ?? null) == 1 ? "lowBattery" : null)` |
| `dtcs` | string | `(io149 ?? null)` |

Thresholds live on the device (app settings), so the Traccar expressions stay fixed. HTTPS GET heartbeats send the flag as query parameter `io147=1`, so the same expression covers both transports. `alarm` and `dtcs` stay out of `processing.copyAttributes`. Unverified: whether consecutive frames with the same alarm raise one event or one per frame (`event.ignoreDuplicateAlerts`); the rehearsal sends D twice to check.

Priority 0 (runs in the late computed-attributes stage). `ignition` and `fuelLevel` are Traccar standard keys: the web UI translates them and the ignition events, engine hours and trip reports use `ignition`.

**Why the guard:** Traccar's JEXL engine runs with `strict(true)` (`server/src/main/java/org/traccar/handler/ComputedAttributesProvider.java`). An undefined variable throws, Traccar logs `Attribute computation error` as WARN with a stack trace and skips the attribute. Tier 2/3 PIDs are missing from most frames, so unguarded expressions would flood the log. A `null` result makes Traccar remove the attribute (`ComputedAttributesHandler.java`). Raw values are strings: `* 1` turns them into numbers, `== 1` compares numerically.

**Unverified:** that `??` tolerates an undefined variable in strict mode, and that `"45" * 1` yields a Number. Step 2 proves both before anything touches production.

## Carry slow values between frames

- `CopyAttributesHandler` runs right after the late computed attributes (`server/src/main/java/org/traccar/ProcessingHandler.java:116-118`) and copies listed attributes from the last position when the new one lacks them.
- Needs `<entry key='processing.copyAttributes.enable'>true</entry>` in `traccar.xml` (config-only key, read at startup in `MainModule.java:360`, so the container must restart) plus device or group attribute `processing.copyAttributes` = `fuelLevel,intakeTemp,fuelPressure,timingAdvance`.
- `ignition` stays out of the list: copying a stale value forward would keep ignition on after the engine stops.
- Limit: a copied value has no age limit. It stays until a new reading arrives.

## Ignition decision (new session, before step 3)

- `io146` is `batteryVoltage > fcmJumpstartV`. Default `JUMPSTART_VOLTAGE 14` V (`firmware/repo/firmware_v5/telelogger/config.h:167`); app setting `jumpstart_v` overrides it. Many cars charge at 13.5-14.0 V, so `io146` can read 0 while the engine runs. The Phase B plan also keeps the stock 14.0 V default.
- Option A, `io146` only: `(io146 ?? null) == null ? null : io146 == 1`
- Option B, `rpm` first (native, tier 1, present only while the ECU answers), `io146` as fallback:
  `(rpm ?? null) != null ? rpm > 0 : ((io146 ?? null) == null ? null : io146 == 1)`
- Read the device's `jumpstart_v` first (app or `CFG_DUMP`). Recommendation: B. Decide through the standard Jev call with that fact.
- **Decided 2026-11-29: RPM-first moved into the firmware (1.3.0-beta).** With `ign_rpm=1` (app: Hardware, *Ignition from engine RPM*) `io146` = RPM > 0 while the RPM reading is at most 10 s old, else the voltage rule. Traccar therefore keeps **Option A** (`io146` only); Option B is not needed.
- Parked heartbeat frames carry `io146` by the voltage rule (no RPM while parked) and no GPS date/time: Traccar stamps server time, and without a fix since boot it copies the last stored location.

## Steps

Size: small (one ~80-line script, one doc section). Main session builds it; one Fable review of the script diff.

1. **Script `scripts/traccar_attributes.py`**, Python stdlib only, runs in the local `python:3.12-alpine` image with `-I`.
   - Env `TRACCAR_URL`, `TRACCAR_TOKEN` (Bearer API token); argument: device unique id.
   - Upserts the seven attributes, matched by `attribute` name: `GET`, then `POST` or `PUT /api/attributes/computed`.
   - Links each to the device: `POST /api/permissions` `{deviceId, attributeId}`; an existing link is not an error.
   - Sets device attribute `processing.copyAttributes` via `PUT /api/devices/{id}`, merged into the existing attributes.
   - Idempotent: a second run changes nothing. The token never goes into the repo, a log line or the command echo.
2. **Local rehearsal in Docker** (done 2026-11-30, see "Rehearsal results"), no contact with production.
   - `traccar/traccar:6.18.0` pinned by digest, container `traccar-rehearsal`. Mount a `traccar.xml` = image default + `processing.copyAttributes.enable`. Ports 8082/tcp and 5170/udp (Freematics default).
   - First user via `POST /api/users` (becomes admin), token via `POST /api/session/token`, device unique id `REHEARSAL1`.
   - Send UDP frames from `python:3.12-alpine` with `--network container:traccar-rehearsal`. Traccar doesn't verify data-frame checksums, so `*00` works:
     - A, full: `REHEARSAL1#0:1000,A:45.0,B:9.0,24:1380,92:1,10C:850,12F:45,10F:30,10A:300,10E:12*00`
     - B, tier 1 only: `REHEARSAL1#0:2000,24:1250,92:0,10C:0*00`
     - C, no OBD, no battery: `REHEARSAL1#0:3000*00`
     - D, low battery: `REHEARSAL1#0:4000,24:1150,93:1*00`
     - E, tow + low battery: `REHEARSAL1#0:5000,24:1150,93:1,94:1*00`
     - F, fault codes: `REHEARSAL1#0:6000,24:1400,95:P0133;P0420*00`
   - Run the script, send A, B, C, read `GET /api/positions?deviceId=` after each.
   - Pass when: A has `ignition` true and `fuelLevel` 45 as a number (not `"45"`); B still has `fuelLevel` 45 (copied) and the chosen ignition result; C has no `ignition`; D has `alarm` `lowBattery` and an alarm event; E has `alarm` `tow`; F has `dtcs` `P0133;P0420` and no `alarm`; `docker logs traccar-rehearsal 2>&1 | grep -c "Attribute computation error"` prints 0; a second script run creates no duplicates.
   - `??` throws on an undefined variable: try `empty(io303) ? null : io303 * 1`. Both fail: drop the guard, accept the WARN lines, note it in `.audit/AUDIT.md`.
   - Teardown: container and volume removed.
3. **Production.** Needs from the user: SSH access to the server and an API token (web UI: Settings, Preferences, Token). Confirm with the user before the restart.
   - Inspect the running container: image tag, mounted config path, port mapping (the device sends to UDP 56003).
   - Back up `traccar.xml`, add the `processing.copyAttributes.enable` entry, restart the container. The device retries over UDP, nothing is lost beyond the restart window.
   - Run the script against production for device `UCFLFEYU`.
   - Verify: the "Test expression" button in the computed attribute dialog (`web/src/settings/ComputedAttributePage.jsx:62-64`) against the device, the latest position's attributes, no `Attribute computation error` in the server log.
4. **In the car.** On the bench the OBD values read N/A, so end-to-end needs a drive: ignition switches on and off, `fuelLevel` appears and persists between frames. Optional once that works: device attribute `report.trip.useIgnition` = `true` so trip reports follow ignition.
5. **Docs and close-out.**
   - `firmware/README.md`, section "Traccar integration": replace the ignition and fuel bullets with the PID table, the script usage and the `traccar.xml` entry.
   - `.audit/AUDIT.md`: re-login open item becomes `won't fix`, reason: decision of 2026-11-29, no Traccar code.
   - No version bump: no shipped artifact changes (script and docs only).

## Skipped

- Orientation (PID 0x25, `io37`, `x;y;z` string) and external sensors: sent only when built with `ENABLE_ORIENTATION` / `LOG_EXT_SENSORS`, which `config.h` doesn't define; no Traccar use.
- Mapping `battery` to `power`.
- Hiding the raw `io*` attributes (needs Traccar code).
- Sync reply to data packets (needs Traccar code, see Decision).

## Rehearsal results 2026-11-30

Setup: `traccar/traccar:6.18.0@sha256:6fcefa27e42e9a1ecc1834776e82bfdb88e42a9ee71ab5dc29389ebfa6ea7ffc` (latest 6.x), stock `traccar.xml` (H2), compose project `fcm-traccar-rehearsal`, ports 8082, 5170/udp, 5055 on 127.0.0.1. Frames built like the firmware: login `ID#EV=1,TS=1,ID=ID*cs`, data `ID#0:ts,PIDhex:value,...*cs` (checksum = byte sum, hex). Not tested: `processing.copyAttributes` (needs a `traccar.xml` mount and restart).

All seven expressions from "Target computed attributes" work **unchanged**, including `??` and `* 1` (computed attributes created via `POST /api/attributes/computed`, priority 0, linked with `POST /api/permissions`).

| Check | Result |
|---|---|
| `??` on undefined variable in strict JEXL | pass: frame without OBD/battery gets no computed attributes, log has 0 `Attribute computation error` |
| `fuelLevel` from `io303:"45"` | pass: Integer 45, not string; `intakeTemp` 30, `fuelPressure` 300, `timingAdvance` 12 likewise |
| `ignition` | pass: `92:1` true, `92:0` false (Boolean), absent when no `92` |
| `alarm` | pass: `93:1` lowBattery, `93:1,94:1` tow (tow wins), neither none |
| `dtcs` | pass: `95:P0133;P0420` arrives as `P0133;P0420`, no alarm |
| UDP login | pass: reply `1#EV=1,RX=1,TS=1*E2` |
| `alarm` raises event | yes: event type `alarm`, attribute `alarm` = value |
| Duplicate alarms | 3 consecutive frames with `lowBattery` = 1 event (first). `tow` after `lowBattery` = new event. Config key `event.ignoreDuplicateAlerts`, default `true` (key exists in `Keys.class`; behaviour observed) |
| OsmAnd GET | pass: `io147`, `io148`, `io146`, `io303` stored as Double 1.0/45.0; `== 1` and `* 1` still work; `%3B` arrives as `;`; `alarm` tow and `dtcs` correct |
| OsmAnd heartbeat without lat/lon (`battery`, `io147=1`, `deviceTemp`) | pass: position created with last location, `alarm` lowBattery, alarm event raised |

Notes:
- A heartbeat position copies the last stored location including its `fixTime`; the event time follows `deviceTime`.
- After an alarm clears (frame without the flag) the next alarm raises a new event.
- `ignition` flips raise `ignitionOff`/`ignitionOn` events, as expected.
- Scratch compose and script: `.audit/2026-11-30/traccar/` (`docker-compose.yml`, `rehearse.py`).

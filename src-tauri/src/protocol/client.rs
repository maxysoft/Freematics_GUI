use crate::protocol::commands::{
    parse_fw_version, FwReply, CMD_CFG_DUMP, CMD_CFG_SAVE, CMD_FW_VER, RESPONSE_OK,
};
use crate::protocol::types::DeviceConfig;
use crate::usb::serial_port::SerialPortOps;
use serde::{Deserialize, Serialize};
use std::io;
use std::time::{Duration, Instant};

const READ_TIMEOUT: Duration = Duration::from_secs(2);
/// Wall-clock budget to find a definitive OK/ERR reply for one command attempt,
/// reading past any interleaved async telemetry from the shared UART. Generous
/// so we ride over a busy telemetry/cellular cycle during which the firmware
/// isn't servicing serial.
const CMD_DEADLINE: Duration = Duration::from_secs(8);
/// How many times to (re)send a command that expects OK/ERR before giving up.
/// Rides over windows where the firmware is busy in its telemetry loop and does
/// not service the serial line in time.
const CMD_ATTEMPTS: u32 = 3;
/// How many times to (re)send CFG_DUMP before giving up — rides out the
/// ESP32 reboot that the USB-serial DTR/RTS toggle triggers on port open.
const DUMP_ATTEMPTS: u32 = 3;
const DUMP_MAX_LINES: usize = 256;
const DUMP_FIRST_KEY: &str = "apn=";
const DUMP_LAST_KEY: &str = "psram=";
const MAX_LINE_BYTES: usize = 1024;
const DUMP_RETRY_DELAY: Duration = Duration::from_millis(400);

/// Mask the value of any `key=value` line (chatter may carry a secret whose key was cut).
fn redact_any(line: &str) -> String {
    let (prefix, body) = match line.strip_prefix("CFG=") {
        Some(b) if b.contains('=') => ("CFG=", b),
        _ => ("", line),
    };
    match body.split_once('=') {
        Some((key, _)) => format!("{prefix}{key}=***"),
        None => line.to_string(),
    }
}

/// Redact secret values before a serial line is written to the log.
/// `CFG=wpwd=hunter2` and `wpwd=hunter2` lose the value. Only affects logging, not the wire.
fn redact(line: &str) -> String {
    let body = line.strip_prefix("CFG=").unwrap_or(line);
    if let Some((key, _)) = body.split_once('=') {
        if matches!(
            key.trim().to_ascii_lowercase().as_str(),
            "wpwd" | "ap_pwd" | "apn_pass" | "sim_pin"
        ) {
            return format!("{}{key}=***", &line[..line.len() - body.len()]);
        }
    }
    line.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveData {
    pub battery_v: f32,
    pub rssi: i32,
    pub vin: String,
    pub lat: f64,
    pub lng: f64,
    pub alt: f32,
    pub sat: i32,
    pub spd: f32,
    pub crs: f32,
    pub uptime_ms: u64,
    pub net_op: String,
    pub net_ip: String,
}

impl Default for LiveData {
    fn default() -> Self {
        Self {
            battery_v: 0.0,
            rssi: 0,
            vin: String::new(),
            lat: 0.0,
            lng: 0.0,
            alt: 0.0,
            sat: 0,
            spd: 0.0,
            crs: 0.0,
            uptime_ms: 0,
            net_op: String::new(),
            net_ip: String::new(),
        }
    }
}

pub struct SerialClient<P: SerialPortOps> {
    port: P,
}

impl<P: SerialPortOps> SerialClient<P> {
    pub fn new(port: P) -> Self {
        Self { port }
    }

    /// Test-only accessor for the underlying port's write buffer contents.
    #[cfg(test)]
    pub fn port_ref(&self) -> &P {
        &self.port
    }

    /// Send one command and read one reply line. Logs failures at debug, not
    /// warn: used for best-effort live-data polling where a no-response (e.g.
    /// no OBD link) is expected and should not spam the log.
    pub fn send_quiet(&mut self, cmd: &str) -> io::Result<String> {
        self.port.set_timeout(READ_TIMEOUT)?;
        // Drop stale async telemetry the firmware printed before this command so
        // it can't be mistaken for our reply (e.g. "[BUF] ... samples", "3.7").
        let _ = self.port.clear_input();
        log::debug!("serial TX: {:?}", redact(cmd));
        self.port.write_all(cmd.as_bytes())?;
        // Firmware reads a full line via readStringUntil('\n'), so commands must
        // be terminated with a newline (CRLF for good measure).
        self.port.write_all(b"\r\n")?;
        self.port.flush()?;
        let resp = self.read_line();
        match &resp {
            Ok(line) => log::debug!("serial RX: {:?}", redact(line)),
            Err(e) => log::debug!("serial RX (quiet) after TX {:?}: {e}", redact(cmd)),
        }
        resp
    }

    fn read_line(&mut self) -> io::Result<String> {
        let mut out = Vec::new();
        let mut byte = [0u8; 1];
        let deadline = Instant::now() + CMD_DEADLINE;
        loop {
            if out.len() >= MAX_LINE_BYTES || Instant::now() >= deadline {
                if out.is_empty() {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "no response from device",
                    ));
                }
                break;
            }
            match self.port.read(&mut byte) {
                Ok(0) => {
                    if out.is_empty() {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "no response from device",
                        ));
                    }
                    break;
                }
                Ok(_) => {
                    if byte[0] == b'\r' || byte[0] == b'\n' {
                        if !out.is_empty() {
                            break;
                        }
                        continue;
                    }
                    out.push(byte[0]);
                }
                // A read timeout surfaces as `Ok(0)` on some platforms (Linux)
                // and as `TimedOut`/`WouldBlock` on others (Windows). Treat it
                // uniformly as end-of-data: return the partial line if any, else
                // signal "no response" so callers can retry/stop cleanly.
                Err(e)
                    if e.kind() == io::ErrorKind::TimedOut
                        || e.kind() == io::ErrorKind::WouldBlock =>
                {
                    if out.is_empty() {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "no response from device",
                        ));
                    }
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Read lines until one matches `is_match`, the device falls silent (read
    /// timeout / EOF), or `deadline` passes. Returns the matched line, or `None`
    /// if no match was found this round. Non-matching lines are the firmware's
    /// async telemetry sharing the UART — logged at debug and skipped.
    fn read_until(
        &mut self,
        deadline: Instant,
        is_match: impl Fn(&str) -> bool,
    ) -> io::Result<Option<String>> {
        // Bounds an unbounded chatter stream and, importantly, keeps a test mock
        // (whose reads return instantly) from spinning until the wall-clock
        // deadline. On real hardware each read_line blocks up to READ_TIMEOUT, so
        // the deadline is the effective bound and this cap is never approached.
        const MAX_READS: u32 = 512;
        let mut reads = 0u32;
        loop {
            if reads >= MAX_READS || Instant::now() >= deadline {
                return Ok(None);
            }
            reads += 1;
            match self.read_line() {
                Ok(line) => {
                    let t = line.trim();
                    if is_match(t) {
                        return Ok(Some(t.to_string()));
                    }
                    log::debug!("serial RX (chatter, skipped): {:?}", redact_any(t));
                }
                // A read timeout (no data this window) is NOT the end: the
                // firmware may be busy in its telemetry/cellular cycle and answer
                // shortly. Keep reading until the deadline rather than giving up
                // on the first silent gap.
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// Send a command that must be acknowledged with `OK` (or rejected with
    /// `ERR`/`ERROR`), tolerating interleaved telemetry and retrying over busy
    /// windows. An explicit `ERR` is final (no retry); silence is retried.
    fn command_expect_ok(
        &mut self,
        cmd: &str,
        rejected: impl Fn(&str) -> String,
    ) -> io::Result<()> {
        let mut last: Option<io::Error> = None;
        for attempt in 1..=CMD_ATTEMPTS {
            self.port.set_timeout(READ_TIMEOUT)?;
            let _ = self.port.clear_input();
            log::debug!(
                "serial TX (attempt {attempt}/{CMD_ATTEMPTS}): {:?}",
                redact(cmd)
            );
            self.port.write_all(cmd.as_bytes())?;
            self.port.write_all(b"\r\n")?;
            self.port.flush()?;

            let deadline = Instant::now() + CMD_DEADLINE;
            let matched = self.read_until(deadline, |t| {
                t.eq_ignore_ascii_case(RESPONSE_OK)
                    || t.eq_ignore_ascii_case("ERR")
                    || t.eq_ignore_ascii_case("ERROR")
            })?;
            match matched {
                Some(resp) if resp.eq_ignore_ascii_case(RESPONSE_OK) => return Ok(()),
                Some(resp) => {
                    // Device understood the command and rejected it — retrying
                    // the same command won't change the verdict.
                    return Err(io::Error::other(rejected(&resp)));
                }
                None => {
                    log::warn!(
                        "no OK/ERR for {:?} within {CMD_DEADLINE:?} (attempt {attempt}/{CMD_ATTEMPTS})",
                        redact(cmd)
                    );
                    last = Some(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "no response from device",
                    ));
                }
            }
        }
        Err(last.unwrap_or_else(|| {
            io::Error::new(io::ErrorKind::TimedOut, "no response from device")
        }))
    }

    pub fn set(&mut self, key: &str, val: &str) -> io::Result<()> {
        if key.contains(['\r', '\n']) || val.contains(['\r', '\n']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("setting {key:?} contains a line break"),
            ));
        }
        // Firmware's generic setter is `CFG=key=val` (only apn/ssid/wpwd have a
        // bare-key legacy form); prefix everything so all fields are accepted.
        self.command_expect_ok(&format!("CFG={key}={val}"), |resp| {
            format!(
                "device rejected setting {key:?} ({resp}): the value is invalid for this firmware, or the firmware is older than this app. Flash the bundled firmware, then apply again"
            )
        })
    }

    /// Restart the device (`REBOOT`) so freshly saved config takes effect.
    /// The firmware acks with `OK` (flushed BEFORE the ~100ms-later reset), so
    /// the ack is reliably readable — anything else is a real failure that
    /// must NOT be reported as a successful restart: `ERROR` means firmware
    /// without the REBOOT command, and silence means the device never took
    /// the command (busy/wedged — if it executes the queued REBOOT later it
    /// would reset at an arbitrary moment, so the caller must know).
    pub fn reboot(&mut self) -> io::Result<()> {
        self.port.set_timeout(READ_TIMEOUT)?;
        let _ = self.port.clear_input();
        log::debug!("serial TX: \"REBOOT\"");
        self.port.write_all(b"REBOOT\r\n")?;
        self.port.flush()?;
        let deadline = Instant::now() + CMD_DEADLINE;
        let matched = self.read_until(deadline, |t| {
            t.eq_ignore_ascii_case(RESPONSE_OK)
                || t.eq_ignore_ascii_case("ERR")
                || t.eq_ignore_ascii_case("ERROR")
        })?;
        match matched {
            Some(resp) if resp.eq_ignore_ascii_case(RESPONSE_OK) => Ok(()),
            Some(_) => Err(io::Error::other(
                "device rejected REBOOT — firmware without restart support? Reflash the bundled firmware, or power-cycle the device manually",
            )),
            None => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "no acknowledgement for REBOOT — device busy or unreachable; it was NOT restarted",
            )),
        }
    }

    pub fn dump_config(&mut self) -> io::Result<DeviceConfig> {
        self.port.set_timeout(READ_TIMEOUT)?;
        // Opening the port can reset the ESP32 (CH340 auto-reset). Retry the
        // dump a few times so a still-booting device gets caught instead of
        // failing on the first 2s window.
        let mut got_err = false;
        for attempt in 1..=DUMP_ATTEMPTS {
            let _ = self.port.clear_input();
            log::debug!("config dump attempt {attempt}/{DUMP_ATTEMPTS} via {CMD_CFG_DUMP}");
            self.port.write_all(CMD_CFG_DUMP.as_bytes())?;
            self.port.write_all(b"\r\n")?;
            self.port.flush()?;

            let deadline = Instant::now() + CMD_DEADLINE;
            let mut lines: Vec<String> = Vec::new();
            got_err = false;
            for _ in 0..DUMP_MAX_LINES {
                if Instant::now() >= deadline {
                    break;
                }
                let line = match self.read_line() {
                    Ok(line) => line,
                    Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                    Err(e) => {
                        log::error!("config dump read error: {e}");
                        return Err(e);
                    }
                };
                let t = line.trim();
                if t.eq_ignore_ascii_case("ERR") || t.eq_ignore_ascii_case("ERROR") {
                    got_err = true;
                    break;
                }
                if t == RESPONSE_OK {
                    if lines.is_empty() {
                        continue;
                    }
                    if !lines.iter().any(|l| l.trim_start().starts_with(DUMP_LAST_KEY)) {
                        break;
                    }
                    // Individual lines are NOT logged — they contain secrets
                    // (wifi/apn passwords, sim pin). Only the count is recorded.
                    log::info!("config dump produced {} line(s) on attempt {attempt}", lines.len());
                    return DeviceConfig::from_dump_lines(&lines).map_err(|e| {
                        log::error!("failed to parse config dump ({} lines): {e}", lines.len());
                        io::Error::new(io::ErrorKind::InvalidData, e)
                    });
                }
                if t.starts_with(DUMP_FIRST_KEY) {
                    lines.clear();
                }
                if !lines.is_empty() || t.starts_with(DUMP_FIRST_KEY) {
                    lines.push(line);
                }
            }
            log::warn!(
                "config dump attempt {attempt}: no complete reply ({} line(s), no OK); device may still be booting",
                lines.len()
            );
            if attempt < DUMP_ATTEMPTS {
                std::thread::sleep(DUMP_RETRY_DELAY);
            }
        }
        if got_err {
            return Err(io::Error::other(format!(
                "device rejected {CMD_CFG_DUMP}: firmware without config support? Flash the bundled firmware"
            )));
        }
        log::error!("device did not complete {CMD_CFG_DUMP} after {DUMP_ATTEMPTS} attempts");
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "device did not complete {CMD_CFG_DUMP} after {DUMP_ATTEMPTS} attempts — \
                 check the patched firmware is flashed, the baud rate, and that no other \
                 program is holding the port"
            ),
        ))
    }

    pub fn save_config(&mut self) -> io::Result<()> {
        self.command_expect_ok(CMD_CFG_SAVE, |resp| {
            format!("device rejected command {CMD_CFG_SAVE:?} ({resp})")
        })
    }

    pub fn get_firmware_version(&mut self) -> io::Result<Option<String>> {
        let deadline = Instant::now() + CMD_DEADLINE;
        let mut line = self.send_quiet(CMD_FW_VER)?;
        loop {
            match parse_fw_version(&line) {
                FwReply::Version(v) => return Ok(Some(v)),
                FwReply::Unsupported => return Ok(None),
                FwReply::Noise => {}
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "no firmware version reply"));
            }
            line = self.read_line()?;
        }
    }

    pub fn get_live_data(&mut self) -> io::Result<LiveData> {
        // Best-effort: the telelogger firmware shares this serial line and prints
        // its own async status (e.g. "[CELL] Activating..."), and a field may
        // simply have no reading (no OBD link -> BATT times out). So every field
        // is read independently and tolerantly — a miss yields the default, never
        // an error that would abort the whole poll and trigger a retry storm.
        // The FIRST field that does not respond (timeout) short-circuits and
        // returns the partial result, so an idle/unresponsive device costs ~one
        // 2s timeout per poll rather than ~24s (12 fields × 2s) holding the port.
        let mut d = LiveData::default();
        d.battery_v = match self.live_num("BATT") { Some(v) => v, None => return Ok(d) };
        d.rssi = match self.live_num("RSSI") { Some(v) => v, None => return Ok(d) };
        d.vin = match self.live_str("VIN") { Some(v) => v, None => return Ok(d) };
        d.lat = match self.live_num("LAT") { Some(v) => v, None => return Ok(d) };
        d.lng = match self.live_num("LNG") { Some(v) => v, None => return Ok(d) };
        d.alt = match self.live_num("ALT") { Some(v) => v, None => return Ok(d) };
        d.sat = match self.live_num("SAT") { Some(v) => v, None => return Ok(d) };
        d.spd = match self.live_num("SPD") { Some(v) => v, None => return Ok(d) };
        d.crs = match self.live_num("CRS") { Some(v) => v, None => return Ok(d) };
        d.uptime_ms = match self.live_num("UPTIME") { Some(v) => v, None => return Ok(d) };
        d.net_op = match self.live_str("NET_OP") { Some(v) => v, None => return Ok(d) };
        d.net_ip = match self.live_str("NET_IP") { Some(v) => v, None => return Ok(d) };
        Ok(d)
    }

    // Live-data queries use the bare key (e.g. "BATT"), NOT "BATT?" — the
    // firmware's live handler matches the bare token. A failed *send* (I/O
    // error, timeout) propagates so a disconnected device surfaces as an error.
    // An unparseable *value* (the patched firmware returns "N/A" for live fields
    // with no reading yet) falls back to the type default instead of aborting
    // the whole live-data poll.
    /// Read a live string field. `None` = no response (caller short-circuits
    /// the poll); `Some("")` = responded but empty / "N/A" / firmware chatter.
    fn live_str(&mut self, key: &str) -> Option<String> {
        match self.send_quiet(key) {
            Ok(v) => {
                let t = v.trim();
                if t == "N/A" || is_status_noise(t) {
                    Some(String::new())
                } else {
                    Some(t.to_string())
                }
            }
            Err(_) => None,
        }
    }

    /// Read a numeric live field. `None` = no response (caller short-circuits);
    /// otherwise the parsed value, or the type default for garbage / chatter.
    fn live_num<T: std::str::FromStr + Default>(&mut self, key: &str) -> Option<T> {
        match self.send_quiet(key) {
            Ok(v) => {
                let t = v.trim();
                if is_status_noise(t) {
                    Some(T::default())
                } else {
                    Some(t.parse::<T>().unwrap_or_default())
                }
            }
            Err(_) => None,
        }
    }
}

/// Heuristic: is this serial line the firmware's own async status print rather
/// than a clean answer to our query? (e.g. "[CELL] Activating...", "IP:...").
fn is_status_noise(s: &str) -> bool {
    s.is_empty()
        || s.starts_with('[')
        || s.contains(':')
        || s.contains("...")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn redact_hides_secret_values_in_cfg_commands_and_dump_lines() {
        assert_eq!(redact("CFG=wpwd=hunter2"), "CFG=wpwd=***");
        assert_eq!(redact("CFG=sim_pin=1234"), "CFG=sim_pin=***");
        assert_eq!(redact("apn_pass=secret"), "apn_pass=***");
        assert_eq!(redact("WPWD=hunter2"), "WPWD=***");
        assert_eq!(redact("CFG=apn=internet.it"), "CFG=apn=internet.it");
        assert_eq!(redact("BATT"), "BATT");
    }
    use std::collections::VecDeque;
    use std::io::{Cursor, Read, Write};

    pub(crate) struct MockPort {
        read_buf: Cursor<Vec<u8>>,
        write_buf: Vec<u8>,
        responses: VecDeque<Vec<u8>>,
    }

    impl MockPort {
        pub(crate) fn new(responses: Vec<Vec<u8>>) -> Self {
            let initial = responses.first().cloned().unwrap_or_default();
            Self {
                read_buf: Cursor::new(initial),
                write_buf: Vec::new(),
                responses: responses.into_iter().skip(1).collect(),
            }
        }

        pub(crate) fn write_buf(&self) -> &[u8] {
            &self.write_buf
        }
    }

    impl Read for MockPort {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.read_buf.read(buf)?;
            if n == 0 {
                if let Some(next) = self.responses.pop_front() {
                    self.read_buf = Cursor::new(next);
                    return self.read_buf.read(buf);
                }
            }
            Ok(n)
        }
    }

    impl Write for MockPort {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.write_buf.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl SerialPortOps for MockPort {
        fn set_timeout(&mut self, _timeout: Duration) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn sends_query_terminates_with_cr() {
        let mut client = SerialClient::new(MockPort::new(vec![b"OK\r".to_vec()]));
        let _ = client.send_quiet("APN?");
        let mock = client.port_ref();
        assert!(mock.write_buf().ends_with(b"\r\n"));
        assert!(mock.write_buf().windows(4).any(|w| w == b"APN?"));
    }

    #[test]
    fn parses_ok_response() {
        let mut client = SerialClient::new(MockPort::new(vec![b"OK\r".to_vec()]));
        let resp = client.send_quiet("APN?").unwrap();
        assert_eq!(resp, "OK");
    }

    #[test]
    fn times_out_on_no_response() {
        let mut client = SerialClient::new(MockPort::new(vec![vec![]]));
        let res = client.send_quiet("APN?");
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn handles_err_response() {
        let mut client = SerialClient::new(MockPort::new(vec![b"ERR\r".to_vec()]));
        let res = client.set("APN", "internet");
        assert!(res.is_err());
    }

    #[test]
    fn escapes_values_in_set() {
        let mut client = SerialClient::new(MockPort::new(vec![b"OK\r".to_vec()]));
        let _ = client.set("SSID", "my wifi network");
        let mock = client.port_ref();
        // Sets are sent as CFG=key=val terminated by CRLF.
        let expected = b"CFG=SSID=my wifi network\r\n";
        assert!(mock.write_buf().windows(expected.len()).any(|w| w == expected));
    }

    #[test]
    fn set_skips_async_chatter_then_accepts_ok() {
        // The shared UART interleaves telemetry ("[BUF] ...", a stray "3.7")
        // before the real "OK"; set() must skip past it, not fail on it.
        let resp = b"[BUF] 78 samples | 780 bytes | 26/32\r3.7\rOK\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![resp]));
        client.set("apn", "internet.it").expect("set should skip chatter and see OK");
        let mock = client.port_ref();
        let expected = b"CFG=apn=internet.it\r\n";
        assert!(mock.write_buf().windows(expected.len()).any(|w| w == expected));
    }

    #[test]
    fn set_rejects_line_breaks_without_writing() {
        for (k, v) in [("apn", "x\r\nREBOOT"), ("apn", "x\nREBOOT"), ("a\rb", "x")] {
            let mut client = SerialClient::new(MockPort::new(vec![b"OK\r".to_vec()]));
            let err = client.set(k, v).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert!(client.port_ref().write_buf().is_empty());
        }
    }

    #[test]
    fn set_reports_device_rejection_after_chatter() {
        let resp = b"[CELL] activating...\rERR\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![resp]));
        let err = client.set("apn", "x").unwrap_err();
        assert!(err.to_string().contains("rejected"), "got: {err}");
    }

    #[test]
    fn set_rejection_names_key_and_suggests_flashing() {
        let mut client = SerialClient::new(MockPort::new(vec![b"ERR\r".to_vec()]));
        let err = client.set("ign_rpm", "secretvalue").unwrap_err().to_string();
        assert!(err.contains("\"ign_rpm\""), "got: {err}");
        assert!(err.contains("firmware is older than this app"), "got: {err}");
        assert!(err.contains("Flash the bundled firmware"), "got: {err}");
        assert!(!err.contains("secretvalue"), "value leaked: {err}");
    }

    #[test]
    fn set_times_out_when_only_chatter() {
        // Never any OK/ERR — only telemetry. set() retries then fails cleanly
        // (TimedOut), not "unexpected response: <chatter>".
        let resp = b"[BUF] 1 samples | 2 bytes | 0/8\rmore noise\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![resp]));
        let err = client.set("apn", "x").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn save_config_skips_chatter_then_ok() {
        let resp = b"[BUF] 5 samples | 50 bytes | 1/8\rOK\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![resp]));
        assert!(client.save_config().is_ok());
    }

    #[test]
    fn reboot_ok_succeeds_and_skips_chatter() {
        let resp = b"[BUF] 1 samples | 10 bytes | 0/8\rOK\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![resp]));
        assert!(client.reboot().is_ok());
    }

    #[test]
    fn reboot_error_reply_is_a_failure() {
        // Stock/unpatched firmware answers ERROR to the unknown REBOOT command
        // — that must NOT be reported as a successful restart.
        let resp = b"ERROR\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![resp]));
        let err = client.reboot().unwrap_err();
        assert!(err.to_string().contains("rejected"));
    }

    #[test]
    fn reboot_silence_is_a_failure() {
        // No ack means the device never took the command; claiming success
        // would leave a queued REBOOT to fire at an arbitrary later moment.
        let mut client = SerialClient::new(MockPort::new(vec![Vec::new()]));
        let err = client.reboot().unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn cfg_dump_parses_full_config() {
        let dump = b"[CELL] Activating...\rRSSI:-71\rapn=internet\rssid=home\rwpwd=secret\rsrv_host=hub.freematics.com\rsrv_port=8081\rsrv_proto=udp\rsrv_path=/push\rgnss=standalone\rstorage=none\robd=1\rmems=1\rwifi=0\rble=0\rhttpd=0\rsim_pin=\rapn_user=\rapn_pass=\rap_ssid=Freematics\rap_pwd=\rmotion_thr=0.4\rjumpstart_v=14500\rcooling_temp=80\rgnss_always_on=0\rgnss_reset_to=0\rmax_obd_err=5\rsync_interval=30\rping_interval=0\rpsram=0\rOK\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![dump]));
        let cfg = client.dump_config().unwrap();
        assert_eq!(cfg.cell_apn, "internet");
        assert_eq!(cfg.wifi_ssid, "home");
        assert_eq!(cfg.wifi_password, "secret");
        assert_eq!(cfg.server_host, "hub.freematics.com");
        assert_eq!(cfg.server_port, 8081);
        assert!(cfg.enable_obd);
        assert!(!cfg.enable_wifi);
    }

    #[test]
    fn cfg_set_round_trips() {
        let mut cfg = DeviceConfig::default();
        cfg.cell_apn = "internet".to_string();
        cfg.wifi_ssid = "home".to_string();
        cfg.server_port = 8081;
        cfg.enable_wifi = true;

        let set_cmds = cfg.to_set_commands();
        let mut responses: Vec<Vec<u8>> = set_cmds
            .iter()
            .map(|_| b"OK\r".to_vec())
            .collect();
        let dump_lines: Vec<u8> = set_cmds
            .iter()
            .flat_map(|(k, v)| format!("{k}={v}\r").into_bytes())
            .chain(b"OK\r".to_vec())
            .collect();
        responses.push(dump_lines);

        let mut client = SerialClient::new(MockPort::new(responses));
        for (key, val) in &set_cmds {
            client.set(key, val).expect("set should succeed");
        }
        let parsed = client.dump_config().unwrap();
        assert_eq!(parsed.cell_apn, "internet");
        assert_eq!(parsed.wifi_ssid, "home");
        assert_eq!(parsed.server_port, 8081);
        assert!(parsed.enable_wifi);
    }

    #[test]
    fn cfg_dump_without_ok_terminator_is_an_error() {
        let partial = b"apn=internet\rssid=home\rwpwd=secret\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![partial]));
        assert_eq!(client.dump_config().unwrap_err().kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn cfg_dump_chatter_only_is_an_error() {
        let chatter = b"[CELL] Activating...\r[BUF] 1 samples | 2 bytes | 0/8\rRSSI:-71\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![chatter]));
        assert!(client.dump_config().is_err());
    }

    #[test]
    fn cfg_dump_skips_stray_ok_before_the_dump() {
        let mut client = SerialClient::new(MockPort::new(vec![b"OK\r".to_vec()]));
        assert!(client.dump_config().is_err(), "a bare OK is not a dump");
        let mut client = SerialClient::new(MockPort::new(vec![b"OK\rapn=internet\rpsram=0\rOK\r".to_vec()]));
        assert_eq!(client.dump_config().unwrap().cell_apn, "internet");
    }

    #[test]
    fn cfg_dump_error_reply_is_a_rejection() {
        let mut client = SerialClient::new(MockPort::new(vec![b"ERROR\rERROR\rERROR\r".to_vec()]));
        let err = client.dump_config().unwrap_err();
        assert!(err.to_string().contains("rejected"), "got: {err}");
    }

    #[test]
    fn cfg_dump_error_then_valid_dump_retries() {
        let mut client = SerialClient::new(MockPort::new(vec![
            b"ERROR\r".to_vec(),
            b"apn=internet\rpsram=0\rOK\r".to_vec(),
        ]));
        assert_eq!(client.dump_config().unwrap().cell_apn, "internet");
    }

    #[test]
    fn cfg_dump_truncated_start_is_retried() {
        let mut client = SerialClient::new(MockPort::new(vec![
            b"ssid=cut\rpsram=0\rOK\r".to_vec(),
            b"apn=internet\rssid=home\rpsram=0\rOK\r".to_vec(),
        ]));
        let cfg = client.dump_config().unwrap();
        assert_eq!((cfg.cell_apn.as_str(), cfg.wifi_ssid.as_str()), ("internet", "home"));
    }

    #[test]
    fn cfg_dump_missing_last_key_is_not_accepted() {
        let mut client = SerialClient::new(MockPort::new(vec![b"apn=internet\rssid=home\rOK\r".to_vec()]));
        assert!(client.dump_config().is_err());
    }

    #[test]
    fn read_line_caps_length_and_tolerates_non_utf8() {
        let mut client = SerialClient::new(MockPort::new(vec![vec![b'a'; 2000]]));
        assert_eq!(client.read_line().unwrap().len(), MAX_LINE_BYTES);
        let mut client = SerialClient::new(MockPort::new(vec![b"ab\xffcd\r".to_vec()]));
        assert_eq!(client.read_line().unwrap(), "ab\u{fffd}cd");
    }

    #[test]
    fn redact_any_masks_every_key_value_line() {
        assert_eq!(redact_any("wp=hunter2"), "wp=***");
        assert_eq!(redact_any("CFG=pwd=x=y"), "CFG=pwd=***");
        assert_eq!(redact_any("CFG=hunter2"), "CFG=***");
        assert_eq!(redact_any("RSSI:-71"), "RSSI:-71");
    }

    #[test]
    fn cfg_dump_caps_lines_read_per_attempt() {
        let mut stream = b"[BUF] chatter\r".repeat(DUMP_MAX_LINES * DUMP_ATTEMPTS as usize);
        stream.extend_from_slice(b"apn=internet\rOK\r");
        let mut client = SerialClient::new(MockPort::new(vec![stream]));
        assert!(client.dump_config().is_err());
    }

    #[test]
    fn save_config_returns_ok() {
        let mut client = SerialClient::new(MockPort::new(vec![b"OK\r".to_vec()]));
        assert!(client.save_config().is_ok());
    }

    #[test]
    fn get_firmware_version_reads_line_and_maps_error_to_none() {
        let mut ok = SerialClient::new(MockPort::new(vec![b"1.5.0-beta\r".to_vec()]));
        assert_eq!(ok.get_firmware_version().unwrap(), Some("1.5.0-beta".to_string()));
        let mut old = SerialClient::new(MockPort::new(vec![b"ERROR\r".to_vec()]));
        assert_eq!(old.get_firmware_version().unwrap(), None);
    }

    #[test]
    fn get_firmware_version_skips_async_status_lines() {
        let reply = b"[CELL] Activating...\rIP:10.0.0.5\rFW_VER:1.5.0-beta\r1.5.0-beta\r".to_vec();
        let mut client = SerialClient::new(MockPort::new(vec![reply]));
        assert_eq!(client.get_firmware_version().unwrap(), Some("1.5.0-beta".to_string()));
    }

    #[test]
    fn get_firmware_version_noise_only_is_an_error() {
        let mut client = SerialClient::new(MockPort::new(vec![b"[CELL] Activating...\r".to_vec()]));
        assert!(client.get_firmware_version().is_err());
    }

    #[test]
    fn get_live_data_parses_all_fields() {
        let responses: Vec<Vec<u8>> = vec![
            b"12.4\r".to_vec(),
            b"-65\r".to_vec(),
            b"14.2\r".to_vec(),
            b"37.7749\r".to_vec(),
            b"-122.4194\r".to_vec(),
            b"10.5\r".to_vec(),
            b"12\r".to_vec(),
            b"55.5\r".to_vec(),
            b"180.0\r".to_vec(),
            b"3600000\r".to_vec(),
            b"T-Mobile\r".to_vec(),
            b"10.0.0.1\r".to_vec(),
        ];
        let mut client = SerialClient::new(MockPort::new(responses));
        let data = client.get_live_data().unwrap();
        assert!((data.battery_v - 12.4).abs() < 1e-6);
        assert_eq!(data.rssi, -65);
        assert_eq!(data.vin, "14.2");
        assert!((data.lat - 37.7749).abs() < 1e-6);
        assert!((data.lng - -122.4194).abs() < 1e-6);
        assert_eq!(data.sat, 12);
        assert_eq!(data.uptime_ms, 3600000);
        assert_eq!(data.net_op, "T-Mobile");
        assert_eq!(data.net_ip, "10.0.0.1");
    }
}

use std::io;

pub const CMD_APN_QUERY: &str = "APN?";
pub const CMD_SSID_QUERY: &str = "SSID?";
pub const CMD_WPWD_QUERY: &str = "WPWD?";

pub const CMD_CFG_DUMP: &str = "CFG_DUMP";
pub const CMD_CFG_SAVE: &str = "CFG_SAVE";
pub const CMD_CFG_LOAD: &str = "CFG_LOAD";

pub const CMD_BATT: &str = "BATT";
pub const CMD_RSSI: &str = "RSSI";
pub const CMD_VIN: &str = "VIN";
pub const CMD_LAT: &str = "LAT";
pub const CMD_LNG: &str = "LNG";
pub const CMD_ALT: &str = "ALT";
pub const CMD_SAT: &str = "SAT";
pub const CMD_SPD: &str = "SPD";
pub const CMD_CRS: &str = "CRS";
pub const CMD_UPTIME: &str = "UPTIME";
pub const CMD_NET_OP: &str = "NET_OP";
pub const CMD_NET_IP: &str = "NET_IP";
pub const CMD_FW_VER: &str = "FW_VER";

pub const RESPONSE_OK: &str = "OK";
pub const RESPONSE_ERR: &str = "ERR";

pub fn build_query(key: &str) -> String {
    format!("{key}?")
}

pub fn build_set(key: &str, val: &str) -> String {
    format!("{key}={val}")
}

pub fn parse_response(raw: &str) -> io::Result<String> {
    let trimmed = raw.trim();
    if trimmed == RESPONSE_ERR {
        return Err(io::Error::other("device returned ERR"));
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, PartialEq, Eq)]
pub enum FwReply {
    Version(String),
    Unsupported,
    Noise,
}

fn is_version_token(t: &str) -> bool {
    if t.len() > 32 {
        return false;
    }
    let (core, suffix) = match t.split_once('-') {
        Some((c, s)) => (c, Some(s)),
        None => (t, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && suffix.is_none_or(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'))
}

/// Unsupported = the firmware answered ERROR/ERR (predates FW_VER). Anything else that is not a version token is async firmware chatter.
pub fn parse_fw_version(raw: &str) -> FwReply {
    let t = raw.trim();
    if t == RESPONSE_ERR || t == "ERROR" {
        FwReply::Unsupported
    } else if is_version_token(t) {
        FwReply::Version(t.to_string())
    } else {
        FwReply::Noise
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fw_version_returns_version_line() {
        assert_eq!(parse_fw_version(" 1.5.0-beta\r"), FwReply::Version("1.5.0-beta".to_string()));
        assert_eq!(parse_fw_version("1.5.0"), FwReply::Version("1.5.0".to_string()));
    }

    #[test]
    fn parse_fw_version_error_is_unsupported() {
        assert_eq!(parse_fw_version("ERROR"), FwReply::Unsupported);
        assert_eq!(parse_fw_version("ERR"), FwReply::Unsupported);
    }

    #[test]
    fn parse_fw_version_rejects_non_version_lines() {
        let long = "1.".repeat(50);
        for line in ["", "[CELL] Activating...", "IP:10.0.0.5", "Activating...", "FW_VER:1.5.0-beta", "1.5", "1.5.0-", long.as_str()] {
            assert_eq!(parse_fw_version(line), FwReply::Noise, "{line}");
        }
    }

    #[test]
    fn build_query_appends_question_mark() {
        assert_eq!(build_query("APN"), "APN?");
    }

    #[test]
    fn build_set_joins_with_equals() {
        assert_eq!(build_set("APN", "internet"), "APN=internet");
    }

    #[test]
    fn parse_response_ok_strips_whitespace() {
        let r = parse_response("  OK  ").unwrap();
        assert_eq!(r, "OK");
    }

    #[test]
    fn parse_response_err_returns_error() {
        assert!(parse_response("ERR").is_err());
    }
}

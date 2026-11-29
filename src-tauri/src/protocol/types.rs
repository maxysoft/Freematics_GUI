use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerProtocol {
    Udp,
    HttpsGet,
    HttpsPost,
}

impl Default for ServerProtocol {
    fn default() -> Self {
        ServerProtocol::Udp
    }
}

impl fmt::Display for ServerProtocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServerProtocol::Udp => write!(f, "udp"),
            ServerProtocol::HttpsGet => write!(f, "https_get"),
            ServerProtocol::HttpsPost => write!(f, "https_post"),
        }
    }
}

impl ServerProtocol {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "https_get" | "httpsget" | "get" => ServerProtocol::HttpsGet,
            "https_post" | "httpspost" | "post" => ServerProtocol::HttpsPost,
            _ => ServerProtocol::Udp,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GnssMode {
    None,
    Standalone,
    Cellular,
}

impl Default for GnssMode {
    fn default() -> Self {
        GnssMode::Standalone
    }
}

impl fmt::Display for GnssMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GnssMode::None => write!(f, "none"),
            GnssMode::Standalone => write!(f, "standalone"),
            GnssMode::Cellular => write!(f, "cellular"),
        }
    }
}

impl GnssMode {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "off" | "0" => GnssMode::None,
            "cellular" | "cell" => GnssMode::Cellular,
            _ => GnssMode::Standalone,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageMode {
    None,
    Spiffs,
    Sd,
}

impl Default for StorageMode {
    fn default() -> Self {
        StorageMode::None
    }
}

impl fmt::Display for StorageMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StorageMode::None => write!(f, "none"),
            StorageMode::Spiffs => write!(f, "spiffs"),
            StorageMode::Sd => write!(f, "sd"),
        }
    }
}

impl StorageMode {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "spiffs" => StorageMode::Spiffs,
            "sd" | "sdcard" => StorageMode::Sd,
            _ => StorageMode::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct DeviceConfig {
    pub cell_apn: String,
    pub wifi_ssid: String,
    pub wifi_password: String,
    pub server_host: String,
    pub server_port: u16,
    pub server_protocol: ServerProtocol,
    pub server_path: String,
    pub gnss_mode: GnssMode,
    pub storage: StorageMode,
    pub enable_obd: bool,
    pub enable_mems: bool,
    pub enable_wifi: bool,
    pub enable_ble: bool,
    pub enable_httpd: bool,
    pub sim_pin: String,
    pub apn_username: String,
    pub apn_password: String,
    pub wifi_ap_ssid: String,
    pub wifi_ap_password: String,
    pub motion_threshold: f32,
    pub jumpstart_voltage: i32,
    pub ignition_from_rpm: bool,
    pub tow_speed: i32,
    pub tow_delay: i32,
    pub report_dtcs: bool,
    pub cooling_down_temp: i32,
    pub gnss_always_on: bool,
    pub gnss_reset_timeout: i32,
    pub max_obd_errors: i32,
    pub server_sync_interval: i32,
    pub ping_back_interval: i32,
    pub low_battery_alarm_voltage: i32,
    pub low_battery_cutoff_voltage: i32,
    pub board_has_psram: bool,
}

impl Default for DeviceConfig {
    fn default() -> Self {
        Self {
            cell_apn: String::new(),
            wifi_ssid: String::new(),
            wifi_password: String::new(),
            server_host: "hub.freematics.com".to_string(),
            // 0 / empty = "firmware protocol default" (8081 UDP / 443 HTTPS,
            // compile-time server path). Mirrors the firmware config store —
            // hardcoding UDP-flavored values here made switching the protocol
            // silently keep the wrong port/path.
            server_port: 0,
            server_protocol: ServerProtocol::Udp,
            server_path: String::new(),
            gnss_mode: GnssMode::Standalone,
            storage: StorageMode::None,
            enable_obd: true,
            enable_mems: true,
            enable_wifi: false,
            enable_ble: false,
            enable_httpd: false,
            sim_pin: String::new(),
            apn_username: String::new(),
            apn_password: String::new(),
            wifi_ap_ssid: "Freematics".to_string(),
            wifi_ap_password: String::new(),
            motion_threshold: 0.4,
            jumpstart_voltage: 14500,
            ignition_from_rpm: false,
            tow_speed: 10,
            tow_delay: 5,
            report_dtcs: true,
            cooling_down_temp: 80,
            gnss_always_on: false,
            gnss_reset_timeout: 0,
            max_obd_errors: 5,
            server_sync_interval: 30,
            ping_back_interval: 300,
            low_battery_alarm_voltage: 12000,
            low_battery_cutoff_voltage: 11800,
            board_has_psram: false,
        }
    }
}

fn parse_bool(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn parse_f32(s: &str) -> f32 {
    s.trim().parse().unwrap_or(0.0)
}

fn parse_i32(s: &str) -> i32 {
    s.trim().parse().unwrap_or(0)
}

fn parse_u16(s: &str) -> u16 {
    s.trim().parse().unwrap_or(0)
}

impl DeviceConfig {
    pub fn from_dump_lines(lines: &[String]) -> Result<Self, String> {
        let mut cfg = DeviceConfig::default();
        for line in lines {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            match key {
                "apn" | "cell_apn" => cfg.cell_apn = val.to_string(),
                "ssid" | "wifi_ssid" => cfg.wifi_ssid = val.to_string(),
                "wpwd" | "wifi_password" => cfg.wifi_password = val.to_string(),
                "srv_host" | "server_host" => cfg.server_host = val.to_string(),
                "srv_port" | "server_port" => cfg.server_port = parse_u16(val),
                "srv_proto" | "server_protocol" => {
                    cfg.server_protocol = ServerProtocol::from_str(val)
                }
                "srv_path" | "server_path" => cfg.server_path = val.to_string(),
                "gnss" | "gnss_mode" => cfg.gnss_mode = GnssMode::from_str(val),
                "storage" => cfg.storage = StorageMode::from_str(val),
                "obd" | "enable_obd" => cfg.enable_obd = parse_bool(val),
                "mems" | "enable_mems" => cfg.enable_mems = parse_bool(val),
                "wifi" | "enable_wifi" => cfg.enable_wifi = parse_bool(val),
                "ble" | "enable_ble" => cfg.enable_ble = parse_bool(val),
                "httpd" | "enable_httpd" => cfg.enable_httpd = parse_bool(val),
                "sim_pin" => cfg.sim_pin = val.to_string(),
                "apn_user" | "apn_username" => cfg.apn_username = val.to_string(),
                "apn_pass" | "apn_password" => cfg.apn_password = val.to_string(),
                "ap_ssid" | "wifi_ap_ssid" => cfg.wifi_ap_ssid = val.to_string(),
                "ap_pwd" | "wifi_ap_password" => cfg.wifi_ap_password = val.to_string(),
                "motion_thr" | "motion_threshold" => cfg.motion_threshold = parse_f32(val),
                "jumpstart_v" | "jumpstart_voltage" => cfg.jumpstart_voltage = parse_i32(val),
                "ign_rpm" | "ignition_from_rpm" => cfg.ignition_from_rpm = parse_bool(val),
                "tow_kph" | "tow_speed" => cfg.tow_speed = parse_i32(val),
                "tow_sec" | "tow_delay" => cfg.tow_delay = parse_i32(val),
                "dtc" | "report_dtcs" => cfg.report_dtcs = parse_bool(val),
                "cooling_t" | "cooling_temp" | "cooling_down_temp" => {
                    cfg.cooling_down_temp = parse_i32(val)
                }
                "gnss_always" | "gnss_always_on" => cfg.gnss_always_on = parse_bool(val),
                "gnss_reset_t" | "gnss_reset_to" | "gnss_reset_timeout" => {
                    cfg.gnss_reset_timeout = parse_i32(val)
                }
                "max_obd_err" | "max_obd_errors" => cfg.max_obd_errors = parse_i32(val),
                "srv_sync_int" | "sync_interval" | "server_sync_interval" => {
                    cfg.server_sync_interval = parse_i32(val)
                }
                "pingback_int" | "ping_interval" | "ping_back_interval" => {
                    cfg.ping_back_interval = parse_i32(val)
                }
                "lowbat_v" | "low_battery_alarm_voltage" => {
                    cfg.low_battery_alarm_voltage = parse_i32(val)
                }
                "lowbat_cut" | "low_battery_cutoff_voltage" => {
                    cfg.low_battery_cutoff_voltage = parse_i32(val)
                }
                "psram" | "board_has_psram" => cfg.board_has_psram = parse_bool(val),
                _ => {}
            }
        }
        Ok(cfg)
    }

    pub fn to_set_commands(&self) -> Vec<(String, String)> {
        vec![
            ("apn".to_string(), self.cell_apn.clone()),
            ("ssid".to_string(), self.wifi_ssid.clone()),
            ("wpwd".to_string(), self.wifi_password.clone()),
            ("srv_host".to_string(), self.server_host.clone()),
            ("srv_port".to_string(), self.server_port.to_string()),
            ("srv_proto".to_string(), self.server_protocol.to_string()),
            ("srv_path".to_string(), self.server_path.clone()),
            ("gnss".to_string(), self.gnss_mode.to_string()),
            ("storage".to_string(), self.storage.to_string()),
            ("obd".to_string(), bool_str(self.enable_obd)),
            ("mems".to_string(), bool_str(self.enable_mems)),
            ("wifi".to_string(), bool_str(self.enable_wifi)),
            ("ble".to_string(), bool_str(self.enable_ble)),
            ("httpd".to_string(), bool_str(self.enable_httpd)),
            ("sim_pin".to_string(), self.sim_pin.clone()),
            ("apn_user".to_string(), self.apn_username.clone()),
            ("apn_pass".to_string(), self.apn_password.clone()),
            ("ap_ssid".to_string(), self.wifi_ap_ssid.clone()),
            ("ap_pwd".to_string(), self.wifi_ap_password.clone()),
            ("motion_thr".to_string(), self.motion_threshold.to_string()),
            ("jumpstart_v".to_string(), self.jumpstart_voltage.to_string()),
            ("ign_rpm".to_string(), bool_str(self.ignition_from_rpm)),
            ("tow_kph".to_string(), self.tow_speed.to_string()),
            ("tow_sec".to_string(), self.tow_delay.to_string()),
            ("dtc".to_string(), bool_str(self.report_dtcs)),
            ("cooling_t".to_string(), self.cooling_down_temp.to_string()),
            ("gnss_always".to_string(), bool_str(self.gnss_always_on)),
            ("gnss_reset_t".to_string(), self.gnss_reset_timeout.to_string()),
            ("max_obd_err".to_string(), self.max_obd_errors.to_string()),
            (
                "srv_sync_int".to_string(),
                self.server_sync_interval.to_string(),
            ),
            (
                "pingback_int".to_string(),
                self.ping_back_interval.to_string(),
            ),
            ("lowbat_v".to_string(), self.low_battery_alarm_voltage.to_string()),
            ("lowbat_cut".to_string(), self.low_battery_cutoff_voltage.to_string()),
            ("psram".to_string(), bool_str(self.board_has_psram)),
        ]
    }
}

fn bool_str(b: bool) -> String {
    if b {
        "1".to_string()
    } else {
        "0".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_dump_lines_parses_known_keys() {
        let lines = vec![
            "apn=internet".to_string(),
            "ssid=home".to_string(),
            "wpwd=secret".to_string(),
            "srv_host=hub.freematics.com".to_string(),
            "srv_port=8081".to_string(),
            "srv_proto=udp".to_string(),
            "srv_path=/push".to_string(),
            "gnss=standalone".to_string(),
            "storage=none".to_string(),
            "obd=1".to_string(),
            "mems=1".to_string(),
            "wifi=0".to_string(),
            "ble=0".to_string(),
            "httpd=0".to_string(),
            "sim_pin=".to_string(),
            "apn_user=".to_string(),
            "apn_pass=".to_string(),
            "ap_ssid=Freematics".to_string(),
            "ap_pwd=".to_string(),
            "motion_thr=0.4".to_string(),
            "jumpstart_v=14500".to_string(),
            "ign_rpm=1".to_string(),
            "tow_kph=15".to_string(),
            "tow_sec=90".to_string(),
            "dtc=0".to_string(),
            "lowbat_v=12200".to_string(),
            "lowbat_cut=11900".to_string(),
            "cooling_temp=80".to_string(),
            "gnss_always_on=0".to_string(),
            "gnss_reset_to=0".to_string(),
            "max_obd_err=5".to_string(),
            "sync_interval=30".to_string(),
            "ping_interval=0".to_string(),
            "psram=0".to_string(),
        ];
        let cfg = DeviceConfig::from_dump_lines(&lines).unwrap();
        assert_eq!(cfg.cell_apn, "internet");
        assert_eq!(cfg.wifi_ssid, "home");
        assert_eq!(cfg.wifi_password, "secret");
        assert_eq!(cfg.server_host, "hub.freematics.com");
        assert_eq!(cfg.server_port, 8081);
        assert_eq!(cfg.server_protocol, ServerProtocol::Udp);
        assert_eq!(cfg.server_path, "/push");
        assert_eq!(cfg.gnss_mode, GnssMode::Standalone);
        assert_eq!(cfg.storage, StorageMode::None);
        assert!(cfg.enable_obd);
        assert!(cfg.enable_mems);
        assert!(!cfg.enable_wifi);
        assert!(!cfg.enable_ble);
        assert!(!cfg.enable_httpd);
        assert_eq!(cfg.wifi_ap_ssid, "Freematics");
        assert!((cfg.motion_threshold - 0.4).abs() < 1e-6);
        assert_eq!(cfg.jumpstart_voltage, 14500);
        assert!(cfg.ignition_from_rpm);
        assert_eq!(cfg.tow_speed, 15);
        assert_eq!(cfg.tow_delay, 90);
        assert!(!cfg.report_dtcs);
        assert_eq!(cfg.low_battery_alarm_voltage, 12200);
        assert_eq!(cfg.low_battery_cutoff_voltage, 11900);
        assert_eq!(cfg.cooling_down_temp, 80);
        assert_eq!(cfg.max_obd_errors, 5);
        assert_eq!(cfg.server_sync_interval, 30);
    }

    #[test]
    fn to_set_commands_covers_all_fields() {
        let cfg = DeviceConfig::default();
        let cmds = cfg.to_set_commands();
        assert_eq!(cmds.len(), 34);
        let keys: Vec<&str> = cmds.iter().map(|(k, _)| k.as_str()).collect();
        for expected in [
            "apn",
            "ssid",
            "wpwd",
            "srv_host",
            "srv_port",
            "srv_proto",
            "srv_path",
            "gnss",
            "storage",
            "obd",
            "mems",
            "wifi",
            "ble",
            "httpd",
            "sim_pin",
            "apn_user",
            "apn_pass",
            "ap_ssid",
            "ap_pwd",
            "motion_thr",
            "jumpstart_v",
            "ign_rpm",
            "tow_kph",
            "tow_sec",
            "dtc",
            "lowbat_v",
            "lowbat_cut",
            "cooling_t",
            "gnss_always",
            "gnss_reset_t",
            "max_obd_err",
            "srv_sync_int",
            "pingback_int",
            "psram",
        ] {
            assert!(keys.contains(&expected), "missing key: {expected}");
        }
    }

    #[test]
    fn default_matches_research_defaults() {
        let cfg = DeviceConfig::default();
        assert_eq!(cfg.server_host, "hub.freematics.com");
        // 0 / empty = firmware protocol default (see DeviceConfig::default)
        assert_eq!(cfg.server_port, 0);
        assert_eq!(cfg.server_protocol, ServerProtocol::Udp);
        assert_eq!(cfg.server_path, "");
        assert_eq!(cfg.gnss_mode, GnssMode::Standalone);
        assert_eq!(cfg.storage, StorageMode::None);
        assert!(cfg.enable_obd);
        assert!(cfg.enable_mems);
        assert!(!cfg.enable_wifi);
        assert!(!cfg.enable_ble);
        assert!(!cfg.enable_httpd);
        assert_eq!(cfg.wifi_ap_ssid, "Freematics");
        assert!((cfg.motion_threshold - 0.4).abs() < 1e-6);
        assert_eq!(cfg.jumpstart_voltage, 14500);
        assert_eq!(cfg.cooling_down_temp, 80);
        assert_eq!(cfg.max_obd_errors, 5);
        assert_eq!(cfg.server_sync_interval, 30);
        assert_eq!(cfg.ping_back_interval, 300);
        assert!(!cfg.ignition_from_rpm);
        assert_eq!(cfg.tow_speed, 10);
        assert_eq!(cfg.tow_delay, 5);
        assert!(cfg.report_dtcs);
        assert_eq!(cfg.low_battery_alarm_voltage, 12000);
        assert_eq!(cfg.low_battery_cutoff_voltage, 11800);
    }

    #[test]
    fn round_trips_dump_and_set_commands() {
        let mut cfg = DeviceConfig::default();
        cfg.cell_apn = "internet".to_string();
        cfg.wifi_ssid = "home".to_string();
        cfg.server_port = 8081;
        cfg.enable_wifi = true;
        cfg.ignition_from_rpm = true;
        cfg.tow_speed = 25;
        cfg.report_dtcs = false;
        cfg.low_battery_alarm_voltage = 12300;
        let cmds = cfg.to_set_commands();
        assert!(cmds.contains(&("ign_rpm".to_string(), "1".to_string())));
        assert!(cmds.contains(&("tow_kph".to_string(), "25".to_string())));
        assert!(cmds.contains(&("dtc".to_string(), "0".to_string())));
        assert!(cmds.contains(&("lowbat_v".to_string(), "12300".to_string())));
        let lines: Vec<String> = cmds
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let parsed = DeviceConfig::from_dump_lines(&lines).unwrap();
        assert_eq!(parsed.cell_apn, "internet");
        assert_eq!(parsed.wifi_ssid, "home");
        assert_eq!(parsed.server_port, 8081);
        assert!(parsed.enable_wifi);
        assert!(parsed.ignition_from_rpm);
        assert_eq!(parsed.tow_speed, 25);
        assert!(!parsed.report_dtcs);
        assert_eq!(parsed.low_battery_alarm_voltage, 12300);
    }
}

use crate::backup::import::{validate_config, ImportOutcome};
use crate::backup::{export as backup_export, import as backup_import};
use crate::protocol::{DeviceConfig, LiveData, SerialClient};
use crate::usb::serial_port::RealSerialPort;
use crate::usb::{detect_devices, DeviceInfo};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::{Emitter, Manager};

/// Process-wide lock serializing access to serial ports. The OS does not give
/// us exclusive access to a tty by default, so two concurrent commands opening
/// the same port (e.g. the dashboard's 1s `get_live_data` poll overlapping a
/// config Apply) would interleave reads/writes. Holding this for the duration
/// of each port session keeps device I/O strictly sequential.
fn serial_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Run a blocking serial-port session off the async runtime.
///
/// Tauri commands run on the async (tokio) runtime; the `serialport` crate is
/// synchronous and each read can block up to the 2s timeout. Doing that work
/// directly on a runtime worker stalls every other command/event. `spawn_blocking`
/// moves it to the blocking pool, and `serial_lock()` serializes port access.
async fn with_serial<T, F>(port_path: String, f: F) -> Result<T, String>
where
    F: FnOnce(&mut SerialClient<RealSerialPort>) -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let _guard = serial_lock()
            .lock()
            .map_err(|_| "serial port lock poisoned".to_string())?;
        let port = RealSerialPort::open(&port_path).map_err(|e| e.to_string())?;
        let mut client = SerialClient::new(port);
        f(&mut client)
    })
    .await
    .map_err(|e| format!("serial task failed: {e}"))?
}

#[tauri::command]
pub async fn detect_devices_cmd() -> Result<Vec<DeviceInfo>, String> {
    Ok(detect_devices())
}

#[tauri::command]
pub async fn get_config(port_path: String) -> Result<DeviceConfig, String> {
    log::info!("get_config: reading config from {port_path}");
    let r = with_serial(port_path.clone(), |client| {
        client.dump_config().map_err(|e| e.to_string())
    })
    .await;
    if let Err(e) = &r {
        log::error!("get_config({port_path}) failed: {e}");
    }
    r
}

#[tauri::command]
pub async fn set_config(port_path: String, config: DeviceConfig) -> Result<(), String> {
    log::info!("set_config: applying config to {port_path}");
    if let Err(e) = validate_config(&config) {
        log::error!("set_config({port_path}) rejected: {e}");
        return Err(e);
    }
    let r = with_serial(port_path.clone(), move |client| {
        for (key, val) in config.to_set_commands() {
            client.set(&key, &val).map_err(|e| e.to_string())?;
        }
        client.save_config().map_err(|e| e.to_string())
    })
    .await;
    match &r {
        Ok(()) => log::info!("set_config({port_path}) ok"),
        Err(e) => log::error!("set_config({port_path}) failed: {e}"),
    }
    r
}

#[tauri::command]
pub async fn get_live_data(port_path: String) -> Result<LiveData, String> {
    with_serial(port_path, |client| {
        client.get_live_data().map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_firmware_version(port_path: String) -> Result<Option<String>, String> {
    with_serial(port_path, |client| {
        client.get_firmware_version().map_err(|e| e.to_string())
    })
    .await
}

/// Restart the device so freshly saved config takes effect (the firmware
/// applies the stored config once at boot).
#[tauri::command]
pub async fn reboot_device(port_path: String) -> Result<(), String> {
    log::info!("reboot_device: restarting {port_path}");
    with_serial(port_path, |client| client.reboot().map_err(|e| e.to_string())).await
}

/// Metadata about the bundled patched firmware.
#[derive(Debug, Clone, Serialize)]
pub struct FirmwareInfo {
    pub version: String,
    pub sha256: String,
    pub binary: String,
    pub built_from_commit: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FlashProgressEvent {
    pub percentage: u8,
    pub stage: String,
}

/// Firmware manifest embedded at compile time — no runtime file I/O required.
static MANIFEST_JSON: &str = include_str!("../../firmware/dist/manifest.json");

/// Firmware binary embedded at compile time — makes the portable exe fully self-contained.
static FIRMWARE_BIN: &[u8] = include_bytes!("../../firmware/dist/telelogger-patched.bin");

/// Return the parsed contents of the bundled firmware manifest.
#[tauri::command]
pub fn get_firmware_info(_app: tauri::AppHandle) -> Result<FirmwareInfo, String> {
    let raw = MANIFEST_JSON;
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    Ok(FirmwareInfo {
        version: value
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
        sha256: value
            .get("sha256")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        binary: value
            .get("binary")
            .and_then(|v| v.as_str())
            .unwrap_or("telelogger-patched.bin")
            .to_string(),
        built_from_commit: value
            .get("built_from_commit")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
    })
}

/// Flash firmware to `port`, streaming progress events on `flash://progress`.
///
/// With `firmware_path` = None the bundled, SHA-verified patched image is used.
/// With Some(path) the user-selected `.bin` is flashed after an image-format
/// check (no SHA gate — it's their file). Errors clearly if no firmware is available.
#[tauri::command]
pub async fn flash_firmware_cmd(
    port: String,
    firmware_path: Option<String>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let data = match firmware_path {
        Some(p) => {
            log::info!("flashing user-selected firmware: {p}");
            if !Path::new(&p).exists() {
                return Err(format!("firmware file not found: {p}"));
            }
            let len = std::fs::metadata(&p)
                .map_err(|e| format!("failed to read firmware {p}: {e}"))?
                .len();
            if len > crate::flash::native::APP_PARTITION_BYTES as u64 {
                return Err(format!(
                    "firmware file is {len} bytes, larger than the {}-byte app partition",
                    crate::flash::native::APP_PARTITION_BYTES
                ));
            }
            std::fs::read(&p).map_err(|e| format!("failed to read firmware {p}: {e}"))?
        }
        None => {
            let info = get_firmware_info(app.clone())?;
            if !verify_sha256_bytes(FIRMWARE_BIN, &info.sha256) {
                return Err("bundled firmware SHA256 mismatch — build artifact may be corrupt".to_string());
            }
            FIRMWARE_BIN.to_vec()
        }
    };
    crate::flash::check_app_image(&data)?;
    log::info!("flashing {} bytes to {port}", data.len());

    // Flash natively (espflash) off the async runtime; serialize against other
    // serial access. Progress events stream to the `flash://progress` channel.
    let emitter = app.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _guard = serial_lock()
            .lock()
            .map_err(|_| "serial port lock poisoned".to_string())?;
        let mut last_pct = 0u8;
        crate::flash::flash_bin(&port, &data, |pct| {
            if pct != last_pct {
                last_pct = pct;
                let _ = emitter.emit(
                    "flash://progress",
                    FlashProgressEvent {
                        percentage: pct,
                        stage: if pct >= 100 { "done".into() } else { "writing".into() },
                    },
                );
            }
        })
    })
    .await
    .map_err(|e| format!("flash task failed: {e}"))?;

    match result {
        Ok(()) => {
            let _ = app.emit(
                "flash://progress",
                FlashProgressEvent {
                    percentage: 100,
                    stage: "done".to_string(),
                },
            );
            Ok(())
        }
        Err(e) => {
            let _ = app.emit(
                "flash://progress",
                FlashProgressEvent {
                    percentage: 0,
                    stage: format!("error: {e}"),
                },
            );
            log::error!("flash_firmware_cmd failed: {e}");
            Err(e)
        }
    }
}

/// Export the live device config to a versioned JSON backup file at `save_path`.
#[tauri::command]
pub async fn export_config_cmd(
    port_path: String,
    save_path: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let firmware_info = get_firmware_info(app)?;
    with_serial(port_path, move |client| {
        let backup = backup_export::export_config(client, "Freematics ONE+", &firmware_info)?;
        backup_export::write_backup_file(&save_path, &backup)
    })
    .await
}

/// Import a backup JSON file and apply it to the device via CFG= commands,
/// then CFG_SAVE. Returns warnings (e.g. firmware hash mismatch) without
/// failing the import. A restored pre-flash backup from `temp_backup_path` is
/// deleted; on failure it is kept and its path is added to the error.
#[tauri::command]
pub async fn import_config_cmd(
    port_path: String,
    load_path: String,
    delete_after_restore: Option<bool>,
    app: tauri::AppHandle,
) -> Result<ImportOutcome, String> {
    let backup_dir = flash_backup_dir(&app);
    let firmware_info = get_firmware_info(app)?;
    let result = match backup_import::read_backup_file(&load_path) {
        Ok(backup) => {
            with_serial(port_path, move |client| {
                backup_import::import_config(client, &backup, &firmware_info.sha256)
            })
            .await
        }
        Err(e) => Err(e),
    };
    match backup_dir {
        Ok(dir) => finish_restore(result, &load_path, &dir, delete_after_restore == Some(true)),
        Err(_) => result,
    }
}

/// Open a native "save file" dialog and return the chosen path (or `None` if
/// cancelled). Runs off the main thread via `spawn_blocking`; the dialog
/// plugin marshals the actual UI back to the main thread internally.
#[tauri::command]
pub async fn pick_save_path(
    app: tauri::AppHandle,
    default_name: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("JSON", &["json"])
            .set_file_name(&default_name)
            .blocking_save_file()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("dialog task failed: {e}"))
}

/// Open a native "open file" dialog and return the chosen path (or `None`).
#[tauri::command]
pub async fn pick_open_path(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("JSON", &["json"])
            .blocking_pick_file()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("dialog task failed: {e}"))
}

/// Open a native dialog to pick a firmware `.bin` file (or `None` if cancelled).
#[tauri::command]
pub async fn pick_firmware_path(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Firmware", &["bin"])
            .blocking_pick_file()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("dialog task failed: {e}"))
}

fn verify_sha256_bytes(data: &[u8], expected: &str) -> bool {
    hex::encode(Sha256::digest(data)).eq_ignore_ascii_case(expected.trim())
}

fn flash_backup_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|d| d.join("flash-backups"))
        .map_err(|e| format!("no app data directory: {e}"))
}

/// Fresh random path for the flash wizard's pre-flash backup, in an owner-only app data folder.
#[tauri::command]
pub fn temp_backup_path(app: tauri::AppHandle) -> Result<String, String> {
    let dir = flash_backup_dir(&app)?;
    new_backup_path(&dir)
        .map_err(|e| format!("could not prepare backup folder {}: {e}", dir.display()))
}

fn new_backup_path(dir: &Path) -> std::io::Result<String> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    Ok(dir
        .join(format!("freematics-backup-{stamp}-{random:016x}.json"))
        .to_string_lossy()
        .into_owned())
}

// Only files directly inside backup_dir are ever deleted: a backup the user picked must survive.
fn finish_restore(
    result: Result<ImportOutcome, String>,
    load_path: &str,
    backup_dir: &Path,
    delete_after_restore: bool,
) -> Result<ImportOutcome, String> {
    let is_flash_backup = match (fs::canonicalize(backup_dir), fs::canonicalize(load_path)) {
        (Ok(dir), Ok(file)) => file.parent() == Some(dir.as_path()),
        _ => false,
    };
    if !delete_after_restore || !is_flash_backup {
        return result;
    }
    match result {
        Ok(outcome) => {
            if let Err(e) = fs::remove_file(load_path) {
                log::warn!("could not delete restored backup {load_path}: {e}");
            }
            Ok(outcome)
        }
        Err(e) => Err(format!("{e}. Your pre-flash backup is kept at {load_path}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_gate_matches_only_the_expected_digest() {
        let hello = "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";
        assert!(verify_sha256_bytes(b"hello world", hello));
        assert!(verify_sha256_bytes(b"hello world", &hello.to_uppercase()));
        assert!(!verify_sha256_bytes(b"hello world!", hello));
    }

    #[tokio::test]
    async fn set_config_rejects_invalid_config_before_opening_port() {
        let mut cfg = DeviceConfig::default();
        cfg.tow_speed = 999;
        let err = set_config("/nonexistent/tty".into(), cfg).await.unwrap_err();
        assert!(err.contains("tow_speed"), "{err}");
    }

    #[test]
    fn backup_paths_are_random_and_inside_an_owner_only_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flash-backups");
        let a = new_backup_path(&dir).unwrap();
        let b = new_backup_path(&dir).unwrap();
        assert_ne!(a, b);
        assert_eq!(Path::new(&a).parent(), Some(dir.as_path()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
    }

    #[test]
    fn restored_flash_backup_is_deleted_but_user_files_are_not() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flash-backups");
        let flash = new_backup_path(&dir).unwrap();
        let user = tmp.path().join("mine.json");
        fs::write(&flash, "{}").unwrap();
        fs::write(&user, "{}").unwrap();
        assert_eq!(finish_restore(Ok(ImportOutcome::Success), &flash, &dir, true), Ok(ImportOutcome::Success));
        assert!(!Path::new(&flash).exists());
        let via_dotdot = dir.join("..").join("mine.json");
        for p in [user.to_str().unwrap(), via_dotdot.to_str().unwrap()] {
            assert!(finish_restore(Ok(ImportOutcome::Success), p, &dir, true).is_ok());
            assert!(user.exists(), "{p}");
        }
    }

    #[test]
    fn manual_import_never_deletes_a_file_in_the_backup_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flash-backups");
        let flash = new_backup_path(&dir).unwrap();
        fs::write(&flash, "{}").unwrap();
        assert!(finish_restore(Ok(ImportOutcome::Success), &flash, &dir, false).is_ok());
        assert!(Path::new(&flash).exists());
        let err = finish_restore(Err("boom".into()), &flash, &dir, false).unwrap_err();
        assert_eq!(err, "boom");
    }

    #[test]
    fn failed_restore_keeps_the_flash_backup_and_names_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flash-backups");
        let flash = new_backup_path(&dir).unwrap();
        fs::write(&flash, "{}").unwrap();
        let err = finish_restore(Err("no response from device".into()), &flash, &dir, true).unwrap_err();
        assert!(err.contains("no response from device") && err.contains(&flash), "{err}");
        assert!(Path::new(&flash).exists());
    }
}

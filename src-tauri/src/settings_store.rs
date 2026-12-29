use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use glide_engine::GlideSettings;
use tauri::{AppHandle, Manager};

const SETTINGS_FILE: &str = "settings.json";
const BACKUP_FILE: &str = "settings.json.bak";
const TEMP_FILE: &str = "settings.json.tmp";

/// Resolves the platform-standard config directory (`settings.json`) for Glide.
pub fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("failed to resolve app config directory: {e}"))?;
    Ok(dir.join(SETTINGS_FILE))
}

/// Loads `settings.json`, migrating older/partial files and backing up corrupted JSON.
pub fn load_settings(path: &Path) -> GlideSettings {
    let Ok(raw) = fs::read_to_string(path) else {
        return GlideSettings::default();
    };

    match serde_json::from_str::<GlideSettings>(&raw) {
        Ok(parsed) => parsed.sanitized(),
        Err(err) => {
            eprintln!("glide: corrupted settings.json ({err}); backing up to {BACKUP_FILE}");
            let backup_path = path.with_file_name(BACKUP_FILE);
            let _ = fs::copy(path, backup_path);
            GlideSettings::default()
        }
    }
}

/// Atomically persists settings via temp file + fsync + rename.
pub fn save_settings(path: &Path, settings: &GlideSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create config directory: {e}"))?;
    }

    let payload = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;

    let tmp_path = path.with_file_name(TEMP_FILE);
    {
        let mut file = File::create(&tmp_path)
            .map_err(|e| format!("failed to create temp settings file: {e}"))?;
        file.write_all(payload.as_bytes())
            .map_err(|e| format!("failed to write temp settings file: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("failed to sync temp settings file: {e}"))?;
    }

    // Windows requires removing existing destination before rename in some std versions.
    #[cfg(target_os = "windows")]
    if path.exists() {
        let _ = fs::remove_file(path);
    }

    fs::rename(&tmp_path, path)
        .map_err(|e| format!("failed to commit settings.json: {e}"))?;
    Ok(())
}

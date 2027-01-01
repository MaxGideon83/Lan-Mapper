use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::Config;
use crate::model::MapState;

pub fn load(cfg: &Config) -> Option<MapState> {
    let path = PathBuf::from(&cfg.export_dir).join("state.json");
    let s = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&s).ok()
}

pub fn save(cfg: &Config, state: &MapState) -> Result<(), String> {
    let dir = PathBuf::from(&cfg.export_dir);
    if !dir.as_os_str().is_empty() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }

    let path = dir.join("state.json");
    let s = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(path, s).map_err(|e| e.to_string())
}

pub fn save_history(cfg: &Config, state: &MapState) -> Result<(), String> {
    let dir = PathBuf::from(&cfg.export_dir).join("history");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| format!("{}{:03}", d.as_secs(), d.subsec_millis()))
        .unwrap_or_else(|_| "0".into());

    let path = dir.join(format!("lan-mapper-{}.json", ts));
    let s = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(path, s).map_err(|e| e.to_string())
}

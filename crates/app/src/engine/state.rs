use std::fs;
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(common::CONFIG_DIR)
}

fn marker_path(name: &str) -> PathBuf {
    data_dir().join(name)
}

pub fn read_marker(name: &str) -> Option<String> {
    fs::read_to_string(marker_path(name)).ok().map(|s| s.trim().to_string())
}

pub fn write_marker(name: &str, content: &str) {
    let _ = fs::create_dir_all(data_dir());
    let _ = fs::write(marker_path(name), content);
}

pub fn delete_marker(name: &str) {
    let _ = fs::remove_file(marker_path(name));
}

pub fn write_backup(name: &str, bytes: &[u8]) -> Result<(), String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    fs::write(dir.join(name), bytes).map_err(|e| format!("cannot write backup {name}: {e}"))
}

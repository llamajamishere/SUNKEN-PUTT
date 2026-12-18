//! Best strokes per hole + best total, persisted as JSON.
//!
//! Path: %LOCALAPPDATA%\SunkenPutt\save.json on Windows; $XDG_DATA_HOME/SunkenPutt/save.json
//! or ~/.local/share/SunkenPutt/save.json elsewhere; else ./sunken_putt_save.json.
//! If writing fails the data simply stays in memory.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SaveFile {
    /// Course layout signature the bests were set on. Saves from another layout (including
    /// pre-redesign saves, which lack this field) are discarded on load.
    #[serde(default)]
    pub layout: String,
    pub best_per_hole: Vec<Option<u32>>,
    pub best_total: Option<u32>,
}

pub struct SaveData {
    pub data: SaveFile,
    path: Option<PathBuf>,
    pub last_write_ok: bool,
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var(var).ok().filter(|s| !s.trim().is_empty()).map(PathBuf::from)
}

/// Preferred save location for this platform.
pub fn default_save_path() -> PathBuf {
    let base = if cfg!(windows) {
        env_dir("LOCALAPPDATA")
    } else {
        env_dir("XDG_DATA_HOME").or_else(|| env_dir("HOME").map(|h| h.join(".local").join("share")))
    };
    match base {
        Some(dir) => dir.join("SunkenPutt").join("save.json"),
        None => PathBuf::from("sunken_putt_save.json"),
    }
}

impl SaveData {
    pub fn load_or_default(hole_count: usize, layout: &str) -> Self {
        Self::load_from(Some(default_save_path()), hole_count, layout)
    }

    pub fn load_from(path: Option<PathBuf>, hole_count: usize, layout: &str) -> Self {
        let mut data = path
            .as_deref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<SaveFile>(&s).ok())
            .filter(|d| d.layout == layout)
            .unwrap_or_default();
        data.layout = layout.to_string();
        data.best_per_hole.resize(hole_count, None);
        SaveData { data, path, last_write_ok: true }
    }

    fn write_to(path: &Path, data: &SaveFile) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(data).map_err(std::io::Error::other)?;
        fs::write(path, json)
    }

    /// Persists to the preferred path, then the cwd fallback; otherwise keeps data in memory.
    pub fn persist(&mut self) {
        if let Some(p) = self.path.clone() {
            if Self::write_to(&p, &self.data).is_ok() {
                self.last_write_ok = true;
                return;
            }
            let fallback = PathBuf::from("sunken_putt_save.json");
            if p != fallback && Self::write_to(&fallback, &self.data).is_ok() {
                self.path = Some(fallback);
                self.last_write_ok = true;
                return;
            }
        }
        self.last_write_ok = false;
    }

    pub fn best_for(&self, hole: usize) -> Option<u32> {
        self.data.best_per_hole.get(hole).copied().flatten()
    }

    /// Returns true if this is a new best for the hole.
    pub fn record_hole_best(&mut self, hole: usize, strokes: u32) -> bool {
        if hole >= self.data.best_per_hole.len() || strokes == 0 {
            return false;
        }
        let better = self.data.best_per_hole[hole].is_none_or(|b| strokes < b);
        if better {
            self.data.best_per_hole[hole] = Some(strokes);
            self.persist();
        }
        better
    }

    /// Returns true if this is a new best round total.
    pub fn record_total(&mut self, total: u32) -> bool {
        let better = self.data.best_total.is_none_or(|b| total < b);
        if better {
            self.data.best_total = Some(total);
            self.persist();
        }
        better
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_bests() {
        let dir = std::env::temp_dir().join(format!("sunken_putt_test_{}", std::process::id()));
        let path = dir.join("save.json");
        let _ = fs::remove_dir_all(&dir);
        let mut s = SaveData::load_from(Some(path.clone()), 9, "L1");
        assert_eq!(s.best_for(0), None);
        assert!(s.record_hole_best(0, 3));
        assert!(!s.record_hole_best(0, 4));
        assert!(s.record_hole_best(0, 2));
        assert!(s.record_total(27));
        assert!(!s.record_total(30));
        let s2 = SaveData::load_from(Some(path), 9, "L1");
        assert_eq!(s2.best_for(0), Some(2));
        assert_eq!(s2.data.best_total, Some(27));
        assert_eq!(s2.data.best_per_hole.len(), 9);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let dir = std::env::temp_dir().join(format!("sunken_putt_bad_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save.json");
        fs::write(&path, "{not json").unwrap();
        let s = SaveData::load_from(Some(path), 9, "L1");
        assert_eq!(s.data.best_per_hole, vec![None; 9]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_from_another_layout_are_reset() {
        let dir = std::env::temp_dir().join(format!("sunken_putt_layout_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save.json");
        // Pre-redesign format: no layout field at all.
        fs::write(&path, r#"{"best_per_hole":[2,3,1,4,2,3,2,4,5],"best_total":18}"#).unwrap();
        let s = SaveData::load_from(Some(path.clone()), 9, "v2");
        assert_eq!(s.data.best_per_hole, vec![None; 9]);
        assert_eq!(s.data.best_total, None);
        // Same layout survives a reload; a different one is reset.
        let mut s = s;
        assert!(s.record_total(30));
        assert_eq!(SaveData::load_from(Some(path.clone()), 9, "v2").data.best_total, Some(30));
        assert_eq!(SaveData::load_from(Some(path), 9, "v3").data.best_total, None);
        let _ = fs::remove_dir_all(&dir);
    }
}

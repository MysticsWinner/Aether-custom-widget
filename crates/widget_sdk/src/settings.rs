use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Strongly-typed settings value variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SettingValue {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
}

/// 3. Settings API Pillar Interface
pub trait SettingsStore: Send + Sync {
    fn get(&self, key: &str) -> Option<SettingValue>;
    fn set(&mut self, key: &str, value: SettingValue) -> anyhow::Result<()>;
    fn contains(&self, key: &str) -> bool;
}

/// Memory-backed reactive settings store implementation.
#[derive(Debug, Default)]
pub struct InMemorySettingsStore {
    store: HashMap<String, SettingValue>,
}

impl InMemorySettingsStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SettingsStore for InMemorySettingsStore {
    fn get(&self, key: &str) -> Option<SettingValue> {
        self.store.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: SettingValue) -> anyhow::Result<()> {
        self.store.insert(key.to_string(), value);
        Ok(())
    }

    fn contains(&self, key: &str) -> bool {
        self.store.contains_key(key)
    }
}

/// Persistent file-backed settings store using atomic `.tmp` + rename JSON writes (`FR-001`).
#[derive(Debug, Clone)]
pub struct FileSettingsStore {
    path: PathBuf,
    store: HashMap<String, SettingValue>,
}

impl FileSettingsStore {
    /// Opens or initializes a settings store persisted at `path`.
    pub fn new(path: PathBuf) -> anyhow::Result<Self> {
        let store = if path.exists() {
            let raw = std::fs::read_to_string(&path)?;
            if raw.trim().is_empty() {
                HashMap::new()
            } else {
                serde_json::from_str(&raw)?
            }
        } else {
            HashMap::new()
        };
        Ok(Self { path, store })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Removes `key` from the store and atomically flushes the updated settings to disk.
    pub fn remove(&mut self, key: &str) -> anyhow::Result<bool> {
        let removed = self.store.remove(key).is_some();
        if removed {
            self.flush_atomic()?;
        }
        Ok(removed)
    }

    /// Returns all currently stored setting keys in sorted order.
    pub fn keys(&self) -> Vec<String> {
        let mut ks: Vec<String> = self.store.keys().cloned().collect();
        ks.sort();
        ks
    }

    fn flush_atomic(&self) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let tmp_path = self.path.with_extension("json.tmp");
        let payload = serde_json::to_vec_pretty(&self.store)?;
        std::fs::write(&tmp_path, payload)?;
        std::fs::rename(&tmp_path, &self.path)?;
        Ok(())
    }
}

impl SettingsStore for FileSettingsStore {
    fn get(&self, key: &str) -> Option<SettingValue> {
        self.store.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: SettingValue) -> anyhow::Result<()> {
        self.store.insert(key.to_string(), value);
        self.flush_atomic()
    }

    fn contains(&self, key: &str) -> bool {
        self.store.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_store() {
        let mut settings = InMemorySettingsStore::new();
        settings
            .set("theme.mode", SettingValue::String("dark".to_string()))
            .unwrap();
        settings
            .set("widget.opacity", SettingValue::Float(0.95))
            .unwrap();

        assert_eq!(
            settings.get("theme.mode"),
            Some(SettingValue::String("dark".to_string()))
        );
        assert_eq!(
            settings.get("widget.opacity"),
            Some(SettingValue::Float(0.95))
        );
    }

    #[test]
    fn test_fr001_file_settings_store_persists_and_removes_atomically() {
        let path = std::env::temp_dir().join("aether_fr001_settings.json");
        let _ = std::fs::remove_file(&path);

        {
            let mut store = FileSettingsStore::new(path.clone()).unwrap();
            store
                .set("widget.title", SettingValue::String("Telemetry".into()))
                .unwrap();
            store.set("widget.fps", SettingValue::Integer(60)).unwrap();
            store
                .set("widget.pinned", SettingValue::Boolean(true))
                .unwrap();
            assert_eq!(
                store.keys(),
                vec!["widget.fps", "widget.pinned", "widget.title"]
            );
        }

        // Reload from disk and verify persistence + atomic removal
        let mut reloaded = FileSettingsStore::new(path.clone()).unwrap();
        assert_eq!(
            reloaded.get("widget.title"),
            Some(SettingValue::String("Telemetry".into()))
        );
        assert!(reloaded.remove("widget.fps").unwrap());
        assert!(!reloaded.contains("widget.fps"));

        let reloaded2 = FileSettingsStore::new(path.clone()).unwrap();
        assert!(!reloaded2.contains("widget.fps"));
        assert!(reloaded2.contains("widget.pinned"));

        let _ = std::fs::remove_file(&path);
    }
}

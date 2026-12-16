//! Next-Gen Windows Desktop Customization Platform - Theme Engine Crate
//!
//! Provides dynamic theme token resolution driven by declarative `theme.json` files
//! supporting colors, fonts, icons, widgets, layouts, and animations—with live Hot Reloading without host restart.

pub mod accessibility;
pub mod dynamic_color;
pub mod hot_reload;
pub mod material;
pub mod motion;
pub mod resolver;
pub mod schema;
pub mod tokens;
pub mod typography;

pub use accessibility::{AccessibilityConfig, AccessibilityEngine};
pub use dynamic_color::{DynamicColorEngine, DynamicPalette};
pub use hot_reload::ThemeWatcher;
pub use material::{MaterialContext, MaterialEngine, MaterialSpec, MaterialType};
pub use motion::{MotionEngine, MotionLevel, MotionSpec};
pub use resolver::{DynamicThemeStore, ThemeBenchmark, ThemeResolver};
pub use schema::{AnimationConfig, FontConfig, LayoutConfig, ThemeMetadata, ThemeSchema};
pub use tokens::DesignTokens;
pub use typography::{TypographyEngine, TypographyRole, TypographySpec};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Represents a changed, added, or removed color token between two `ThemeSchema` revisions (`FR-005`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenDiff {
    pub key: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

pub struct ThemeManager {
    store: DynamicThemeStore,
}

impl ThemeManager {
    pub fn new() -> Self {
        Self {
            store: DynamicThemeStore::default(),
        }
    }

    pub fn set_mode(&mut self, mode: SystemThemeMode) {
        let mut schema = ThemeSchema::default();
        match mode {
            SystemThemeMode::Dark => {
                schema.colors.insert("theme.background".into(), "#1E1E1EE6".into());
                schema.colors.insert("theme.text_primary".into(), "#FFFFFF".into());
            }
            SystemThemeMode::Light => {
                schema.colors.insert("theme.background".into(), "#F5F5F5E6".into());
                schema.colors.insert("theme.text_primary".into(), "#0F0F0F".into());
            }
        }
        self.store.hot_swap_schema(schema);
    }

    pub fn store(&self) -> DynamicThemeStore {
        self.store.clone()
    }

    /// Exports the active `ThemeSchema` as formatted JSON (`FR-005`).
    pub fn export_json(&self) -> anyhow::Result<String> {
        let schema = self.store.snapshot_schema();
        Ok(serde_json::to_string_pretty(&schema)?)
    }

    /// Imports a JSON `ThemeSchema` and atomically swaps it into the store (`FR-005`).
    pub fn import_json(&mut self, json: &str) -> anyhow::Result<()> {
        let schema: ThemeSchema = serde_json::from_str(json)?;
        self.store.hot_swap_schema(schema);
        Ok(())
    }

    /// Computes sorted color token differences between two `ThemeSchema` instances (`FR-005`).
    pub fn diff_tokens(a: &ThemeSchema, b: &ThemeSchema) -> Vec<TokenDiff> {
        let mut keys: std::collections::BTreeSet<String> = a.colors.keys().cloned().collect();
        keys.extend(b.colors.keys().cloned());

        let mut diffs = Vec::new();
        for key in keys {
            let va = a.colors.get(&key).cloned();
            let vb = b.colors.get(&key).cloned();
            if va != vb {
                diffs.push(TokenDiff {
                    key,
                    before: va,
                    after: vb,
                });
            }
        }
        diffs
    }
}

impl Default for ThemeManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fr005_theme_export_import_and_token_diff() {
        let mut mgr = ThemeManager::new();
        mgr.set_mode(SystemThemeMode::Dark);
        let exported = mgr.export_json().unwrap();
        assert!(exported.contains("#1E1E1EE6"));

        let mut light_mgr = ThemeManager::new();
        light_mgr.set_mode(SystemThemeMode::Light);
        let light_schema = light_mgr.store().snapshot_schema();

        let diffs = ThemeManager::diff_tokens(&mgr.store().snapshot_schema(), &light_schema);
        assert!(diffs.iter().any(|d| d.key == "theme.background"));

        mgr.import_json(&light_mgr.export_json().unwrap()).unwrap();
        assert_eq!(mgr.store().resolve_color("theme.background"), "#F5F5F5E6");
    }
}

//! Quick Notes & Command Pad Widget (`aether.plugin.quick_notes`).
//!
//! Lightweight pinned checklist and command scratchpad with atomic disk persistence
//! via `widget_sdk::FileSettingsStore` and `BatchRenderCanvas` rendering.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use theme_engine::MaterialSpec;
use tracing::{debug, info};
use widget_sdk::{
    BatchRenderCanvas, Color, ContrastGuard, FileSettingsStore, PerformanceBudget, RectF,
    RenderCanvas, RenderEffect, SettingValue, SettingsStore, TickContext, WidgetLifecycle,
    WidgetState,
};

/// Single checklist note item stored in QuickNotesWidget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: u64,
    pub text: String,
    pub done: bool,
    pub pinned: bool,
}

/// Interactive desktop notes and command scratchpad widget.
pub struct QuickNotesWidget {
    state: WidgetState,
    notes: Vec<NoteItem>,
    next_id: u64,
    material: MaterialSpec,
    budget: PerformanceBudget,
    tick_count: u64,
}

impl QuickNotesWidget {
    const STORAGE_KEY: &'static str = "quick_notes.items";

    pub fn new() -> Self {
        Self {
            state: WidgetState::Unloaded,
            notes: vec![NoteItem {
                id: 1,
                text: "Review workstation telemetry alerts".to_string(),
                done: false,
                pinned: true,
            }],
            next_id: 2,
            material: MaterialSpec::default(),
            budget: PerformanceBudget::default(),
            tick_count: 0,
        }
    }

    pub fn material(&self) -> &MaterialSpec {
        &self.material
    }

    pub fn budget(&self) -> &PerformanceBudget {
        &self.budget
    }

    /// Returns all notes ordered with pinned items first.
    pub fn ordered_notes(&self) -> Vec<&NoteItem> {
        let mut list: Vec<&NoteItem> = self.notes.iter().collect();
        list.sort_by_key(|n| (!n.pinned, n.done, n.id));
        list
    }

    /// Appends a new note and returns its assigned ID.
    pub fn add_note(&mut self, text: impl Into<String>, pinned: bool) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.notes.push(NoteItem {
            id,
            text: text.into(),
            done: false,
            pinned,
        });
        id
    }

    /// Toggles completion state for a note by ID. Returns true if found.
    pub fn toggle_done(&mut self, id: u64) -> bool {
        if let Some(item) = self.notes.iter_mut().find(|n| n.id == id) {
            item.done = !item.done;
            true
        } else {
            false
        }
    }

    /// Toggles pinned state for a note by ID. Returns true if found.
    pub fn toggle_pin(&mut self, id: u64) -> bool {
        if let Some(item) = self.notes.iter_mut().find(|n| n.id == id) {
            item.pinned = !item.pinned;
            true
        } else {
            false
        }
    }

    /// Removes a note by ID. Returns true if removed.
    pub fn remove_note(&mut self, id: u64) -> bool {
        let before = self.notes.len();
        self.notes.retain(|n| n.id != id);
        self.notes.len() < before
    }

    /// Atomically persists notes to a `FileSettingsStore`.
    pub fn save_to_store(&self, path: &Path) -> Result<()> {
        let mut store = FileSettingsStore::new(path.to_path_buf())?;
        let json = serde_json::to_string(&self.notes)?;
        store.set(Self::STORAGE_KEY, SettingValue::String(json))
    }

    /// Restores notes from an on-disk `FileSettingsStore`.
    pub fn load_from_store(&mut self, path: &Path) -> Result<usize> {
        let store = FileSettingsStore::new(path.to_path_buf())?;
        if let Some(SettingValue::String(json)) = store.get(Self::STORAGE_KEY) {
            let loaded: Vec<NoteItem> = serde_json::from_str(&json)?;
            self.next_id = loaded.iter().map(|n| n.id).max().unwrap_or(0) + 1;
            self.notes = loaded;
        }
        Ok(self.notes.len())
    }

    /// Emits Direct2D draw commands for the checklist card.
    pub fn render_canvas(&self) -> BatchRenderCanvas {
        let mut canvas = BatchRenderCanvas::new();
        let bg = Color::rgba(0.10, 0.11, 0.15, 0.92);
        let accent = Color::rgba(0.35, 0.80, 0.65, 1.0);
        let fg = ContrastGuard::ensure_legible_fg(&Color::rgba(0.95, 0.96, 0.98, 1.0), &bg);

        let bounds = RectF::new(0.0, 0.0, 340.0, 240.0);
        canvas.draw_effect(RenderEffect::GaussianBlur { radius: 18.0 }, bounds);
        canvas.draw_rect(bounds, bg, 12.0);
        canvas.draw_rect(RectF::new(14.0, 40.0, 312.0, 1.0), accent, 0.0);

        let header = format!("QUICK NOTES ({})", self.notes.len());
        canvas.draw_text(
            &header,
            "Segoe UI Variable",
            14.0,
            RectF::new(16.0, 12.0, 308.0, 22.0),
            fg,
        );

        for (idx, item) in self.ordered_notes().into_iter().take(5).enumerate() {
            let y = 52.0 + (idx as f32) * 32.0;
            let prefix = match (item.pinned, item.done) {
                (true, true) => "[*][x]",
                (true, false) => "[*][ ]",
                (false, true) => "[x]",
                (false, false) => "[ ]",
            };
            let line = format!("{prefix} {}", item.text);
            canvas.draw_text(
                &line,
                "Segoe UI Variable",
                12.0,
                RectF::new(16.0, y, 308.0, 24.0),
                if item.done {
                    Color::rgba(0.65, 0.68, 0.75, 0.8)
                } else {
                    fg
                },
            );
        }

        canvas
    }
}

impl Default for QuickNotesWidget {
    fn default() -> Self {
        Self::new()
    }
}

impl WidgetLifecycle for QuickNotesWidget {
    fn on_load(&mut self) -> Result<()> {
        self.state = WidgetState::Loaded;
        info!("QuickNotesWidget loaded");
        Ok(())
    }

    fn on_mount(&mut self) -> Result<()> {
        self.state = WidgetState::Mounted;
        info!("QuickNotesWidget mounted");
        Ok(())
    }

    fn on_update(&mut self, _ctx: &TickContext) -> Result<()> {
        self.tick_count += 1;
        let canvas = self.render_canvas();
        debug!(
            tick = self.tick_count,
            notes = self.notes.len(),
            cmds = canvas.commands().len(),
            "QuickNotesWidget updated"
        );
        Ok(())
    }

    fn on_unmount(&mut self) -> Result<()> {
        self.state = WidgetState::Unmounted;
        Ok(())
    }

    fn on_unload(&mut self) -> Result<()> {
        self.state = WidgetState::Unloaded;
        Ok(())
    }

    fn state(&self) -> WidgetState {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quick_notes_widget_lifecycle() {
        let mut widget = QuickNotesWidget::new();
        assert_eq!(widget.state(), WidgetState::Unloaded);

        widget.on_load().unwrap();
        assert_eq!(widget.state(), WidgetState::Loaded);

        widget.on_mount().unwrap();
        assert_eq!(widget.state(), WidgetState::Mounted);

        widget
            .on_update(&TickContext {
                timestamp_ms: 1_000,
                delta_time_ms: 1000.0,
                frame_index: 1,
            })
            .unwrap();

        widget.on_unmount().unwrap();
        assert_eq!(widget.state(), WidgetState::Unmounted);

        widget.on_unload().unwrap();
        assert_eq!(widget.state(), WidgetState::Unloaded);
    }

    #[test]
    fn test_quick_notes_crud_and_pin_sorting() {
        let mut widget = QuickNotesWidget::new();
        let id2 = widget.add_note("Run cargo check", false);
        let id3 = widget.add_note("Deploy installer", true);

        let ordered = widget.ordered_notes();
        assert_eq!(ordered.len(), 3);
        assert!(ordered[0].pinned);
        assert!(ordered[1].pinned);
        assert!(!ordered[2].pinned);

        assert!(widget.toggle_done(id2));
        assert!(widget.toggle_pin(id3));
        assert!(widget.remove_note(id2));
        assert_eq!(widget.ordered_notes().len(), 2);
    }

    #[test]
    fn test_quick_notes_file_settings_persistence() {
        let dir = tempfile::tempdir().unwrap();
        let store_path = dir.path().join("quick_notes.json");

        let mut writer = QuickNotesWidget::new();
        writer.add_note("Persist across reboot", true);
        writer.save_to_store(&store_path).unwrap();

        let mut reader = QuickNotesWidget::new();
        let count = reader.load_from_store(&store_path).unwrap();
        assert_eq!(count, 2);
        assert!(reader
            .ordered_notes()
            .iter()
            .any(|n| n.text == "Persist across reboot"));
    }

    #[test]
    fn test_quick_notes_draw_commands() {
        let mut widget = QuickNotesWidget::new();
        widget.add_note("Check Direct2D frame pacing", false);
        let canvas = widget.render_canvas();
        assert!(canvas.commands().len() >= 5);
    }
}

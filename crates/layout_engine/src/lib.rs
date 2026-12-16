pub mod position_store;
pub use position_store::{WidgetPositionSpec, WidgetPositionStore};

use taffy::prelude::*;
use widget_parser::WidgetManifest;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputedBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Grid snapping and non-overlapping layout placement solver (`FR-003`).
pub struct GridSnapAligner;

impl GridSnapAligner {
    /// Snaps `(x, y)` coordinates to the nearest grid increment `grid_px`.
    pub fn snap_to_grid(x: f32, y: f32, grid_px: f32) -> (f32, f32) {
        let g = grid_px.max(1.0);
        ((x / g).round() * g, (y / g).round() * g)
    }

    fn overlaps(a: &ComputedBounds, b: &ComputedBounds) -> bool {
        a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y
    }

    /// Snaps `candidate` onto `grid_px` and scans row-major grid cells within `[canvas_w, canvas_h]`
    /// to resolve collisions against `existing` widget rectangles.
    pub fn resolve_overlap(
        candidate: ComputedBounds,
        existing: &[ComputedBounds],
        canvas_w: f32,
        canvas_h: f32,
        grid_px: f32,
    ) -> ComputedBounds {
        let g = grid_px.max(1.0);
        let (sx, sy) = Self::snap_to_grid(candidate.x.max(0.0), candidate.y.max(0.0), g);
        let initial = ComputedBounds {
            x: sx,
            y: sy,
            ..candidate
        };
        if existing.iter().all(|b| !Self::overlaps(&initial, b)) {
            return initial;
        }

        let max_x = (canvas_w - candidate.width).max(0.0);
        let max_y = (canvas_h - candidate.height).max(0.0);

        let mut y = sy;
        while y <= max_y {
            let mut x = 0.0;
            while x <= max_x {
                let probe = ComputedBounds {
                    x,
                    y,
                    ..candidate
                };
                if existing.iter().all(|b| !Self::overlaps(&probe, b)) {
                    return probe;
                }
                x += g;
            }
            y += g;
        }

        initial
    }
}

pub struct WidgetLayoutSolver {
    taffy: TaffyTree<()>,
}

impl WidgetLayoutSolver {
    pub fn new() -> Self {
        Self {
            taffy: TaffyTree::new(),
        }
    }

    /// Solves flexbox layout coordinates for a widget manifest given container DPI scale
    pub fn solve_layout(&mut self, manifest: &WidgetManifest, scale_factor: f32) -> Result<ComputedBounds, String> {
        let scaled_width = manifest.layout.width * scale_factor;
        let scaled_height = manifest.layout.height * scale_factor;

        let style = Style {
            size: Size {
                width: Dimension::Length(scaled_width),
                height: Dimension::Length(scaled_height),
            },
            flex_direction: FlexDirection::Column,
            ..Default::default()
        };

        let root_node = self.taffy.new_leaf(style).map_err(|e| e.to_string())?;

        self.taffy
            .compute_layout(
                root_node,
                Size {
                    width: AvailableSpace::Definite(scaled_width),
                    height: AvailableSpace::Definite(scaled_height),
                },
            )
            .map_err(|e| e.to_string())?;

        let layout = self.taffy.layout(root_node).map_err(|e| e.to_string())?;

        Ok(ComputedBounds {
            x: layout.location.x,
            y: layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        })
    }
}

impl Default for WidgetLayoutSolver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_solve_layout() {
        let manifest_str = r#"
            [metadata]
            id = "test_widget"
            name = "Test Widget"
            author = "Test Author"
            version = "1.0.0"
            update_interval_ms = 1000

            [layout]
            width = 300.0
            height = 150.0

            [[elements]]
            id = "elem1"
            element_type = "text"
        "#;

        let manifest: WidgetManifest = toml::from_str(manifest_str).unwrap();
        let mut solver = WidgetLayoutSolver::new();
        let bounds = solver.solve_layout(&manifest, 1.0).unwrap();

        assert_eq!(bounds.width, 300.0);
        assert_eq!(bounds.height, 150.0);
    }

    #[test]
    fn test_fr003_grid_snap_and_overlap_resolution() {
        assert_eq!(GridSnapAligner::snap_to_grid(13.0, 29.0, 16.0), (16.0, 32.0));

        let existing = vec![ComputedBounds {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 150.0,
        }];
        let candidate = ComputedBounds {
            x: 10.0,
            y: 12.0,
            width: 200.0,
            height: 150.0,
        };
        let resolved = GridSnapAligner::resolve_overlap(candidate, &existing, 1920.0, 1080.0, 16.0);
        assert!(resolved.x >= 200.0 || resolved.y >= 150.0);
        assert_eq!(resolved.x % 16.0, 0.0);
        assert_eq!(resolved.y % 16.0, 0.0);
    }
}

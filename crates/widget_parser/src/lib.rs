use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod declarative;

pub use declarative::{DeclarativeBinding, DeclarativeWidgetSpec};

#[derive(Error, Debug)]
pub enum ParserError {
    #[error("Failed to parse widget TOML manifest: {0}")]
    TomlError(#[from] toml::de::Error),
    #[error("Invalid manifest schema: {0}")]
    InvalidSchema(String),
}

/// Declarative Widget Schema Manifest definition (TOML)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetManifest {
    pub metadata: WidgetMetadata,
    pub layout: LayoutSpec,
    pub elements: Vec<WidgetElement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetMetadata {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub update_interval_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutSpec {
    pub width: f32,
    pub height: f32,
    pub flex_direction: Option<String>,
    pub padding: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetElement {
    pub id: String,
    pub element_type: String, // "text", "progress_bar", "graph", "image"
    pub binding: Option<String>, // e.g. "sys.cpu_usage"
    pub font_size: Option<f32>,
    pub color_token: Option<String>, // e.g. "theme.accent"
}

impl WidgetManifest {
    pub fn parse_toml(content: &str) -> Result<Self, ParserError> {
        let manifest: WidgetManifest = toml::from_str(content)?;
        if manifest.metadata.id.is_empty() {
            return Err(ParserError::InvalidSchema(
                "Widget ID cannot be empty".into(),
            ));
        }
        Ok(manifest)
    }

    /// Strict structural & semantic validation (`FR-002`): validates SemVer version, layout bounds
    /// (`16.0..=7680.0`), minimum `update_interval_ms >= 10`, known `element_type` variants, and unique element IDs.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();

        if self.metadata.id.trim().is_empty() {
            errors.push("metadata.id must not be empty".to_string());
        }

        let ver_parts: Vec<&str> = self.metadata.version.split('.').collect();
        if ver_parts.len() != 3 || ver_parts.iter().any(|p| p.parse::<u32>().is_err()) {
            errors.push(format!(
                "metadata.version '{}' must follow SemVer major.minor.patch",
                self.metadata.version
            ));
        }

        if self.metadata.update_interval_ms < 10 {
            errors.push(format!(
                "metadata.update_interval_ms ({}) must be >= 10 ms",
                self.metadata.update_interval_ms
            ));
        }

        if !(16.0..=7680.0).contains(&self.layout.width)
            || !(16.0..=7680.0).contains(&self.layout.height)
        {
            errors.push(format!(
                "layout dimensions ({}x{}) out of allowed 16..=7680 range",
                self.layout.width, self.layout.height
            ));
        }

        const VALID_TYPES: [&str; 6] = [
            "text",
            "progress_bar",
            "graph",
            "image",
            "canvas",
            "sparkline",
        ];
        let mut seen_ids = std::collections::HashSet::new();
        for elem in &self.elements {
            if elem.id.trim().is_empty() {
                errors.push("element.id must not be empty".to_string());
            } else if !seen_ids.insert(elem.id.clone()) {
                errors.push(format!("duplicate element.id '{}'", elem.id));
            }
            if !VALID_TYPES.contains(&elem.element_type.as_str()) {
                errors.push(format!(
                    "unsupported element_type '{}' on element '{}'",
                    elem.element_type, elem.id
                ));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_manifest_parsing() {
        let toml_str = r#"
            [metadata]
            id = "widget.sys.cpu"
            name = "CPU Usage Widget"
            author = "SystemTeam"
            version = "1.0.0"
            update_interval_ms = 1000

            [layout]
            width = 300.0
            height = 150.0
            padding = 10.0

            [[elements]]
            id = "cpu_label"
            element_type = "text"
            binding = "sys.cpu_usage"
            font_size = 14.0
            color_token = "theme.text_primary"
        "#;

        let manifest = WidgetManifest::parse_toml(toml_str).unwrap();
        assert_eq!(manifest.metadata.id, "widget.sys.cpu");
        assert_eq!(manifest.elements.len(), 1);
        assert_eq!(
            manifest.elements[0].binding.as_deref(),
            Some("sys.cpu_usage")
        );
    }

    #[test]
    fn test_empty_id_manifest_rejection() {
        let toml_str = r#"
            [metadata]
            id = ""
            name = "Invalid Widget"
            author = "Unknown"
            version = "1.0.0"
            update_interval_ms = 1000

            [layout]
            width = 100.0
            height = 100.0
            flex_direction = "column"
            padding = 10.0

            [[elements]]
            id = "elem1"
            element_type = "text"
        "#;

        let err = WidgetManifest::parse_toml(toml_str).unwrap_err();
        assert!(matches!(err, ParserError::InvalidSchema(_)));
    }

    #[test]
    fn test_fr002_manifest_strict_validation_catches_errors() {
        let valid_manifest = WidgetManifest {
            metadata: WidgetMetadata {
                id: "com.aether.valid".to_string(),
                name: "Valid".to_string(),
                author: "Aether".to_string(),
                version: "1.2.3".to_string(),
                update_interval_ms: 16,
            },
            layout: LayoutSpec {
                width: 300.0,
                height: 180.0,
                flex_direction: None,
                padding: None,
            },
            elements: vec![WidgetElement {
                id: "el1".to_string(),
                element_type: "text".to_string(),
                binding: None,
                font_size: Some(14.0),
                color_token: None,
            }],
        };
        assert!(valid_manifest.validate().is_ok());

        let invalid_manifest = WidgetManifest {
            metadata: WidgetMetadata {
                id: "com.aether.bad".to_string(),
                name: "Bad".to_string(),
                author: "Aether".to_string(),
                version: "1.x".to_string(),
                update_interval_ms: 2,
            },
            layout: LayoutSpec {
                width: 8.0,
                height: 9000.0,
                flex_direction: None,
                padding: None,
            },
            elements: vec![
                WidgetElement {
                    id: "dup".to_string(),
                    element_type: "unknown_gadget".to_string(),
                    binding: None,
                    font_size: None,
                    color_token: None,
                },
                WidgetElement {
                    id: "dup".to_string(),
                    element_type: "text".to_string(),
                    binding: None,
                    font_size: None,
                    color_token: None,
                },
            ],
        };
        let errs = invalid_manifest.validate().unwrap_err();
        assert!(errs.len() >= 5, "Expected at least 5 validation errors, got {:?}", errs);
    }
}

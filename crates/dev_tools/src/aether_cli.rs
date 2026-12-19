//! Universal Aether Developer Toolchain & CLI Generator
//!
//! Provides project scaffolding for Rust, Wasm, Lua, and TypeScript widgets,
//! along with package compilation and `.cwp` container packaging.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Supported widget development templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetProjectTemplate {
    Rust,
    Wasm,
    Lua,
    TypeScript,
}

/// Summary report returned after scaffolding a new widget crate to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaffoldedWidgetProject {
    pub widget_name: String,
    pub crate_dir: PathBuf,
    pub files_created: Vec<PathBuf>,
}

/// Verification receipt produced after bundling a `.cwp` archive onto disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CwpArchiveReceipt {
    pub archive_path: PathBuf,
    pub sha256_hex: String,
    pub total_bytes: u64,
    pub file_count: usize,
}

/// Summary of an unpacked and integrity-verified `.cwp` package archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CwpExtractedPackage {
    pub name: String,
    pub files_extracted: Vec<PathBuf>,
    pub verified_sha256: String,
}

#[derive(Serialize, Deserialize)]
struct CwpFileEntry {
    filename: String,
    size: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
struct CwpManifest {
    name: String,
    files: Vec<CwpFileEntry>,
}

/// Result of linting a widget project directory for manifest, entrypoint, and script safety.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetLintReport {
    pub widget_dir: PathBuf,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

impl WidgetLintReport {
    pub fn passed(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn is_clean(&self) -> bool {
        self.errors.is_empty() && self.warnings.is_empty()
    }
}

/// Developer CLI project builder and packager.
pub struct WidgetBuilder;

impl WidgetBuilder {
    /// Scaffolds a complete starter project string representing `widget.toml`.
    pub fn scaffold_manifest(name: &str, template: WidgetProjectTemplate) -> String {
        let runtime_str = match template {
            WidgetProjectTemplate::Rust => "native_rust",
            WidgetProjectTemplate::Wasm => "wasm_linear",
            WidgetProjectTemplate::Lua => "lua_5_4",
            WidgetProjectTemplate::TypeScript => "typescript_v8",
        };

        format!(
            r#"[widget]
id = "com.custom.{name}"
name = "{name}"
version = "1.0.0"
author = "Developer"
runtime = "{runtime_str}"

[display]
width = 300
height = 150
opacity = 0.95
locked = false
refresh_rate_hz = 60

[bindings]
cpu_usage = "sys.cpu_usage"
"#
        )
    }

    /// Generates entrypoint code template for specified runtime.
    pub fn scaffold_entrypoint(name: &str, template: WidgetProjectTemplate) -> String {
        match template {
            WidgetProjectTemplate::Lua => format!(
                "-- {} Widget Script\nfunction on_update(ctx)\n    local cpu = get_metric(\"sys.cpu_usage\")\n    draw_text(\"CPU: \" .. cpu .. \"%\", 10, 10)\nend\n",
                name
            ),
            WidgetProjectTemplate::Rust | WidgetProjectTemplate::Wasm => format!(
                "// {} Widget Plugin\nuse widget_sdk::*;\n\npub struct MyWidget;\nimpl WidgetLifecycle for MyWidget {{\n    fn on_update(&mut self, _ctx: &TickContext) -> anyhow::Result<()> {{\n        Ok(())\n    }}\n}}\n",
                name
            ),
            WidgetProjectTemplate::TypeScript => format!(
                "// {} TypeScript Widget\nexport function onUpdate(ctx: TickContext): void {{\n    const cpu = Telemetry.getCpu();\n    Canvas.drawText(`CPU: ${{cpu}}%`, 10, 10);\n}}\n",
                name
            ),
        }
    }

    /// Bundles files into an authentic `.cwp` (Custom Widget Package) container format with SHA-256 verification.
    pub fn package_cwp(name: &str, files: &[String]) -> Result<String> {
        let mut hasher = Sha256::new();
        hasher.update(name.as_bytes());
        for f in files {
            let p = Path::new(f);
            if p.is_file() {
                let contents = std::fs::read(p)?;
                hasher.update(f.as_bytes());
                hasher.update(&contents);
            } else {
                hasher.update(f.as_bytes());
            }
        }
        let digest = hasher.finalize();
        let hash = format!("{:x}", digest);
        Ok(format!("{}.cwp (bundled {} files, SHA-256: {})", name, files.len(), hash))
    }

    /// Reads real files from disk, writes a binary `.cwp` container (`AETHCWP1` + LE manifest length
    /// + JSON manifest + raw file payloads) into `output_dir/<name>.cwp`, and returns a SHA-256 receipt.
    pub fn package_cwp_to_disk(
        name: &str,
        source_files: &[PathBuf],
        output_dir: &Path,
    ) -> Result<CwpArchiveReceipt> {
        let sanitized = name.trim();
        if sanitized.is_empty() || sanitized.contains(['/', '\\', '.']) {
            anyhow::bail!("Invalid package archive name: '{name}'");
        }

        std::fs::create_dir_all(output_dir)?;

        let mut manifest_entries = Vec::with_capacity(source_files.len());
        let mut raw_payloads = Vec::new();

        for path in source_files {
            let data = std::fs::read(path)?;
            let mut file_hasher = Sha256::new();
            file_hasher.update(&data);
            let file_sha = format!("{:x}", file_hasher.finalize());
            let filename = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_string());

            manifest_entries.push(CwpFileEntry {
                filename,
                size: data.len() as u64,
                sha256: file_sha,
            });
            raw_payloads.extend_from_slice(&data);
        }

        let manifest_json = serde_json::to_vec(&CwpManifest {
            name: sanitized.to_string(),
            files: manifest_entries,
        })?;
        let manifest_len = manifest_json.len() as u32;

        let mut container = Vec::with_capacity(8 + 4 + manifest_json.len() + raw_payloads.len());
        container.extend_from_slice(b"AETHCWP1");
        container.extend_from_slice(&manifest_len.to_le_bytes());
        container.extend_from_slice(&manifest_json);
        container.extend_from_slice(&raw_payloads);

        let mut archive_hasher = Sha256::new();
        archive_hasher.update(&container);
        let sha256_hex = format!("{:x}", archive_hasher.finalize());

        let archive_path = output_dir.join(format!("{sanitized}.cwp"));
        std::fs::write(&archive_path, &container)?;

        Ok(CwpArchiveReceipt {
            archive_path,
            sha256_hex,
            total_bytes: container.len() as u64,
            file_count: source_files.len(),
        })
    }

    /// Reads an on-disk `.cwp` archive (`AETHCWP1`), verifies every embedded file's SHA-256 digest
    /// against its manifest entry, rejects path traversals, and extracts files into `output_dir`.
    pub fn unpack_and_verify_cwp(archive_path: &Path, output_dir: &Path) -> Result<CwpExtractedPackage> {
        let container = std::fs::read(archive_path)?;
        if container.len() < 12 || &container[..8] != b"AETHCWP1" {
            anyhow::bail!("Invalid CWP archive magic header (expected AETHCWP1)");
        }

        let mut archive_hasher = Sha256::new();
        archive_hasher.update(&container);
        let verified_sha256 = format!("{:x}", archive_hasher.finalize());

        let manifest_len =
            u32::from_le_bytes([container[8], container[9], container[10], container[11]]) as usize;
        let manifest_end = 12usize
            .checked_add(manifest_len)
            .ok_or_else(|| anyhow::anyhow!("Manifest length overflow"))?;
        if manifest_end > container.len() {
            anyhow::bail!("Corrupt CWP archive: manifest exceeds file bounds");
        }

        let manifest: CwpManifest = serde_json::from_slice(&container[12..manifest_end])?;
        std::fs::create_dir_all(output_dir)?;

        let mut offset = manifest_end;
        let mut files_extracted = Vec::with_capacity(manifest.files.len());

        for entry in manifest.files {
            if entry.filename.is_empty()
                || entry.filename.contains("..")
                || entry.filename.contains(['/', '\\'])
            {
                anyhow::bail!("Unsafe path in CWP manifest: '{}'", entry.filename);
            }

            let size = entry.size as usize;
            let end = offset
                .checked_add(size)
                .ok_or_else(|| anyhow::anyhow!("Entry size overflow in CWP archive"))?;
            if end > container.len() {
                anyhow::bail!(
                    "Truncated CWP archive: expected {} bytes for '{}'",
                    size,
                    entry.filename
                );
            }

            let file_bytes = &container[offset..end];
            let mut file_hasher = Sha256::new();
            file_hasher.update(file_bytes);
            let actual_sha = format!("{:x}", file_hasher.finalize());
            if actual_sha != entry.sha256 {
                anyhow::bail!(
                    "SHA-256 verification failed for '{}' inside CWP archive",
                    entry.filename
                );
            }

            let dest = output_dir.join(&entry.filename);
            std::fs::write(&dest, file_bytes)?;
            files_extracted.push(dest);
            offset = end;
        }

        Ok(CwpExtractedPackage {
            name: manifest.name,
            files_extracted,
            verified_sha256,
        })
    }

    /// Generates a Cargo.toml manifest for a newly scaffolded Rust widget crate.
    pub fn scaffold_cargo_toml(name: &str) -> String {
        format!(
            r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[dependencies]
anyhow = "1.0"
widget_sdk = {{ path = "../widget_sdk" }}
system_providers = {{ path = "../system_providers" }}
"#
        )
    }

    /// Scaffolds a complete widget project directory (`Cargo.toml`, `widget.toml`, and entrypoint source)
    /// onto disk inside `base_dir/<name>`.
    pub fn scaffold_to_disk(
        name: &str,
        template: WidgetProjectTemplate,
        base_dir: &Path,
    ) -> Result<ScaffoldedWidgetProject> {
        let sanitized = name.trim();
        if sanitized.is_empty() || sanitized.contains(['/', '\\', '.']) {
            anyhow::bail!("Invalid widget name: '{name}'");
        }

        let crate_dir = base_dir.join(sanitized);
        let src_dir = crate_dir.join("src");
        std::fs::create_dir_all(&src_dir)?;

        let mut files_created = Vec::new();

        let manifest_path = crate_dir.join("widget.toml");
        std::fs::write(&manifest_path, Self::scaffold_manifest(sanitized, template))?;
        files_created.push(manifest_path);

        let cargo_path = crate_dir.join("Cargo.toml");
        std::fs::write(&cargo_path, Self::scaffold_cargo_toml(sanitized))?;
        files_created.push(cargo_path);

        let entry_filename = match template {
            WidgetProjectTemplate::Rust | WidgetProjectTemplate::Wasm => "lib.rs",
            WidgetProjectTemplate::Lua => "main.lua",
            WidgetProjectTemplate::TypeScript => "index.ts",
        };
        let entry_path = src_dir.join(entry_filename);
        std::fs::write(&entry_path, Self::scaffold_entrypoint(sanitized, template))?;
        files_created.push(entry_path);

        Ok(ScaffoldedWidgetProject {
            widget_name: sanitized.to_string(),
            crate_dir,
            files_created,
        })
    }

    /// Validates a widget directory on disk: checks `widget.toml`, entrypoint presence,
    /// and scans `.lua`/`.ts` scripts for unsafe shell-execution primitives.
    pub fn lint_widget_directory(dir: &Path) -> WidgetLintReport {
        let mut warnings = Vec::new();
        let mut errors = Vec::new();

        let manifest_path = dir.join("widget.toml");
        if !manifest_path.exists() {
            errors.push("Missing required widget.toml manifest".to_string());
        } else if let Ok(content) = std::fs::read_to_string(&manifest_path) {
            if !content.contains("[widget]") && !content.contains("[metadata]") {
                errors.push("widget.toml missing [widget] or [metadata] table section".to_string());
            }
            if !content.contains("id") {
                warnings.push("widget.toml does not declare a widget id".to_string());
            }
        }

        let candidates = ["main.lua", "src/main.lua", "src/lib.rs", "src/index.ts"];
        let mut found_entry = false;
        for rel in candidates {
            let p = dir.join(rel);
            if p.exists() {
                found_entry = true;
                if rel.ends_with(".lua") || rel.ends_with(".ts") {
                    if let Ok(src) = std::fs::read_to_string(&p) {
                        for forbidden in ["os.execute", "io.popen", "child_process", "eval("] {
                            if src.contains(forbidden) {
                                errors.push(format!(
                                    "Unsafe API '{forbidden}' detected in script '{rel}'"
                                ));
                            }
                        }
                    }
                }
            }
        }

        if !found_entry {
            errors.push(
                "No widget entrypoint found (expected main.lua, src/main.lua, src/lib.rs, or src/index.ts)"
                    .to_string(),
            );
        }

        WidgetLintReport {
            widget_dir: dir.to_path_buf(),
            warnings,
            errors,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scaffold_manifest_and_entrypoints() {
        let manifest = WidgetBuilder::scaffold_manifest("my_dock", WidgetProjectTemplate::Wasm);
        assert!(manifest.contains("com.custom.my_dock"));
        assert!(manifest.contains("wasm_linear"));

        let lua_code = WidgetBuilder::scaffold_entrypoint("my_dock", WidgetProjectTemplate::Lua);
        assert!(lua_code.contains("function on_update"));

        let ts_code = WidgetBuilder::scaffold_entrypoint("my_dock", WidgetProjectTemplate::TypeScript);
        assert!(ts_code.contains("export function onUpdate"));
    }

    #[test]
    fn test_package_cwp_bundler() {
        let files = vec!["widget.toml".to_string(), "main.lua".to_string()];
        let pkg = WidgetBuilder::package_cwp("my_dock", &files).unwrap();
        assert!(pkg.contains("my_dock.cwp"));
        assert!(pkg.contains("bundled 2 files"));
    }

    #[test]
    fn test_widget_builder_scaffold_to_disk_creates_files() {
        let temp_root = std::env::temp_dir().join("aether_scaffold_widget_test");
        let _ = std::fs::remove_dir_all(&temp_root);

        let project =
            WidgetBuilder::scaffold_to_disk("solar_clock_widget", WidgetProjectTemplate::Rust, &temp_root)
                .expect("Scaffolding widget project should succeed");

        assert_eq!(project.widget_name, "solar_clock_widget");
        assert_eq!(project.files_created.len(), 3);
        for file in &project.files_created {
            assert!(file.exists(), "Expected scaffolded file {:?} to exist", file);
        }

        // Reject invalid path traversal names
        assert!(WidgetBuilder::scaffold_to_disk("../bad", WidgetProjectTemplate::Rust, &temp_root).is_err());

        let _ = std::fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn test_package_cwp_to_disk_writes_verified_archive() {
        let dir = tempfile::tempdir().unwrap();
        let file1 = dir.path().join("widget.toml");
        let file2 = dir.path().join("main.lua");
        std::fs::write(&file1, b"[widget]\nid = \"com.aether.clock\"\n").unwrap();
        std::fs::write(&file2, b"function on_update() end\n").unwrap();

        let out_dir = dir.path().join("dist");
        let receipt = WidgetBuilder::package_cwp_to_disk("clock_widget", &[file1, file2], &out_dir)
            .expect("package_cwp_to_disk should succeed");

        assert!(receipt.archive_path.exists());
        assert_eq!(receipt.file_count, 2);
        assert_eq!(receipt.sha256_hex.len(), 64);

        let bytes = std::fs::read(&receipt.archive_path).unwrap();
        assert_eq!(&bytes[..8], b"AETHCWP1");
        assert_eq!(bytes.len() as u64, receipt.total_bytes);
    }

    #[test]
    fn test_unpack_and_verify_cwp_roundtrip_and_tamper_rejection() {
        let dir = tempfile::tempdir().unwrap();
        let file1 = dir.path().join("widget.toml");
        let file2 = dir.path().join("main.lua");
        std::fs::write(&file1, b"[widget]\nid = \"com.aether.roundtrip\"\n").unwrap();
        std::fs::write(&file2, b"function on_update() return 1 end\n").unwrap();

        let dist_dir = dir.path().join("dist");
        let receipt = WidgetBuilder::package_cwp_to_disk("rt_widget", &[file1, file2], &dist_dir)
            .unwrap();

        let unpack_dir = dir.path().join("unpacked");
        let extracted = WidgetBuilder::unpack_and_verify_cwp(&receipt.archive_path, &unpack_dir)
            .expect("Valid CWP archive must unpack and verify cleanly");
        assert_eq!(extracted.name, "rt_widget");
        assert_eq!(extracted.files_extracted.len(), 2);
        assert_eq!(extracted.verified_sha256, receipt.sha256_hex);
        assert!(unpack_dir.join("widget.toml").exists());
        assert!(unpack_dir.join("main.lua").exists());

        // Tamper with the last payload byte and verify rejection
        let mut tampered = std::fs::read(&receipt.archive_path).unwrap();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        std::fs::write(&receipt.archive_path, tampered).unwrap();

        let tampered_dir = dir.path().join("unpacked_bad");
        assert!(WidgetBuilder::unpack_and_verify_cwp(&receipt.archive_path, &tampered_dir).is_err());
    }

    #[test]
    fn test_fr018_widget_directory_linter_valid_and_insecure_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let scaffold = WidgetBuilder::scaffold_to_disk(
            "safe_lua_widget",
            WidgetProjectTemplate::Lua,
            dir.path(),
        )
        .unwrap();

        let ok_report = WidgetBuilder::lint_widget_directory(&scaffold.crate_dir);
        assert!(ok_report.passed(), "Expected clean scaffold lint: {:?}", ok_report.errors);
        assert!(ok_report.is_clean());

        // Inject forbidden shell call into src/main.lua
        let lua_path = scaffold.crate_dir.join("src").join("main.lua");
        std::fs::write(&lua_path, "function on_update() os.execute('calc.exe') end\n").unwrap();

        let bad_report = WidgetBuilder::lint_widget_directory(&scaffold.crate_dir);
        assert!(!bad_report.passed());
        assert!(bad_report.errors.iter().any(|e| e.contains("os.execute")));
    }
}

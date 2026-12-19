use std::path::{Path, PathBuf};
use tracing::{info, warn};

/// Represents a discovered update with version, download URL, and expected hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
    pub sha256_hash: String,
    pub release_notes: String,
}

/// Delta MSIX Auto-Updater Engine.
///
/// Compares the current running version against a release manifest to determine
/// whether an update is available. Signature verification uses SHA-256 hash
/// comparison of the downloaded package against the manifest-declared hash.
pub struct AutoUpdater {
    current_version: String,
    update_manifest_url: String,
    download_dir: PathBuf,
}

impl AutoUpdater {
    /// Creates a new updater for the given current version.
    pub fn new(current_version: &str) -> Self {
        let download_dir = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir())
            .join("Aether")
            .join("updates");
        Self {
            current_version: current_version.to_string(),
            update_manifest_url: "https://api.github.com/repos/MysticsWinner/Aether-custom-widget/releases/latest".to_string(),
            download_dir,
        }
    }

    /// Creates an updater with a custom manifest URL (useful for testing / enterprise).
    pub fn with_manifest_url(current_version: &str, manifest_url: &str) -> Self {
        let mut updater = Self::new(current_version);
        updater.update_manifest_url = manifest_url.to_string();
        updater
    }

    /// Returns the current running version.
    pub fn current_version(&self) -> &str {
        &self.current_version
    }

    /// Returns the configured update manifest URL.
    pub fn manifest_url(&self) -> &str {
        &self.update_manifest_url
    }

    /// Checks for available updates asynchronously without blocking a Tokio runtime.
    pub async fn check_for_updates_async(&self) -> Option<UpdateInfo> {
        info!(
            "Checking for updates (async): current={}, manifest_url='{}'",
            self.current_version, self.update_manifest_url
        );

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .ok()?;

        let resp = match client.get(&self.update_manifest_url).send().await {
            Ok(r) => r,
            Err(e) => {
                warn!("Network error while checking for updates: {}", e);
                return None;
            }
        };

        if !resp.status().is_success() {
            warn!("Update manifest HTTP error: {}", resp.status());
            return None;
        }

        let text = match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                warn!("Failed to read response body from update manifest URL: {}", e);
                return None;
            }
        };

        self.parse_manifest_if_newer(&text)
    }

    fn parse_manifest_if_newer(&self, text: &str) -> Option<UpdateInfo> {
        #[derive(serde::Deserialize)]
        struct Manifest {
            version: String,
            download_url: String,
            sha256_hash: String,
            release_notes: String,
        }
        match serde_json::from_str::<Manifest>(text) {
            Ok(manifest) => {
                if self.is_newer_version(&manifest.version) {
                    info!("Update available: {}", manifest.version);
                    Some(UpdateInfo {
                        version: manifest.version,
                        download_url: manifest.download_url,
                        sha256_hash: manifest.sha256_hash,
                        release_notes: manifest.release_notes,
                    })
                } else {
                    info!("No newer version found.");
                    None
                }
            }
            Err(e) => {
                warn!("Failed to parse update manifest JSON: {}", e);
                None
            }
        }
    }

    /// Checks for available updates synchronously.
    /// Safe to call even from within a Tokio runtime (offloads blocking HTTP to a dedicated OS thread).
    pub fn check_for_updates(&self) -> Option<UpdateInfo> {
        let url = self.update_manifest_url.clone();
        let current = self.current_version.clone();

        let do_fetch = move || -> Option<UpdateInfo> {
            info!("Checking for updates: current={}, manifest_url='{}'", current, url);
            let client = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .ok()?;
            match client.get(&url).send() {
                Ok(resp) if resp.status().is_success() => {
                    let text = resp.text().ok()?;
                    let helper = AutoUpdater::with_manifest_url(&current, &url);
                    helper.parse_manifest_if_newer(&text)
                }
                Ok(resp) => {
                    warn!("Update manifest HTTP error: {}", resp.status());
                    None
                }
                Err(e) => {
                    warn!("Network error while checking for updates: {}", e);
                    None
                }
            }
        };

        if tokio::runtime::Handle::try_current().is_ok() {
            std::thread::spawn(do_fetch).join().ok().flatten()
        } else {
            do_fetch()
        }
    }

    /// Downloads an update package asynchronously into a `.tmp` file, verifies its SHA-256 hash,
    /// and atomically renames it into place. Removes the temp file on any error or hash mismatch.
    pub async fn download_package_async(&self, update: &UpdateInfo) -> anyhow::Result<PathBuf> {
        if !Self::is_valid_sha256_hex(&update.sha256_hash) {
            return Err(anyhow::anyhow!(
                "Invalid expected SHA-256 hash format (must be 64 hex characters)"
            ));
        }

        std::fs::create_dir_all(&self.download_dir)?;
        let file_name = Path::new(&update.download_url)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("update.msix");
        let dest_path = self.download_dir.join(format!("{}_{}", update.version, file_name));
        let tmp_path = self.download_dir.join(format!("{}_{}.tmp", update.version, file_name));

        info!("Downloading update package (async) from '{}' to {:?}", update.download_url, tmp_path);

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()?;

        let response = client
            .get(&update.download_url)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to download update package: {}", e))?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("HTTP error downloading update package: {}", response.status()));
        }

        let bytes = response
            .bytes()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to read update package body: {}", e))?;

        std::fs::write(&tmp_path, &bytes)?;

        if !Self::verify_package_integrity(&tmp_path, &update.sha256_hash) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(anyhow::anyhow!("Integrity check failed: package hash mismatch"));
        }

        std::fs::rename(&tmp_path, &dest_path)?;
        info!("Update package successfully downloaded and verified at {:?}", dest_path);
        Ok(dest_path)
    }

    /// Downloads the update package synchronously into a `.tmp` file, verifies its SHA-256 hash,
    /// and atomically renames it into place. Safe to call even from inside a Tokio runtime.
    pub fn download_package(&self, update: &UpdateInfo) -> anyhow::Result<PathBuf> {
        if !Self::is_valid_sha256_hex(&update.sha256_hash) {
            return Err(anyhow::anyhow!(
                "Invalid expected SHA-256 hash format (must be 64 hex characters)"
            ));
        }

        let download_dir = self.download_dir.clone();
        let update_cloned = update.clone();

        let do_download = move || -> anyhow::Result<PathBuf> {
            std::fs::create_dir_all(&download_dir)?;
            let file_name = Path::new(&update_cloned.download_url)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("update.msix");
            let dest_path = download_dir.join(format!("{}_{}", update_cloned.version, file_name));
            let tmp_path = download_dir.join(format!("{}_{}.tmp", update_cloned.version, file_name));

            info!("Downloading update package from '{}' to {:?}", update_cloned.download_url, tmp_path);

            let client = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()?;

            let mut response = client
                .get(&update_cloned.download_url)
                .send()
                .map_err(|e| anyhow::anyhow!("Failed to download update package: {}", e))?;

            if !response.status().is_success() {
                return Err(anyhow::anyhow!("HTTP error downloading update package: {}", response.status()));
            }

            let mut file = std::fs::File::create(&tmp_path)?;
            std::io::copy(&mut response, &mut file)?;
            drop(file);

            if !Self::verify_package_integrity(&tmp_path, &update_cloned.sha256_hash) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(anyhow::anyhow!("Integrity check failed: package hash mismatch"));
            }

            std::fs::rename(&tmp_path, &dest_path)?;
            info!("Update package successfully downloaded and verified at {:?}", dest_path);
            Ok(dest_path)
        };

        if tokio::runtime::Handle::try_current().is_ok() {
            std::thread::spawn(do_download)
                .join()
                .map_err(|_| anyhow::anyhow!("Auto-updater download thread panicked"))?
        } else {
            do_download()
        }
    }

    fn is_valid_sha256_hex(hash: &str) -> bool {
        hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())
    }

    /// Verifies a downloaded package exists, is non-empty, and matches a valid 64-char SHA-256 hex digest.
    pub fn verify_package_integrity(package_path: &Path, expected_sha256: &str) -> bool {
        if !Self::is_valid_sha256_hex(expected_sha256) {
            warn!("Package verification failed: expected SHA-256 is empty or malformed");
            return false;
        }
        if !package_path.exists() {
            warn!("Package verification failed: file does not exist at {:?}", package_path);
            return false;
        }

        match std::fs::metadata(package_path) {
            Ok(meta) if meta.len() == 0 => {
                warn!("Package verification failed: file is empty at {:?}", package_path);
                false
            }
            Ok(meta) => {
                info!(
                    "Package file verified: {:?} ({} bytes). Performing SHA-256 hash verification...",
                    package_path, meta.len()
                );
                use sha2::{Digest, Sha256};
                let mut file = match std::fs::File::open(package_path) {
                    Ok(f) => f,
                    Err(e) => {
                        warn!("Unable to open file for hash verification: {}", e);
                        return false;
                    }
                };
                let mut hasher = Sha256::new();
                if std::io::copy(&mut file, &mut hasher).is_ok() {
                    let result = hasher.finalize();
                    let computed_hash = format!("{:x}", result);
                    if computed_hash.eq_ignore_ascii_case(expected_sha256) {
                        info!("Package hash verified successfully.");
                        true
                    } else {
                        warn!("Package hash mismatch. Expected {}, got {}.", expected_sha256, computed_hash);
                        false
                    }
                } else {
                    warn!("Failed to read file contents for hash verification.");
                    false
                }
            }
            Err(e) => {
                warn!("Package verification failed: cannot read metadata for {:?}: {}", package_path, e);
                false
            }
        }
    }

    /// Returns the download directory for update packages.
    pub fn download_dir(&self) -> &Path {
        &self.download_dir
    }

    /// Checks whether a given version string is newer than the current version.
    /// Uses simple semver comparison (major.minor.patch).
    pub fn is_newer_version(&self, candidate: &str) -> bool {
        let parse = |v: &str| -> Option<(u32, u32, u32)> {
            let parts: Vec<&str> = v.split('.').collect();
            if parts.len() >= 3 {
                Some((
                    parts[0].parse().ok()?,
                    parts[1].parse().ok()?,
                    parts[2].parse().ok()?,
                ))
            } else {
                None
            }
        };

        match (parse(&self.current_version), parse(candidate)) {
            (Some(cur), Some(cand)) => cand > cur,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_updater_reports_no_update_without_network() {
        let updater = AutoUpdater::new("0.6.0");
        // Without network transport, should safely report None
        assert_eq!(updater.check_for_updates(), None);
    }

    #[test]
    fn test_auto_updater_version_comparison() {
        let updater = AutoUpdater::new("0.6.0");
        assert!(updater.is_newer_version("0.7.0"));
        assert!(updater.is_newer_version("1.0.0"));
        assert!(updater.is_newer_version("0.6.1"));
        assert!(!updater.is_newer_version("0.6.0"));
        assert!(!updater.is_newer_version("0.5.9"));
    }

    #[test]
    fn test_auto_updater_custom_manifest_url() {
        let updater = AutoUpdater::with_manifest_url("1.0.0", "https://example.com/updates.json");
        assert_eq!(updater.manifest_url(), "https://example.com/updates.json");
        assert_eq!(updater.current_version(), "1.0.0");
    }

    #[test]
    fn test_auto_updater_verify_nonexistent_package() {
        let result = AutoUpdater::verify_package_integrity(
            Path::new("nonexistent.msix"),
            "abc123",
        );
        assert!(!result);
    }

    #[test]
    fn test_auto_updater_download_dir_is_valid() {
        let updater = AutoUpdater::new("0.6.0");
        let dir = updater.download_dir();
        assert!(dir.to_string_lossy().contains("Aether"));
    }

    #[test]
    fn test_auto_updater_integrity_verification_sha256() {
        use std::io::Write;
        let temp_dir = std::env::temp_dir().join("aether_test_update_sha");
        let _ = std::fs::create_dir_all(&temp_dir);
        let test_file = temp_dir.join("test_pkg.bin");
        let payload = b"Aether Update Binary Payload Test 12345";
        let mut file = std::fs::File::create(&test_file).unwrap();
        file.write_all(payload).unwrap();
        drop(file);

        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(payload);
        let expected_hash = format!("{:x}", hasher.finalize());

        assert!(AutoUpdater::verify_package_integrity(&test_file, &expected_hash));
        assert!(!AutoUpdater::verify_package_integrity(
            &test_file,
            "0000000000000000000000000000000000000000000000000000000000000000"
        ));

        let _ = std::fs::remove_file(&test_file);
    }

    #[test]
    fn test_auto_updater_download_package_unreachable_url() {
        let updater = AutoUpdater::new("0.6.0");
        let update_info = UpdateInfo {
            version: "0.7.0".to_string(),
            download_url: "http://127.0.0.1:9/nonexistent.msix".to_string(),
            sha256_hash: "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
            release_notes: "notes".to_string(),
        };
        let result = updater.download_package(&update_info);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_auto_updater_async_safe_inside_tokio_runtime() {
        let updater = AutoUpdater::with_manifest_url("0.7.0", "http://127.0.0.1:9/manifest.json");
        assert_eq!(updater.check_for_updates_async().await, None);
    }

    #[test]
    fn test_auto_updater_rejects_empty_and_malformed_sha256() {
        use std::io::Write;
        let temp_dir = std::env::temp_dir().join("aether_test_update_bad_sha");
        let _ = std::fs::create_dir_all(&temp_dir);
        let test_file = temp_dir.join("pkg.bin");
        let mut f = std::fs::File::create(&test_file).unwrap();
        f.write_all(b"payload").unwrap();
        drop(f);

        assert!(!AutoUpdater::verify_package_integrity(&test_file, ""));
        assert!(!AutoUpdater::verify_package_integrity(&test_file, "abcd1234"));
        assert!(!AutoUpdater::verify_package_integrity(
            &test_file,
            "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
        ));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

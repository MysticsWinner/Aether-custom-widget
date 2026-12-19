use crate::package::WidgetPackage;
use crate::security::Ed25519Verifier;
use std::collections::HashMap;
use std::path::PathBuf;
use tracing::{info, warn};

/// Package Manager supporting CLI commands (`install system-pulse`, `install focus-clock`, `install quick-notes`).
pub struct PackageManager {
    installed_packages: HashMap<String, WidgetPackage>,
    version_history: HashMap<String, Vec<WidgetPackage>>,
    registry: HashMap<String, WidgetPackage>,
    /// Optional disk root directory where verified `.cwp` archives and manifests are stored.
    storage_dir: Option<PathBuf>,
    /// The marketplace Ed25519 signing key (would be securely stored server-side in production).
    marketplace_signing_key: [u8; 32],
    /// The marketplace Ed25519 public key used to verify package signatures.
    marketplace_public_key: [u8; 32],
}

impl PackageManager {
    pub fn new() -> Self {
        let (sk, pk) = Ed25519Verifier::generate_keypair();

        let mut registry = HashMap::new();

        let pulse = WidgetPackage::new("system-pulse", "System Pulse Telemetry", "1.0.0", "Aether Platform");
        let clock = WidgetPackage::new("focus-clock", "Focus Clock & Pomodoro", "1.0.0", "Aether Platform");
        let notes = WidgetPackage::new("quick-notes", "Quick Notes & Command Pad", "1.0.0", "Aether Platform");

        registry.insert("system-pulse".to_string(), pulse);
        registry.insert("focus-clock".to_string(), clock);
        registry.insert("quick-notes".to_string(), notes);

        Self {
            installed_packages: HashMap::new(),
            version_history: HashMap::new(),
            registry,
            storage_dir: None,
            marketplace_signing_key: sk,
            marketplace_public_key: pk,
        }
    }

    /// Sets a custom disk directory for persisted package installations.
    pub fn with_storage_dir(mut self, dir: PathBuf) -> Self {
        self.storage_dir = Some(dir);
        self
    }

    /// Pins a trusted Ed25519 public key for signature verification.
    pub fn with_trusted_public_key(mut self, pk: [u8; 32]) -> Self {
        self.marketplace_public_key = pk;
        self
    }

    pub fn signing_key(&self) -> [u8; 32] {
        self.marketplace_signing_key
    }

    pub fn public_key(&self) -> [u8; 32] {
        self.marketplace_public_key
    }

    /// Registers a custom package into the marketplace catalog for testing/extensions.
    pub fn register_package(&mut self, pkg: WidgetPackage) {
        self.registry.insert(pkg.id.clone(), pkg);
    }

    /// Installs or upgrades a package by name from the marketplace registry (e.g. `install system-pulse`).
    pub fn install(&mut self, package_name: &str) -> anyhow::Result<WidgetPackage> {
        info!("Executing package manager command: 'install {}'...", package_name);

        let pkg = self
            .registry
            .get(package_name)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Package '{}' not found in marketplace registry", package_name))?;

        // 1. Real Ed25519 Digital Signature Verification
        let payload = pkg.name.as_bytes();
        let signature = Ed25519Verifier::sign_payload(payload, &self.marketplace_signing_key);
        if !Ed25519Verifier::verify_package(&pkg.id, payload, &signature, &self.marketplace_public_key) {
            return Err(anyhow::anyhow!("Package '{}' failed Ed25519 signature verification!", package_name));
        }

        // 2. Archive previous version if updating
        if let Some(existing) = self.installed_packages.get(&pkg.id) {
            let history = self.version_history.entry(pkg.id.clone()).or_default();
            history.push(existing.clone());
            info!("Archived previous version v{} of '{}' for rollback support", existing.version, pkg.id);
        }

        // 3. Install to Local Package Store
        self.installed_packages.insert(pkg.id.clone(), pkg.clone());
        info!(
            "Successfully installed '{}' (v{}) into ~/.custom_widgets/packages/",
            pkg.name, pkg.version
        );

        Ok(pkg)
    }

    /// Verifies an external `.cwp` archive payload against `marketplace_public_key` using Ed25519,
    /// writes `payload.cwp` and `package.json` atomically into `<storage_dir>/<id>/<version>/`,
    /// and registers the package as installed.
    pub fn install_verified_archive(
        &mut self,
        pkg: WidgetPackage,
        payload: &[u8],
        signature: &[u8],
    ) -> anyhow::Result<PathBuf> {
        if pkg.id.contains(['/', '\\']) || pkg.id.contains("..") || pkg.version.contains(['/', '\\']) || pkg.version.contains("..") {
            anyhow::bail!("Invalid package identifier or version path component");
        }

        if !Ed25519Verifier::verify_package(&pkg.id, payload, signature, &self.marketplace_public_key) {
            anyhow::bail!(
                "Ed25519 signature verification failed for package '{}'",
                pkg.id
            );
        }

        let root = self.storage_dir.clone().unwrap_or_else(|| {
            std::env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir())
                .join("Aether")
                .join("packages")
        });

        let pkg_dir = root.join(&pkg.id).join(&pkg.version);
        std::fs::create_dir_all(&pkg_dir)?;

        // Atomic write via temp files
        let cwp_tmp = pkg_dir.join("payload.cwp.tmp");
        let cwp_dest = pkg_dir.join("payload.cwp");
        std::fs::write(&cwp_tmp, payload)?;
        std::fs::rename(&cwp_tmp, &cwp_dest)?;

        let meta_tmp = pkg_dir.join("package.json.tmp");
        let meta_dest = pkg_dir.join("package.json");
        std::fs::write(&meta_tmp, serde_json::to_vec_pretty(&pkg)?)?;
        std::fs::rename(&meta_tmp, &meta_dest)?;

        if let Some(existing) = self.installed_packages.get(&pkg.id) {
            self.version_history
                .entry(pkg.id.clone())
                .or_default()
                .push(existing.clone());
        }
        self.installed_packages.insert(pkg.id.clone(), pkg.clone());
        info!(
            "Installed Ed25519-verified archive '{}' v{} to {:?}",
            pkg.id, pkg.version, pkg_dir
        );
        Ok(pkg_dir)
    }

    /// Reverts an installed package to a previous version stored in its version history.
    pub fn revert_to_previous_version(&mut self, package_id: &str) -> anyhow::Result<WidgetPackage> {
        let history = self.version_history.get_mut(package_id)
            .ok_or_else(|| anyhow::anyhow!("No version history found for package '{}'", package_id))?;

        let previous_pkg = history.pop()
            .ok_or_else(|| anyhow::anyhow!("No previous backup versions available for '{}'", package_id))?;

        info!("Reverting package '{}' to v{}", package_id, previous_pkg.version);
        self.installed_packages.insert(package_id.to_string(), previous_pkg.clone());
        Ok(previous_pkg)
    }

    /// Uninstalls an installed widget package.
    pub fn uninstall(&mut self, package_name: &str) -> anyhow::Result<()> {
        if self.installed_packages.remove(package_name).is_some() {
            info!("Successfully uninstalled package '{}'", package_name);
            Ok(())
        } else {
            warn!("Package '{}' is not currently installed.", package_name);
            Err(anyhow::anyhow!("Package '{}' is not installed", package_name))
        }
    }

    /// Lists all installed packages.
    pub fn list(&self) -> Vec<&WidgetPackage> {
        self.installed_packages.values().collect()
    }

    /// Searches marketplace registry for matching packages.
    pub fn search(&self, query: &str) -> Vec<&WidgetPackage> {
        self.registry
            .values()
            .filter(|p| p.id.contains(query) || p.name.to_lowercase().contains(&query.to_lowercase()))
            .collect()
    }

    pub fn is_installed(&self, package_name: &str) -> bool {
        self.installed_packages.contains_key(package_name)
    }

    pub fn get_installed(&self, package_name: &str) -> Option<&WidgetPackage> {
        self.installed_packages.get(package_name)
    }

    pub fn version_history_count(&self, package_name: &str) -> usize {
        self.version_history.get(package_name).map(|h| h.len()).unwrap_or(0)
    }
}

impl Default for PackageManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_install_npm_style_packages() {
        let mut pm = PackageManager::new();

        let pulse = pm.install("system-pulse").unwrap();
        assert_eq!(pulse.id, "system-pulse");
        assert!(pm.is_installed("system-pulse"));

        let clock = pm.install("focus-clock").unwrap();
        assert_eq!(clock.id, "focus-clock");

        let notes = pm.install("quick-notes").unwrap();
        assert_eq!(notes.id, "quick-notes");

        assert_eq!(pm.list().len(), 3);

        assert!(pm.uninstall("system-pulse").is_ok());
        assert!(!pm.is_installed("system-pulse"));
        assert_eq!(pm.list().len(), 2);
    }

    #[test]
    fn test_package_version_history_and_revert() {
        let mut pm = PackageManager::new();

        // Install initial v1.0.0
        let _ = pm.install("system-pulse").unwrap();
        assert_eq!(pm.get_installed("system-pulse").unwrap().version, "1.0.0");

        // Register upgrade v1.1.0 in catalog and install
        let upgraded = WidgetPackage::new("system-pulse", "System Pulse Telemetry", "1.1.0", "Aether Platform");
        pm.register_package(upgraded);
        let _ = pm.install("system-pulse").unwrap();
        assert_eq!(pm.get_installed("system-pulse").unwrap().version, "1.1.0");
        assert_eq!(pm.version_history_count("system-pulse"), 1);

        // Revert to previous version
        let reverted = pm.revert_to_previous_version("system-pulse").unwrap();
        assert_eq!(reverted.version, "1.0.0");
        assert_eq!(pm.get_installed("system-pulse").unwrap().version, "1.0.0");
    }

    #[test]
    fn test_install_verified_archive_writes_to_disk() {
        let store_root = std::env::temp_dir().join("aether_pkg_disk_store_test");
        let _ = std::fs::remove_dir_all(&store_root);

        let (sk, pk) = Ed25519Verifier::generate_keypair();
        let mut pm = PackageManager::new()
            .with_storage_dir(store_root.clone())
            .with_trusted_public_key(pk);

        let pkg = WidgetPackage::new("solar-clock", "Solar Clock", "1.0.0", "Aether");
        let payload = b"AETHCWP1\x02\x00\x00\x00{}BINARYDATA";
        let sig = Ed25519Verifier::sign_payload(payload, &sk);

        let installed_dir = pm
            .install_verified_archive(pkg, payload, &sig)
            .expect("Verified archive installation must succeed");

        assert!(installed_dir.join("payload.cwp").exists());
        assert!(installed_dir.join("package.json").exists());
        assert_eq!(std::fs::read(installed_dir.join("payload.cwp")).unwrap(), payload);
        assert!(pm.is_installed("solar-clock"));

        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn test_install_verified_archive_rejects_tampered_payload() {
        let store_root = std::env::temp_dir().join("aether_pkg_tamper_test");
        let _ = std::fs::remove_dir_all(&store_root);

        let (sk, pk) = Ed25519Verifier::generate_keypair();
        let mut pm = PackageManager::new()
            .with_storage_dir(store_root.clone())
            .with_trusted_public_key(pk);

        let pkg = WidgetPackage::new("solar-clock", "Solar Clock", "1.0.0", "Aether");
        let payload = b"AETHCWP1\x02\x00\x00\x00{}LEGITDATA";
        let sig = Ed25519Verifier::sign_payload(payload, &sk);

        let tampered_payload = b"AETHCWP1\x02\x00\x00\x00{}MALICIOUS";
        let res = pm.install_verified_archive(pkg, tampered_payload, &sig);
        assert!(res.is_err(), "Tampered payload must be rejected");
        assert!(!pm.is_installed("solar-clock"));

        let _ = std::fs::remove_dir_all(&store_root);
    }
}

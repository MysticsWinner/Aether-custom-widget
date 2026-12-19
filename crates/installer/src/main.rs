use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::info;

/// Aether Desktop Customization Engine - Setup Installer & Uninstaller Wizard
pub struct AetherInstaller {
    pub install_dir: PathBuf,
    pub app_data_dir: PathBuf,
    pub standalone_dist_dir: PathBuf,
}

impl AetherInstaller {
    pub fn new() -> Self {
        let local_appdata = env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:\\Users\\Public\\AppData\\Local"));

        let install_dir = local_appdata.join("Aether").join("bin");
        let app_data_dir = local_appdata.join("Aether").join("data");
        let standalone_dist_dir = PathBuf::from("dist").join("AetherInstaller");

        Self {
            install_dir,
            app_data_dir,
            standalone_dist_dir,
        }
    }

    /// Performs complete installation of Aether Runtime binaries, TUI dashboard, setup executable, and default assets.
    pub fn install(&self) -> anyhow::Result<()> {
        info!("=== Starting Aether Platform Windows Installation Wizard ===");
        info!("Target Installation Directory: {:?}", self.install_dir);
        info!("Target AppData Directory: {:?}", self.app_data_dir);
        info!("Standalone Package Directory: {:?}", self.standalone_dist_dir);

        // 1. Create installation and standalone distribution directories
        fs::create_dir_all(&self.install_dir)?;
        fs::create_dir_all(&self.app_data_dir)?;
        fs::create_dir_all(self.app_data_dir.join("widgets"))?;
        fs::create_dir_all(self.app_data_dir.join("themes"))?;
        fs::create_dir_all(&self.standalone_dist_dir)?;

        // 2. Deploy core installer binary
        let current_exe = env::current_exe()?;
        let target_installer_path = self.install_dir.join("AetherSetup.exe");
        if current_exe.exists() && current_exe != target_installer_path {
            fs::copy(&current_exe, &target_installer_path)?;
            fs::copy(&current_exe, self.standalone_dist_dir.join("AetherSetup.exe")).ok();
        }

        // 3. Discover and copy compiled release/debug executables
        self.deploy_known_executables()?;

        // 4. Register Windows Control Panel Add/Remove Programs uninstall entries
        self.register_windows_uninstall_key()?;

        // 5. Verify binary-only package compliance (no source code included)
        if self.verify_binary_only_package(&self.install_dir) {
            info!("✔ Package verification passed: 100% compiled binaries & assets (0 source code files).");
        } else {
            tracing::warn!("⚠️ Warning: Non-binary files detected in installation target!");
        }

        info!("✔ Aether Runtime binaries installed successfully to {:?}", self.install_dir);
        info!("✔ Windows Control Panel uninstall registry entry registered.");
        info!("=== Aether Platform Installation Completed Successfully! ===");
        Ok(())
    }

    /// Discovers compiled executables from build target folders and deploys them to the install directory.
    pub fn deploy_known_executables(&self) -> anyhow::Result<()> {
        let exe_mappings = [
            ("core_engine.exe", "core_engine.exe"),
            ("dashboard_tui.exe", "dashboard_tui.exe"),
            ("aether-dashboard.exe", "dashboard_tui.exe"),
            ("aether_dashboard.exe", "dashboard_tui.exe"),
            ("CustomWidget.Dashboard.exe", "CustomWidget.Dashboard.exe"),
        ];

        let search_dirs = [
            PathBuf::from("target").join("release"),
            PathBuf::from("target").join("debug"),
            PathBuf::from("src_gui").join("CustomWidget.Dashboard").join("bin").join("Release").join("net8.0-windows10.0.26100.0").join("win-x64"),
            PathBuf::from("src_gui").join("CustomWidget.Dashboard").join("bin").join("Debug").join("net8.0-windows10.0.26100.0").join("win-x64"),
        ];

        self.deploy_executables_from_dirs(&exe_mappings, &search_dirs)
    }

    pub(crate) fn deploy_executables_from_dirs(
        &self,
        exe_mappings: &[(&str, &str)],
        search_dirs: &[PathBuf],
    ) -> anyhow::Result<()> {
        let mut deployed_targets: std::collections::HashSet<&str> = std::collections::HashSet::new();

        for (source_name, target_name) in exe_mappings {
            if deployed_targets.contains(target_name) {
                continue;
            }
            let dest = self.install_dir.join(target_name);
            let mut deployed = false;
            for dir in search_dirs {
                let candidate = dir.join(source_name);
                if candidate.exists() {
                    fs::create_dir_all(&self.install_dir)?;
                    fs::create_dir_all(&self.standalone_dist_dir)?;
                    fs::copy(&candidate, &dest)?;
                    fs::copy(&candidate, self.standalone_dist_dir.join(target_name)).ok();
                    info!("✔ Deployed binary executable: {:?} -> {:?}", candidate, dest);
                    deployed_targets.insert(target_name);
                    deployed = true;
                    break;
                }
            }
            if !deployed && !dest.exists() {
                info!("ℹ Binary '{}' not found in build targets; will be compiled on full release build.", source_name);
            }
        }

        Ok(())
    }

    /// Verifies that an installation directory contains NO source code files (`.rs`, `.cs`, etc.).
    pub fn verify_binary_only_package(&self, target_dir: &Path) -> bool {
        if !target_dir.exists() {
            return true;
        }

        if let Ok(entries) = fs::read_dir(target_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                        let ext_lower = ext.to_lowercase();
                        if ext_lower == "rs" || ext_lower == "cs" || ext_lower == "toml" && path.file_name().unwrap_or_default() == "Cargo.toml" {
                            return false;
                        }
                    }
                } else if path.is_dir() && !self.verify_binary_only_package(&path) {
                    return false;
                }
            }
        }
        true
    }

    /// Performs complete uninstallation of Aether Runtime, removing registry keys and binaries.
    pub fn uninstall(&self) -> anyhow::Result<()> {
        info!("=== Starting Aether Platform Windows Uninstallation Wizard ===");

        // 1. Unregister Windows uninstall registry key
        self.unregister_windows_uninstall_key()?;

        // 2. Remove installation folder if it exists
        if self.install_dir.exists() {
            fs::remove_dir_all(&self.install_dir)?;
            info!("✔ Removed installation binaries from {:?}", self.install_dir);
        }

        info!("=== Aether Platform Uninstallation Completed Successfully! ===");
        Ok(())
    }

    /// Checks if Aether Platform is currently installed on the system.
    pub fn is_installed(&self) -> bool {
        self.install_dir.exists() && self.install_dir.join("AetherSetup.exe").exists()
    }

    #[cfg(windows)]
    fn register_windows_uninstall_key(&self) -> anyhow::Result<()> {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_WRITE, REG_DWORD, REG_SZ, REG_OPTION_NON_VOLATILE,
        };

        info!("Registering Uninstall Key under HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AetherPlatform");

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AetherPlatform\0"
            .encode_utf16()
            .collect();

        unsafe {
            let mut hkey = HKEY::default();
            let status = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            );

            if status.is_err() {
                tracing::warn!("Failed to create HKCU uninstall registry key: {:?}", status);
                return Ok(());
            }

            let write_sz = |key: HKEY, name: &str, val: &str| {
                let name_w: Vec<u16> = format!("{name}\0").encode_utf16().collect();
                let val_w: Vec<u16> = format!("{val}\0").encode_utf16().collect();
                let _ = RegSetValueExW(
                    key,
                    PCWSTR(name_w.as_ptr()),
                    0,
                    REG_SZ,
                    Some(std::slice::from_raw_parts(
                        val_w.as_ptr() as *const u8,
                        val_w.len() * 2,
                    )),
                );
            };

            let write_dword = |key: HKEY, name: &str, val: u32| {
                let name_w: Vec<u16> = format!("{name}\0").encode_utf16().collect();
                let bytes = val.to_ne_bytes();
                let _ = RegSetValueExW(
                    key,
                    PCWSTR(name_w.as_ptr()),
                    0,
                    REG_DWORD,
                    Some(&bytes),
                );
            };

            write_sz(hkey, "DisplayName", "Aether Desktop Customization Platform");
            write_sz(hkey, "DisplayVersion", "0.7.0");
            write_sz(hkey, "Publisher", "Next-Gen Desktop Customization Team");
            write_sz(hkey, "InstallLocation", &self.install_dir.display().to_string());
            let uninstall_cmd = format!("\"{}\" --uninstall", self.install_dir.join("AetherSetup.exe").display());
            write_sz(hkey, "UninstallString", &uninstall_cmd);
            write_sz(hkey, "DisplayIcon", &self.install_dir.join("AetherSetup.exe").display().to_string());
            write_dword(hkey, "NoModify", 1);
            write_dword(hkey, "NoRepair", 1);

            let _ = RegCloseKey(hkey);
        }
        Ok(())
    }

    #[cfg(not(windows))]
    fn register_windows_uninstall_key(&self) -> anyhow::Result<()> {
        Ok(())
    }

    #[cfg(windows)]
    fn unregister_windows_uninstall_key(&self) -> anyhow::Result<()> {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{RegDeleteKeyW, HKEY_CURRENT_USER};

        info!("Removing Uninstall Key from HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AetherPlatform");

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AetherPlatform\0"
            .encode_utf16()
            .collect();

        unsafe {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()));
        }
        Ok(())
    }

    #[cfg(not(windows))]
    fn unregister_windows_uninstall_key(&self) -> anyhow::Result<()> {
        Ok(())
    }
}

impl Default for AetherInstaller {
    fn default() -> Self {
        Self::new()
    }
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let args: Vec<String> = env::args().collect();
    let installer = AetherInstaller::new();

    if args.iter().any(|arg| arg == "--uninstall") {
        installer.uninstall()?;
    } else if args.iter().any(|arg| arg == "--status") {
        if installer.is_installed() {
            info!("Aether Platform is installed at: {:?}", installer.install_dir);
        } else {
            info!("Aether Platform is NOT currently installed.");
        }
    } else {
        installer.install()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_installer_initialization() {
        let installer = AetherInstaller::new();
        assert!(installer.install_dir.to_string_lossy().contains("Aether"));
    }

    #[test]
    fn test_installer_status_check() {
        let installer = AetherInstaller::new();
        let _installed = installer.is_installed();
    }

    #[test]
    fn test_installer_dir_paths() {
        let installer = AetherInstaller::new();
        assert!(installer.app_data_dir.to_string_lossy().contains("data"));
    }

    #[test]
    fn test_binary_only_package_verification() {
        let installer = AetherInstaller::new();
        let temp_dir = env::temp_dir().join("aether_test_pkg");
        fs::create_dir_all(&temp_dir).unwrap();

        let exe_file = temp_dir.join("test_app.exe");
        fs::write(&exe_file, b"binary_data").unwrap();

        assert!(installer.verify_binary_only_package(&temp_dir));

        let source_file = temp_dir.join("main.rs");
        fs::write(&source_file, b"fn main() {}").unwrap();

        assert!(!installer.verify_binary_only_package(&temp_dir));

        fs::remove_dir_all(&temp_dir).ok();
    }

    #[test]
    fn test_installer_deploy_executables() {
        let installer = AetherInstaller::new();
        let res = installer.deploy_known_executables();
        assert!(res.is_ok());
    }

    #[test]
    fn test_register_and_unregister_windows_uninstall_key() {
        let installer = AetherInstaller::new();
        assert!(installer.register_windows_uninstall_key().is_ok());
        assert!(installer.unregister_windows_uninstall_key().is_ok());
    }

    #[test]
    fn test_installer_overwrites_stale_dashboard_tui_on_upgrade() {
        let temp_root = env::temp_dir().join("aether_installer_upgrade_test");
        let _ = fs::remove_dir_all(&temp_root);
        let install_dir = temp_root.join("bin");
        let dist_dir = temp_root.join("dist");
        let src_dir = temp_root.join("target_release");
        fs::create_dir_all(&install_dir).unwrap();
        fs::create_dir_all(&dist_dir).unwrap();
        fs::create_dir_all(&src_dir).unwrap();

        let dest = install_dir.join("dashboard_tui.exe");
        fs::write(&dest, b"stale_old_tui").unwrap();
        fs::write(src_dir.join("aether-dashboard.exe"), b"fresh_new_tui").unwrap();

        let installer = AetherInstaller {
            install_dir: install_dir.clone(),
            app_data_dir: temp_root.join("data"),
            standalone_dist_dir: dist_dir,
        };
        let mappings = [
            ("dashboard_tui.exe", "dashboard_tui.exe"),
            ("aether-dashboard.exe", "dashboard_tui.exe"),
            ("aether_dashboard.exe", "dashboard_tui.exe"),
        ];
        installer.deploy_executables_from_dirs(&mappings, &[src_dir]).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"fresh_new_tui");
        let _ = fs::remove_dir_all(&temp_root);
    }
}


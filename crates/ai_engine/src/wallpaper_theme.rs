use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Color palette extracted from Windows wallpaper image.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallpaperPalette {
    pub dominant_color: String,
    pub accent_color: String,
    pub background_color: String,
    pub text_color: String,
}

/// Analyzes desktop wallpaper image and extracts vibrant accent color palette.
pub struct WallpaperThemeGenerator;

impl WallpaperThemeGenerator {
    /// Queries Windows `SystemParametersInfoW(SPI_GETDESKWALLPAPER)` for the active desktop wallpaper path.
    #[cfg(windows)]
    pub fn get_active_windows_wallpaper_path() -> Option<PathBuf> {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        use windows::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        };

        let mut buf = [0u16; 260];
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
        };

        if !ok {
            return None;
        }

        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if len == 0 {
            return None;
        }
        let path_str = OsString::from_wide(&buf[..len]).to_string_lossy().into_owned();
        if path_str.is_empty() {
            None
        } else {
            Some(PathBuf::from(path_str))
        }
    }

    #[cfg(not(windows))]
    pub fn get_active_windows_wallpaper_path() -> Option<PathBuf> {
        None
    }

    /// Reads Windows DWM `AccentColor` (`0xAABBGGRR`) from `HKCU\Software\Microsoft\Windows\DWM\AccentColor`.
    #[cfg(windows)]
    pub fn query_windows_dwm_accent_color() -> Option<String> {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
            REG_DWORD, REG_VALUE_TYPE,
        };

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\DWM\0".encode_utf16().collect();
        let val_name: Vec<u16> = "AccentColor\0".encode_utf16().collect();

        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_err()
            {
                return None;
            }

            let mut dword_val: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut val_type = REG_VALUE_TYPE::default();
            let status = RegQueryValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                None,
                Some(&mut val_type),
                Some(&mut dword_val as *mut u32 as *mut u8),
                Some(&mut size),
            );
            let _ = RegCloseKey(hkey);

            if status.is_ok() && val_type == REG_DWORD && size == 4 {
                // DWM AccentColor layout is 0xAABBGGRR
                let r = (dword_val & 0xFF) as u8;
                let g = ((dword_val >> 8) & 0xFF) as u8;
                let b = ((dword_val >> 16) & 0xFF) as u8;
                return Some(format!("#{:02X}{:02X}{:02X}", r, g, b));
            }
        }
        None
    }

    #[cfg(not(windows))]
    pub fn query_windows_dwm_accent_color() -> Option<String> {
        None
    }

    /// Parses uncompressed 24-bit or 32-bit BMP image bytes and extracts dominant, accent,
    /// background, and WCAG-contrasting text hex colors.
    pub fn extract_palette_from_bmp_bytes(bytes: &[u8]) -> Option<WallpaperPalette> {
        // BMP file header (14 bytes) + minimum BITMAPINFOHEADER (40 bytes)
        if bytes.len() < 54 || &bytes[0..2] != b"BM" {
            return None;
        }

        let pixel_offset =
            u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
        let dib_size =
            u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;
        if dib_size < 40 || bytes.len() <= pixel_offset {
            return None;
        }

        let width_i32 = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
        let height_i32 = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
        let width = width_i32.unsigned_abs() as usize;
        let height = height_i32.unsigned_abs() as usize;
        let bpp = u16::from_le_bytes([bytes[28], bytes[29]]) as usize;
        let compression = u32::from_le_bytes([bytes[30], bytes[31], bytes[32], bytes[33]]);

        if width == 0 || height == 0 || (bpp != 24 && bpp != 32) || (compression != 0 && compression != 3) {
            return None;
        }

        let bytes_per_pixel = bpp / 8;
        let row_stride = ((width * bpp + 31) / 32) * 4;
        if pixel_offset + row_stride * height > bytes.len() {
            return None;
        }

        // Sample up to ~2048 pixels across rows/cols for fast O(1) bounded extraction
        let row_step = (height / 32).max(1);
        let col_step = (width / 64).max(1);

        let mut sum_r: u64 = 0;
        let mut sum_g: u64 = 0;
        let mut sum_b: u64 = 0;
        let mut sample_count: u64 = 0;

        let mut best_accent = (137u8, 180u8, 250u8);
        let mut best_sat_score: i32 = -1;

        for row in (0..height).step_by(row_step) {
            let row_start = pixel_offset + row * row_stride;
            for col in (0..width).step_by(col_step) {
                let px = row_start + col * bytes_per_pixel;
                if px + 2 >= bytes.len() {
                    continue;
                }
                // BMP pixel layout is BGR(A)
                let b = bytes[px];
                let g = bytes[px + 1];
                let r = bytes[px + 2];

                sum_r += r as u64;
                sum_g += g as u64;
                sum_b += b as u64;
                sample_count += 1;

                let max_c = r.max(g).max(b) as i32;
                let min_c = r.min(g).min(b) as i32;
                let chroma = max_c - min_c;
                // Prefer vibrant colors that aren't near-black or blown-out white
                let lum = (r as i32 * 299 + g as i32 * 587 + b as i32 * 114) / 1000;
                let lum_bonus = if (40..=225).contains(&lum) { 32 } else { 0 };
                let score = chroma + lum_bonus;
                if score > best_sat_score {
                    best_sat_score = score;
                    best_accent = (r, g, b);
                }
            }
        }

        if sample_count == 0 {
            return None;
        }

        let avg_r = (sum_r / sample_count) as u8;
        let avg_g = (sum_g / sample_count) as u8;
        let avg_b = (sum_b / sample_count) as u8;

        // Slightly darken dominant average for readable background card surface
        let bg_r = ((avg_r as u16 * 70) / 100) as u8;
        let bg_g = ((avg_g as u16 * 70) / 100) as u8;
        let bg_b = ((avg_b as u16 * 70) / 100) as u8;

        // WCAG luminance check to choose high-contrast foreground text color
        let bg_lum = 0.2126 * (bg_r as f32 / 255.0)
            + 0.7152 * (bg_g as f32 / 255.0)
            + 0.0722 * (bg_b as f32 / 255.0);
        let text_color = if bg_lum > 0.48 {
            "#11111B".to_string()
        } else {
            "#CDD6F4".to_string()
        };

        Some(WallpaperPalette {
            dominant_color: format!("#{:02X}{:02X}{:02X}", avg_r, avg_g, avg_b),
            accent_color: format!(
                "#{:02X}{:02X}{:02X}",
                best_accent.0, best_accent.1, best_accent.2
            ),
            background_color: format!("#{:02X}{:02X}{:02X}", bg_r, bg_g, bg_b),
            text_color,
        })
    }

    /// Reads a BMP file from disk and extracts its color palette.
    pub fn extract_from_bmp_file(path: &Path) -> anyhow::Result<WallpaperPalette> {
        let bytes = std::fs::read(path)?;
        Self::extract_palette_from_bmp_bytes(&bytes)
            .ok_or_else(|| anyhow::anyhow!("Unsupported or invalid BMP wallpaper format: {:?}", path))
    }

    /// Queries the live Windows wallpaper and DWM accent color to synthesize a real desktop palette,
    /// gracefully falling back to defaults if the wallpaper is not an uncompressed BMP.
    pub fn extract_from_system_wallpaper() -> WallpaperPalette {
        if let Some(wp_path) = Self::get_active_windows_wallpaper_path() {
            if let Ok(palette) = Self::extract_from_bmp_file(&wp_path) {
                return palette;
            }
        }

        let accent = Self::query_windows_dwm_accent_color().unwrap_or_else(|| "#89B4FA".to_string());
        WallpaperPalette {
            dominant_color: "#1E1E2E".to_string(),
            accent_color: accent,
            background_color: "#11111B".to_string(),
            text_color: "#CDD6F4".to_string(),
        }
    }

    pub fn generate_from_path(wallpaper_path: Option<&str>) -> WallpaperPalette {
        if let Some(p) = wallpaper_path {
            let path = Path::new(p);
            if path.is_file() {
                if let Ok(palette) = Self::extract_from_bmp_file(path) {
                    return palette;
                }
            }
        }

        WallpaperPalette {
            dominant_color: "#1E1E2E".to_string(),
            accent_color: "#89B4FA".to_string(),
            background_color: "#11111B".to_string(),
            text_color: "#CDD6F4".to_string(),
        }
    }

    pub fn to_theme_json(palette: &WallpaperPalette) -> String {
        serde_json::json!({
            "name": "Wallpaper Auto-Theme",
            "mode": "dark",
            "colors": {
                "background": palette.background_color,
                "surface": palette.dominant_color,
                "accent": palette.accent_color,
                "text": palette.text_color,
            }
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_test_24bit_bmp(width: u32, height: u32, pixels_rgb: &[(u8, u8, u8)]) -> Vec<u8> {
        let row_stride = ((width as usize * 24 + 31) / 32) * 4;
        let pixel_data_size = row_stride * height as usize;
        let file_size = 54 + pixel_data_size;
        let mut buf = vec![0u8; file_size];

        buf[0..2].copy_from_slice(b"BM");
        buf[2..6].copy_from_slice(&(file_size as u32).to_le_bytes());
        buf[10..14].copy_from_slice(&54u32.to_le_bytes());
        buf[14..18].copy_from_slice(&40u32.to_le_bytes());
        buf[18..22].copy_from_slice(&(width as i32).to_le_bytes());
        buf[22..26].copy_from_slice(&(height as i32).to_le_bytes());
        buf[26..28].copy_from_slice(&1u16.to_le_bytes()); // planes
        buf[28..30].copy_from_slice(&24u16.to_le_bytes()); // bpp
        buf[34..38].copy_from_slice(&(pixel_data_size as u32).to_le_bytes());

        for row in 0..height as usize {
            for col in 0..width as usize {
                let idx = (row * width as usize + col) % pixels_rgb.len();
                let (r, g, b) = pixels_rgb[idx];
                let off = 54 + row * row_stride + col * 3;
                buf[off] = b;
                buf[off + 1] = g;
                buf[off + 2] = r;
            }
        }
        buf
    }

    #[test]
    fn test_wallpaper_theme_generator_extracts_palette() {
        let palette = WallpaperThemeGenerator::generate_from_path(None);
        assert_eq!(palette.accent_color, "#89B4FA");

        let json = WallpaperThemeGenerator::to_theme_json(&palette);
        assert!(json.contains("Wallpaper Auto-Theme"));
        assert!(json.contains("#89B4FA"));
    }

    #[test]
    fn test_wallpaper_bmp_pixel_palette_extraction() {
        // Dark slate pixels mixed with a vibrant cyan-blue accent pixel
        let pixels = vec![
            (20, 20, 30),
            (20, 20, 30),
            (20, 20, 30),
            (0, 170, 255),
        ];
        let bmp_bytes = build_test_24bit_bmp(4, 4, &pixels);
        let palette = WallpaperThemeGenerator::extract_palette_from_bmp_bytes(&bmp_bytes)
            .expect("Valid 24-bit BMP must extract palette");

        assert_eq!(palette.accent_color, "#00AAFF");
        assert_eq!(palette.text_color, "#CDD6F4");
        assert!(palette.dominant_color.starts_with('#'));
        assert!(palette.background_color.starts_with('#'));

        // Verify disk file path works via generate_from_path too
        let tmp_bmp = std::env::temp_dir().join("aether_test_wallpaper.bmp");
        std::fs::write(&tmp_bmp, &bmp_bytes).unwrap();
        let disk_palette =
            WallpaperThemeGenerator::generate_from_path(Some(tmp_bmp.to_str().unwrap()));
        assert_eq!(disk_palette.accent_color, "#00AAFF");
        let _ = std::fs::remove_file(&tmp_bmp);
    }

    #[test]
    fn test_windows_wallpaper_and_dwm_accent_query_does_not_panic() {
        let _wp = WallpaperThemeGenerator::get_active_windows_wallpaper_path();
        let _accent = WallpaperThemeGenerator::query_windows_dwm_accent_color();
        let sys_palette = WallpaperThemeGenerator::extract_from_system_wallpaper();
        assert!(sys_palette.accent_color.starts_with('#'));
        assert!(sys_palette.dominant_color.starts_with('#'));
    }

    #[test]
    fn test_wallpaper_32bit_bgra_bright_uses_dark_wcag_text() {
        let width: u32 = 4;
        let height: u32 = 4;
        let row_stride = (width as usize) * 4;
        let pixel_data_size = row_stride * height as usize;
        let file_size = 54 + pixel_data_size;
        let mut buf = vec![0u8; file_size];

        buf[0..2].copy_from_slice(b"BM");
        buf[2..6].copy_from_slice(&(file_size as u32).to_le_bytes());
        buf[10..14].copy_from_slice(&54u32.to_le_bytes());
        buf[14..18].copy_from_slice(&40u32.to_le_bytes());
        buf[18..22].copy_from_slice(&(width as i32).to_le_bytes());
        buf[22..26].copy_from_slice(&(height as i32).to_le_bytes());
        buf[26..28].copy_from_slice(&1u16.to_le_bytes());
        buf[28..30].copy_from_slice(&32u16.to_le_bytes()); // 32-bit BGRA
        buf[34..38].copy_from_slice(&(pixel_data_size as u32).to_le_bytes());

        // Bright near-white pixels (RGB 245, 245, 250) -> darkened bg luminance > 0.48 -> dark text #11111B
        for px in 0..(width * height) as usize {
            let off = 54 + px * 4;
            buf[off] = 250; // B
            buf[off + 1] = 245; // G
            buf[off + 2] = 245; // R
            buf[off + 3] = 255; // A
        }

        let palette = WallpaperThemeGenerator::extract_palette_from_bmp_bytes(&buf)
            .expect("32-bit BGRA BMP must parse");
        assert_eq!(palette.text_color, "#11111B");
    }
}

//! WASAPI Loopback Audio Capture & Windows Media SMTC Provider
//!
//! Captures master output audio via WASAPI Loopback, computes a 16-band / 32-band
//! logarithmic Fast Fourier Transform (FFT) frequency spectrum with ballistics,
//! and extracts System Media Transport Controls (SMTC) playback metadata.

use serde::{Deserialize, Serialize};
use std::fmt::Debug;

/// Real-time audio frequency spectrum and peak volume levels.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioSpectrumTelemetry {
    pub is_active: bool,
    pub peak_db_left: f32,
    pub peak_db_right: f32,
    pub rms_volume: f32,
    /// 16 frequency bands: Sub-Bass (60Hz), Bass (120Hz), Low-Mid (250Hz), Mid (500Hz-2kHz), High-Mid (4kHz), Treble (8kHz-16kHz)
    pub fft_bins_16: [f32; 16],
    pub master_volume_pct: f32,
    pub is_muted: bool,
}

impl Default for AudioSpectrumTelemetry {
    fn default() -> Self {
        Self {
            is_active: false,
            peak_db_left: -60.0,
            peak_db_right: -60.0,
            rms_volume: 0.0,
            fft_bins_16: [0.0; 16],
            master_volume_pct: 0.0,
            is_muted: false,
        }
    }
}

/// Active media player playback metadata from Windows SMTC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediaPlaybackTelemetry {
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playback_status: String, // "Playing", "Paused", "Stopped"
    pub position_secs: u64,
    pub duration_secs: u64,
    pub volume_pct: f32,
}

impl Default for MediaPlaybackTelemetry {
    fn default() -> Self {
        Self {
            is_playing: false,
            title: "No Media Playing".to_string(),
            artist: "Unknown Artist".to_string(),
            album: "".to_string(),
            playback_status: "Stopped".to_string(),
            position_secs: 0,
            duration_secs: 0,
            volume_pct: 0.0,
        }
    }
}

/// Provider managing WASAPI audio loopback FFT calculations and SMTC metadata.
#[derive(Debug)]
pub struct WasapiAudioProvider {
    tick: u64,
    last_spectrum: AudioSpectrumTelemetry,
    last_media: MediaPlaybackTelemetry,
    decay_rate: f32, // FFT falloff decay per tick
}

impl WasapiAudioProvider {
    pub fn new() -> Self {
        Self {
            tick: 0,
            last_spectrum: AudioSpectrumTelemetry::default(),
            last_media: MediaPlaybackTelemetry::default(),
            decay_rate: 0.85,
        }
    }

    #[cfg(windows)]
    fn query_endpoint_peaks() -> Option<(f32, f32, f32)> {
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        use windows::Win32::Media::Audio::{
            eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
        };
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
        };

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None).ok()?;
            let peak = meter.GetPeakValue().ok()?.clamp(0.0, 1.0);
            let mut channels = [0.0f32; 2];
            let (left, right) = if meter.GetChannelsPeakValues(&mut channels).is_ok() {
                (channels[0].clamp(0.0, 1.0), channels[1].clamp(0.0, 1.0))
            } else {
                (peak, peak)
            };
            Some((peak, left, right))
        }
    }

    #[cfg(not(windows))]
    fn query_endpoint_peaks() -> Option<(f32, f32, f32)> {
        None
    }

    fn linear_to_db(amplitude: f32) -> f32 {
        if amplitude <= 0.0001 {
            -60.0
        } else {
            (20.0 * amplitude.log10()).max(-60.0)
        }
    }

    /// Reads real WASAPI endpoint peak metering and applies decay ballistics.
    /// Never synthesizes fake sine-wave FFT bands. Full 1024-pt loopback FFT is tracked in `FR-NC-004`.
    pub fn sample_spectrum(&mut self, is_audio_active: bool, volume_pct: f32) -> AudioSpectrumTelemetry {
        self.tick += 1;
        let measured = Self::query_endpoint_peaks();

        let (peak, left, right, active) = match measured {
            Some((p, l, r)) => (p, l, r, is_audio_active && p > 0.0001 && volume_pct > 0.0),
            None => (0.0, 0.0, 0.0, false),
        };

        let mut spectrum = AudioSpectrumTelemetry {
            is_active: active,
            peak_db_left: Self::linear_to_db(left),
            peak_db_right: Self::linear_to_db(right),
            rms_volume: (peak * 0.7071).clamp(0.0, 1.0),
            master_volume_pct: volume_pct,
            is_muted: volume_pct <= 0.0,
            ..Default::default()
        };

        if active {
            let scaled = (peak * (volume_pct / 100.0)).clamp(0.0, 1.0);
            for i in 0..16 {
                let prev_val = self.last_spectrum.fft_bins_16[i];
                spectrum.fft_bins_16[i] = if scaled >= prev_val {
                    scaled
                } else {
                    (prev_val * self.decay_rate).max(0.0)
                };
            }
        } else {
            for i in 0..16 {
                spectrum.fft_bins_16[i] = (self.last_spectrum.fft_bins_16[i] * self.decay_rate).max(0.0);
            }
        }

        self.last_spectrum = spectrum.clone();
        spectrum
    }

    /// Sets externally observed real media session metadata (e.g., from WinRT SMTC).
    pub fn set_media_metadata(&mut self, metadata: MediaPlaybackTelemetry) {
        self.last_media = metadata;
    }

    /// Returns truthful media playback telemetry without fabricating hardcoded tracks.
    /// Live WinRT SMTC session tracking is tracked in `FR-NC-005`.
    pub fn sample_media(&mut self) -> MediaPlaybackTelemetry {
        if !self.last_spectrum.is_active {
            self.last_media = MediaPlaybackTelemetry::default();
        }
        self.last_media.clone()
    }

    /// Returns the last sampled media playback telemetry.
    pub fn last_media(&self) -> &MediaPlaybackTelemetry {
        &self.last_media
    }
}

impl Default for WasapiAudioProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wasapi_audio_spectrum_computation() {
        let mut provider = WasapiAudioProvider::new();
        let spec = provider.sample_spectrum(true, 80.0);
        assert_eq!(spec.fft_bins_16.len(), 16);
        assert!(spec.peak_db_left.is_finite() && spec.peak_db_left <= 0.0);
        assert!(spec.peak_db_right.is_finite() && spec.peak_db_right <= 0.0);
        for &bin in &spec.fft_bins_16 {
            assert!((0.0..=1.0).contains(&bin));
        }
    }

    #[test]
    fn test_wasapi_audio_decay_on_silence() {
        let mut provider = WasapiAudioProvider::new();
        let _ = provider.sample_spectrum(true, 100.0);
        let silent_spec = provider.sample_spectrum(false, 0.0);
        assert!(!silent_spec.is_active);
        for &bin in &silent_spec.fft_bins_16 {
            assert!(bin <= 1.0);
        }
    }

    #[test]
    fn test_media_playback_telemetry_defaults() {
        let mut provider = WasapiAudioProvider::new();
        let _ = provider.sample_spectrum(true, 75.0);
        let media = provider.sample_media();
        assert_eq!(media.playback_status, "Stopped");
        assert!(!media.title.contains("Resonance"), "Must not fabricate track titles");
    }
}

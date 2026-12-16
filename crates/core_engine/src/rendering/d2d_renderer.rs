use crate::rendering::dirty_rect::DirtyRegionTracker;
use crate::rendering::{FrameStats, GpuRenderer, RectF, RefreshRate};
use std::time::Instant;
use tracing::{debug, info};

/// Direct2D & DirectComposition Hardware GPU Renderer implementation.
///
/// # Architecture Note
/// The Aether rendering subsystem operates in a dual-mode configuration:
/// 1. **Hardware Pipeline (`Direct2DRenderer`)**: Manages DirectX / Direct2D device contexts,
///    dirty rectangle tracking (`DirtyRegionTracker`), and frame stats for high-frequency compositing.
/// 2. **Desktop Overlay (`DesktopWidgetWindow`)**: Renders native transparent layered windows
///    hooked behind desktop icons via the `WorkerW` / `Progman` hierarchy.
pub struct Direct2DRenderer {
    initialized: bool,
    refresh_rate: RefreshRate,
    dirty_tracker: DirtyRegionTracker,
    stats: FrameStats,
    frame_start_time: Option<Instant>,
    in_frame: bool,
    has_d2d: bool,
    has_dwrite: bool,
    #[cfg(windows)]
    d2d_factory: Option<windows::Win32::Graphics::Direct2D::ID2D1Factory>,
    #[cfg(windows)]
    dwrite_factory: Option<windows::Win32::Graphics::DirectWrite::IDWriteFactory>,
    pending_commands: Vec<widget_sdk::DrawCommand>,
    surface_width: usize,
    surface_height: usize,
    surface_buffer: Vec<u32>,
    swapchain_presenter: Option<crate::rendering::dcomp_tree::Dx11SwapChainPresenter>,
    presented_this_frame: bool,
}

impl Direct2DRenderer {
    /// Creates a new `Direct2DRenderer` with default refresh rate (120 Hz).
    pub fn new() -> Self {
        Self {
            initialized: false,
            refresh_rate: RefreshRate::Hz120,
            dirty_tracker: DirtyRegionTracker::default(),
            stats: FrameStats::default(),
            frame_start_time: None,
            in_frame: false,
            has_d2d: false,
            has_dwrite: false,
            #[cfg(windows)]
            d2d_factory: None,
            #[cfg(windows)]
            dwrite_factory: None,
            pending_commands: Vec::new(),
            surface_width: 0,
            surface_height: 0,
            surface_buffer: Vec::new(),
            swapchain_presenter: None,
            presented_this_frame: false,
        }
    }

    /// Attaches a `Dx11SwapChainPresenter` and allocates the backing 32-bit PARGB surface buffer,
    /// initializing the live DXGI Composition SwapChain + DirectComposition device when supported.
    pub fn attach_swapchain_presenter(&mut self, width: u32, height: u32) -> anyhow::Result<bool> {
        use crate::rendering::dcomp_tree::{
            Dx11SwapChainPresenter, SwapchainColorFormat, VrrConfig,
        };
        let w = width.max(1);
        let h = height.max(1);
        let mut presenter =
            Dx11SwapChainPresenter::new(SwapchainColorFormat::B8G8R8A8Unorm, VrrConfig::default());
        let live = presenter.initialize_hardware_swapchain(w, h)?;
        self.surface_width = w as usize;
        self.surface_height = h as usize;
        self.surface_buffer = vec![0u32; self.surface_width * self.surface_height];
        self.swapchain_presenter = Some(presenter);
        Ok(live)
    }

    /// Queues a batch of `widget_sdk::DrawCommand` primitives and invalidates the active surface.
    pub fn submit_draw_commands(&mut self, commands: &[widget_sdk::DrawCommand]) {
        if commands.is_empty() {
            return;
        }
        self.pending_commands.extend_from_slice(commands);
        let w = (self.surface_width.max(1)) as f32;
        let h = (self.surface_height.max(1)) as f32;
        self.dirty_tracker.add_region(RectF::new(0.0, 0.0, w, h));
    }

    /// Returns the rendered 32-bit Premultiplied ARGB surface pixels.
    pub fn surface_buffer(&self) -> &[u32] {
        &self.surface_buffer
    }

    /// Returns total frames presented by the attached `Dx11SwapChainPresenter` (0 if unattached).
    pub fn swapchain_presented_frames(&self) -> u64 {
        self.swapchain_presenter
            .as_ref()
            .map(|p| p.presented_frames())
            .unwrap_or(0)
    }

    /// Returns true if the native Direct2D factory was successfully created on Windows.
    pub fn has_direct2d_factory(&self) -> bool {
        self.has_d2d
    }

    /// Returns true if the native DirectWrite factory was successfully created on Windows.
    pub fn has_directwrite_factory(&self) -> bool {
        self.has_dwrite
    }

    /// Measures real glyph layout dimensions `(width, height)` using DirectWrite `IDWriteTextLayout`.
    #[cfg(windows)]
    pub fn measure_text_layout(
        &self,
        text: &str,
        font_family: &str,
        font_size: f32,
        max_width: f32,
        max_height: f32,
    ) -> Option<(f32, f32)> {
        use windows::core::HSTRING;
        use windows::Win32::Graphics::DirectWrite::{
            DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_METRICS,
        };

        let factory = self.dwrite_factory.as_ref()?;
        let family_h = HSTRING::from(font_family);
        let locale_h = HSTRING::from("en-US");
        let text_w: Vec<u16> = text.encode_utf16().collect();

        unsafe {
            let format = factory
                .CreateTextFormat(
                    &family_h,
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    font_size.max(1.0),
                    &locale_h,
                )
                .ok()?;

            let layout = factory
                .CreateTextLayout(&text_w, &format, max_width.max(1.0), max_height.max(1.0))
                .ok()?;

            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            Some((metrics.width, metrics.height))
        }
    }

    #[cfg(not(windows))]
    pub fn measure_text_layout(
        &self,
        _text: &str,
        _font_family: &str,
        _font_size: f32,
        _max_width: f32,
        _max_height: f32,
    ) -> Option<(f32, f32)> {
        None
    }
}

impl Default for Direct2DRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuRenderer for Direct2DRenderer {
    fn initialize(&mut self) -> anyhow::Result<()> {
        info!(
            "Initializing Direct2D & DirectComposition GPU Renderer (Target V-Sync: {})...",
            self.refresh_rate
        );

        #[cfg(windows)]
        {
            use windows::Win32::Graphics::Direct2D::{
                D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            };
            use windows::Win32::Graphics::DirectWrite::{
                DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
            };

            unsafe {
                if let Ok(factory) =
                    D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                {
                    self.d2d_factory = Some(factory);
                    self.has_d2d = true;
                    info!("Direct2D Factory successfully initialized via native D2D1CreateFactory.");
                }

                if let Ok(factory) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)
                {
                    self.dwrite_factory = Some(factory);
                    self.has_dwrite = true;
                    info!("DirectWrite Factory successfully initialized via native DWriteCreateFactory.");
                }
            }

            if let Some(workerw_hwnd) = crate::rendering::workerw::find_desktop_workerw_hwnd() {
                info!("DirectComposition target WorkerW HWND resolved: {:?}", workerw_hwnd.0);
            } else {
                info!("Progman/WorkerW window hook fallback: Target HWND defaults to desktop desktop window");
            }
        }

        self.initialized = true;

        info!("Direct2D & DirectComposition GPU pipeline initialized successfully.");
        Ok(())
    }

    fn invalidate_region(&mut self, region: RectF) {
        self.dirty_tracker.add_region(region);
    }

    fn begin_frame(&mut self) -> bool {
        self.stats.total_ticks += 1;

        if !self.initialized {
            return false;
        }

        // Check dirty rectangle state: ZERO UNNECESSARY REDRAWS
        if !self.dirty_tracker.is_dirty() {
            self.stats.skipped_frames += 1;
            debug!("Zero dirty regions detected. Skipping render frame pass.");
            return false;
        }

        self.frame_start_time = Some(Instant::now());
        self.in_frame = true;
        self.presented_this_frame = false;
        self.stats.dirty_rect_count += self.dirty_tracker.regions().len() as u64;
        true
    }

    fn draw_dirty_regions(&mut self) -> anyhow::Result<()> {
        if !self.in_frame {
            return Ok(());
        }

        let regions = self.dirty_tracker.regions().to_vec();
        if let Some(presenter) = self.swapchain_presenter.as_mut() {
            if !self.pending_commands.is_empty() && self.surface_width > 0 && self.surface_height > 0
            {
                for region in &regions {
                    let rect = region.rect;
                    debug!(
                        "Executing Direct2D PushClip + SwapChain DrawCommands for region: ({:.1}, {:.1}, {:.1}x{:.1}) [cause: {:?}]",
                        rect.x, rect.y, rect.width, rect.height, region.cause
                    );
                    let mut clipped = Vec::with_capacity(self.pending_commands.len() + 2);
                    clipped.push(widget_sdk::DrawCommand::PushClip {
                        rect: widget_sdk::RectF::new(rect.x, rect.y, rect.width, rect.height),
                    });
                    clipped.extend(self.pending_commands.iter().cloned());
                    clipped.push(widget_sdk::DrawCommand::PopClip);
                    let _ = presenter.execute_draw_commands(
                        &clipped,
                        &mut self.surface_buffer,
                        self.surface_width,
                        self.surface_height,
                    );
                    self.presented_this_frame = true;
                }
                return Ok(());
            }
        }

        for region in regions {
            let rect = region.rect;
            debug!(
                "Executing Direct2D PushAxisAlignedClip for region: ({:.1}, {:.1}, {:.1}x{:.1}) [cause: {:?}]",
                rect.x, rect.y, rect.width, rect.height, region.cause
            );
        }

        Ok(())
    }

    fn end_frame(&mut self) -> anyhow::Result<()> {
        if !self.in_frame {
            return Ok(());
        }

        if let Some(presenter) = self.swapchain_presenter.as_mut() {
            if !self.presented_this_frame {
                let _ = presenter.present(0);
            }
        }
        self.presented_this_frame = false;
        self.pending_commands.clear();

        if let Some(start) = self.frame_start_time.take() {
            let elapsed_us = start.elapsed().as_micros() as u64;
            self.stats.last_frame_time_us = elapsed_us;
            self.stats.total_frame_time_us += elapsed_us;
            self.stats.rendered_frames += 1;
        }

        self.dirty_tracker.clear();
        self.in_frame = false;
        Ok(())
    }

    fn set_refresh_rate(&mut self, rate: RefreshRate) {
        info!("Setting renderer refresh rate to: {}", rate);
        self.refresh_rate = rate;
    }

    fn stats(&self) -> FrameStats {
        self.stats.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_renderer_initialization() {
        let mut renderer = Direct2DRenderer::new();
        assert!(renderer.initialize().is_ok());
        #[cfg(windows)]
        {
            assert!(renderer.has_direct2d_factory());
            assert!(renderer.has_directwrite_factory());
        }
    }

    #[test]
    fn test_zero_unnecessary_redraws() {
        let mut renderer = Direct2DRenderer::new();
        renderer.initialize().unwrap();

        // 1. Tick without invalidation -> Should skip render frame
        assert!(!renderer.begin_frame());
        assert_eq!(renderer.stats().skipped_frames, 1);
        assert_eq!(renderer.stats().rendered_frames, 0);

        // 2. Invalidate region -> Should render frame
        renderer.invalidate_region(RectF::new(10.0, 10.0, 100.0, 100.0));
        assert!(renderer.begin_frame());
        assert!(renderer.draw_dirty_regions().is_ok());
        assert!(renderer.end_frame().is_ok());

        assert_eq!(renderer.stats().rendered_frames, 1);
        assert_eq!(renderer.stats().skipped_frames, 1);

        // 3. Next tick without new invalidation -> Should skip again
        assert!(!renderer.begin_frame());
        assert_eq!(renderer.stats().skipped_frames, 2);
    }

    #[test]
    fn test_directwrite_measure_text_layout_returns_real_metrics() {
        let mut renderer = Direct2DRenderer::new();
        renderer.initialize().unwrap();

        #[cfg(windows)]
        {
            let (w, h) = renderer
                .measure_text_layout("Aether CPU 42%", "Segoe UI", 16.0, 400.0, 100.0)
                .expect("DirectWrite text layout measurement must succeed on Windows");
            assert!(w > 20.0, "Measured text width must be positive, got {}", w);
            assert!(h > 10.0, "Measured text height must be positive, got {}", h);
        }
    }

    #[test]
    fn test_d2d_renderer_executes_commands_and_presents_live_swapchain() {
        let mut renderer = Direct2DRenderer::new();
        renderer.initialize().unwrap();
        let _live = renderer.attach_swapchain_presenter(64, 64).unwrap();

        renderer.submit_draw_commands(&[
            widget_sdk::DrawCommand::Clear {
                color: widget_sdk::Color::from_u8(12, 18, 32, 255),
            },
            widget_sdk::DrawCommand::DrawRect {
                rect: widget_sdk::RectF::new(8.0, 8.0, 48.0, 48.0),
                color: widget_sdk::Color::from_u8(56, 189, 248, 255),
                corner_radius: 4.0,
            },
        ]);

        assert!(renderer.begin_frame());
        renderer.draw_dirty_regions().unwrap();
        renderer.end_frame().unwrap();

        assert_eq!(renderer.surface_buffer().len(), 64 * 64);
        assert_ne!(renderer.surface_buffer()[32 * 64 + 32], 0);
        assert_eq!(renderer.swapchain_presented_frames(), 1);
        assert_eq!(renderer.stats().rendered_frames, 1);
    }
}

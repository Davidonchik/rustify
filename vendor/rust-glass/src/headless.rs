//! Runs an app without a window: scripted input, fixed time steps, pixels
//! back. Use it for tests and to render screenshots.

use crate::app::{App, FrameInfo, FrameTimes, Peaks, run_ui};
use crate::context::Context;
use crate::geometry::vec2;
use crate::gpu::{Gpu, Renderer};
use crate::input::Event;

/// An app host without a window, for tests and screenshots.
///
/// It still needs a GPU. Time only moves when you call [`Headless::step`].
pub struct Headless {
    /// The window state, for reading what widgets did.
    pub ctx: Context,
    gpu: Gpu,
    renderer: Renderer,
    target: wgpu::Texture,
    see_through: bool,
    view: wgpu::TextureView,
    size: (u32, u32),
    ppp: f32,
    time: f64,
    /// Timings of the last frame.
    pub info: FrameInfo,
    peaks: Peaks,
}

impl Headless {
    /// Creates a host that renders `width` by `height` pixels at
    /// `pixels_per_point`.
    ///
    /// # Errors
    ///
    /// Returns an error when no graphics adapter is available.
    pub fn new(width: u32, height: u32, pixels_per_point: f32) -> Result<Self, String> {
        Self::with(width, height, pixels_per_point, false)
    }

    /// The same for an app that is [`see_through`](App::see_through). The
    /// renderer keeps other formats then, and [`Self::pixels`] are clear where
    /// the desktop would show, with their color multiplied by the opacity.
    ///
    /// # Errors
    ///
    /// Returns an error when no graphics adapter is available.
    pub fn new_see_through(width: u32, height: u32, pixels_per_point: f32) -> Result<Self, String> {
        Self::with(width, height, pixels_per_point, true)
    }

    fn with(width: u32, height: u32, ppp: f32, see_through: bool) -> Result<Self, String> {
        // The processor draws, which shows how much work a frame is on every computer alike.
        let software = std::env::var_os("RUST_GLASS_SOFTWARE").is_some_and(|v| v != "0");
        let gpu = if software { Gpu::new_software(Gpu::instance(), None, true) } else { Gpu::new(Gpu::instance(), None, true) }?;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let renderer = Renderer::new(&gpu, format, see_through);
        let mut ctx = Context::new();
        ctx.quality = crate::Quality::Full;
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("headless"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Ok(Self {
            ctx,
            gpu,
            renderer,
            view: target.create_view(&Default::default()),
            target,
            see_through,
            size: (width, height),
            ppp,
            time: 0.0,
            info: FrameInfo::default(),
            peaks: Peaks::default(),
        })
    }

    /// Returns the name and backend of the GPU in use.
    pub fn describe(&self) -> String {
        self.gpu.describe()
    }

    /// Advances time by `dt` seconds, runs one frame of `app` with `events` and
    /// renders it.
    pub fn step(&mut self, app: &mut dyn App, dt: f64, events: &[Event]) {
        self.time += dt;
        let ppp = self.ppp * app.zoom();
        let size = vec2(self.size.0 as f32, self.size.1 as f32) / ppp;
        let t0 = std::time::Instant::now();
        run_ui(&mut self.ctx, app, &self.info, size, ppp, self.time, events);
        self.info.ui_ms = t0.elapsed().as_secs_f32() * 1000.0;
        for u in self.ctx.uploads.drain(..) {
            self.renderer.upload_image(u);
        }
        self.renderer.upload_atlas(&mut self.ctx.text);
        for id in self.ctx.removed_images.drain(..) {
            self.renderer.remove_image(id);
        }
        let view = &self.view;
        let t1 = std::time::Instant::now();
        self.renderer.render(&self.ctx.paint.data, view, self.size.0, self.size.1);
        self.info.encode_ms = t1.elapsed().as_secs_f32() * 1000.0;
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let stats = self.renderer.poll_stats();
        self.ctx.apply_stats(stats);
        self.info.gpu = self.renderer.frame_stats;
        let last = FrameTimes {
            ui_ms: self.info.ui_ms,
            encode_ms: self.info.encode_ms,
            gpu_ms: self.info.gpu.gpu_ms_last,
            interval_ms: (dt * 1000.0) as f32,
        };
        self.info.last = last;
        self.info.peak = self.peaks.add(self.time, last);
    }

    /// What happens to a window that is closed for a while and then opened again: everything on the
    /// graphics card goes, and the app loads its images again.
    pub fn sleep(&mut self, app: &mut dyn App) {
        self.ctx.forget_drawing();
        app.sleep(&mut self.ctx);
        self.renderer = Renderer::new(&self.gpu, self.target.format(), self.see_through);
        app.awake(&mut self.ctx);
    }

    /// Runs frames of 1/60 second until nothing animates any more, for at most
    /// `max` seconds. Frames asked for later with
    /// [`Context::request_repaint_after`](crate::Context::request_repaint_after)
    /// count too, as long as they fall before the end.
    pub fn settle(&mut self, app: &mut dyn App, max: f64) {
        let end = self.time + max;
        let mut quiet = 0;
        while self.time < end && quiet < 6 {
            self.step(app, 1.0 / 60.0, &[]);
            let waiting = self.ctx.repaint_deadline().is_some_and(|at| at <= end);
            quiet = if self.ctx.wants_repaint() || waiting { 0 } else { quiet + 1 };
        }
    }

    /// Draws every frame in full when `on`, instead of only the part that
    /// changed. Use it to time how long a whole frame takes.
    pub fn set_full_redraw(&mut self, on: bool) {
        self.renderer.set_full_redraw(on);
    }

    /// Draws the inside of large blurred glass at half resolution when `on`,
    /// the default. Turn it off to compare with a frame drawn at full
    /// resolution everywhere.
    pub fn set_half_resolution(&mut self, on: bool) {
        self.renderer.set_half_resolution(on);
    }

    /// Returns `true` if the last frame was drawn only in part, because the
    /// rest did not change.
    pub fn last_frame_partial(&self) -> bool {
        let (w, h) = (self.size.0.next_multiple_of(32) as u64, self.size.1.next_multiple_of(32) as u64);
        self.info.gpu.redrawn_px < w * h
    }

    /// Returns the pixels of the last frame, row by row, in RGBA order with 8
    /// bits per channel.
    pub fn pixels(&self) -> Vec<u8> {
        let (w, h) = self.size;
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buf = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixels"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.gpu.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        if let Ok(view) = buf.slice(..).get_mapped_range() {
            for y in 0..h {
                let a = (y * row) as usize;
                out.extend_from_slice(&view[a..a + (w * 4) as usize]);
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// Glass over stripes, clear or blurred.
    struct Pane(f32);
    impl App for Pane {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            for i in 0..20 {
                ctx.background().fill(Rect::from_min_size(vec2(i as f32 * 20., 0.), vec2(9., 200.)), 0., Color::WHITE);
            }
            let mut g = Glass::new(Rect::from_min_size(vec2(60., 40.), vec2(260., 120.)), 20., Material { blur: self.0, ..ctx.theme.regular });
            ctx.prepare_glass(Id::new("pane"), &mut g, false);
            ctx.background().glass(&g)
        }
    }
    fn drawn(host: &mut Headless, blur: f32) -> Vec<u8> {
        for _ in 0..120 {
            host.step(&mut Pane(blur), 0.016, &[]);
        }
        host.pixels()
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn glass_that_turns_clear_reads_the_sharp_backdrop() {
        for see_through in [false, true] {
            let new = || Headless::with(400, 200, 1., see_through).unwrap();
            let (clear, blurred) = (drawn(&mut new(), 0.5), drawn(&mut new(), 24.));
            assert_ne!(clear, blurred);
            let mut host = new();
            for (blur, wanted) in [(24., &blurred), (0.5, &clear), (24., &blurred), (0.5, &clear)] {
                let off = drawn(&mut host, blur).iter().zip(wanted).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(off <= Some(1), "blur {blur}, see through {see_through}: {off:?} off");
            }
        }
    }

    /// Glass over an opaque page shows the page, not the clear color kept for a see-through window.
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn glass_over_an_opaque_page_ignores_the_clear_color() {
        struct Page;
        impl App for Page {
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                let screen = ctx.screen;
                ctx.background().fill(screen, 0., Color::hex(0x101010));
                let mut g = Glass::new(
                    Rect::from_min_size(vec2(20., 20.), vec2(120., 80.)),
                    16.,
                    Material { blur: 8., ..ctx.theme.regular },
                );
                ctx.prepare_glass(Id::new("pane"), &mut g, false);
                ctx.background().glass(&g)
            }
        }
        let mut host = Headless::new(160, 120, 1.).unwrap();
        host.ctx.theme.dark = true;
        host.ctx.clear_color = Color::hex(0xff00ff).alpha(1.);
        for _ in 0..30 {
            host.step(&mut Page, 0.016, &[]);
        }
        let px = host.pixels();
        let i = ((60 * 160 + 80) * 4) as usize;
        let (r, g, b) = (px[i], px[i + 1], px[i + 2]);
        assert!(r < 100 && b < 100, "glass took the clear color: {r} {g} {b}");
        assert!(g + 12 >= r && g + 12 >= b, "glass should be neutral: {r} {g} {b}");
    }

    /// The soft image pipeline is made on first use and draws a blurred, tinted picture.
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_soft_image_draws_with_its_lazily_made_pipeline() {
        struct Page(Option<ImageId>);
        impl App for Page {
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                if self.0.is_none() {
                    let mut pixels = Vec::new();
                    for y in 0..8 {
                        for x in 0..8 {
                            let c = if (x + y) % 2 == 0 { [255, 80, 40, 255] } else { [40, 120, 255, 255] };
                            pixels.extend_from_slice(&c);
                        }
                    }
                    self.0 = Some(ctx.add_image(8, 8, pixels));
                }
                let screen = ctx.screen;
                let mut p = ctx.background();
                p.fill(screen, 0., Color::BLACK);
                p.soft_image(
                    Rect::from_min_size(vec2(20., 20.), vec2(80., 60.)),
                    self.0.unwrap(),
                    Rect { min: vec2(0., 0.), max: vec2(1., 1.) },
                    Color::WHITE,
                    4.,
                    8.,
                    0.2,
                    0.2,
                    0.,
                    0.,
                    0.,
                );
            }
        }
        let mut host = Headless::new(120, 100, 1.).unwrap();
        host.ctx.theme.dark = true;
        host.step(&mut Page(None), 0.016, &[]);
        let px = host.pixels();
        let lit = px.chunks_exact(4).filter(|p| p[0] > 20 || p[1] > 20 || p[2] > 20).count();
        assert!(lit > 500, "the soft image was not drawn: {lit} lit pixels");
    }

    /// A page that scrolls below glass, over layers as large as the window that seldom change.
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn what_lies_still_below_a_page_looks_the_same_when_it_is_kept() {
        struct Layers(crate::ImageId, u32);
        impl App for Layers {
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                self.1 += 1;
                let (all, n) = (ctx.screen, self.1);
                let top = if n < 60 { Color::hex(0x4a1fa8) } else { Color::hex(0x1f6ea8) };
                let mut p = ctx.background();
                p.image(all, 0., self.0, Rect::from_min_size(Vec2::ZERO, vec2(1., 1.)), Color::WHITE);
                p.gradient(all, 0., top.fade(0.4), Color::black(0.6), vec2(0.3, 1.));
                p.gradient(all, 0., Color::black(0.3), Color::black(0.), vec2(0., 1.));
                for i in 0..12 {
                    let y = i as f32 * 40. - (n % 90) as f32 * 1.7;
                    p.shadow(Rect::from_min_size(vec2(20., y), vec2(300., 30.)), 8., 6., Color::black(0.4));
                    p.fill(Rect::from_min_size(vec2(20., y), vec2(300., 30.)), 8., Color::white(0.1 + 0.05 * i as f32));
                }
                let mut g = Glass::new(Rect::from_min_size(vec2(60., 40.), vec2(200., 110.)), 20., ctx.theme.regular);
                ctx.prepare_glass(Id::new("pane"), &mut g, false);
                ctx.background().glass(&g)
            }
        }
        for see_through in [false, true] {
            let run = |full: bool| {
                let mut host = Headless::with(400, 200, 1., see_through).unwrap();
                host.set_full_redraw(full);
                let pixels = (0..16u32).flat_map(|i| [(i * 16) as u8, (255 - i * 9) as u8, 120, 255]).collect();
                let mut page = Layers(host.ctx.add_image(4, 4, pixels), 0);
                let mut out = Vec::new();
                for n in 0..100 {
                    // The light of the glass follows the pointer.
                    host.step(&mut page, 0.016, &[Event::PointerMoved(vec2(n as f32 * 4., 30.))]);
                    out.push((host.pixels(), host.info.gpu.kept));
                }
                out
            };
            let (kept, whole) = (run(false), run(true));
            assert!(kept[40].1 == 3 && kept[90].1 == 3 && whole.iter().all(|f| f.1 == 0), "{} {}", kept[40].1, kept[90].1);
            for (n, (a, b)) in kept.iter().zip(&whole).enumerate() {
                assert!(a.0 == b.0, "frame {n}, see through {see_through}");
            }
        }
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_window_looks_the_same_after_it_was_closed() {
        #[derive(Default)]
        struct Page(Option<crate::ImageId>, u8);
        impl Page {
            fn load(&mut self, ctx: &mut Context) {
                self.0 = Some(ctx.add_image(2, 2, [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255; 4]].concat()));
            }
        }
        impl App for Page {
            fn sleep(&mut self, _: &mut Context) {
                self.0 = None;
                self.1 += 1
            }
            fn awake(&mut self, ctx: &mut Context) {
                self.load(ctx)
            }
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                let mut p = ctx.background();
                p.image(Rect::from_min_size(vec2(4., 4.), vec2(60., 60.)), 8., self.0.unwrap(), Rect::from_min_size(Vec2::ZERO, vec2(1., 1.)), Color::WHITE);
                p.icon(vec2(100., 30.), 24., Icon::Play, Color::WHITE);
                let l = ctx.text.layout("After a while", &TextStyle::new(16.));
                ctx.background().text(vec2(80., 60.), &l, Color::WHITE);
            }
        }
        let (mut host, mut page) = (Headless::new(240, 90, 1.).unwrap(), Page::default());
        host.ctx.clear_color = Color::black(1.);
        // Numbers of images go on where they were.
        for _ in 0..3 {
            let id = host.ctx.add_image(1, 1, vec![0; 4]);
            host.ctx.remove_image(id)
        }
        page.load(&mut host.ctx);
        host.step(&mut page, 0.016, &[]);
        let before = host.pixels();
        assert!(before.iter().filter(|v| **v > 200).count() > 9000);
        for n in 1..4 {
            // One that arrives meanwhile has nowhere to go.
            host.ctx.add_image(1, 1, vec![9; 4]);
            host.sleep(&mut page);
            assert_eq!(page.1, n);
            host.step(&mut page, 0.016, &[]);
            assert!(host.pixels() == before, "round {n}");
        }
    }
}

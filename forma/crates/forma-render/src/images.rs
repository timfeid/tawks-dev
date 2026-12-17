//! GPU RGBA Image Atlas + async HTTP/file image decoder + procedural `avatar://<seed>` generator.

use image::imageops::FilterType;
use image::AnimationDecoder;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use winit::event_loop::EventLoopProxy;

enum ImageJob {
    FetchHttp {
        cache_key: String,
        url: String,
        tw: u32,
        th: u32,
        cover: bool,
        tx: Sender<LoadedImage>,
        proxy: Option<EventLoopProxy<()>>,
        notified: Arc<AtomicBool>,
    },
    RasterizeSvg {
        cache_key: String,
        src_url: String,
        raw_bytes: Arc<Vec<u8>>,
        tw: u32,
        th: u32,
        cover: bool,
        tx: Sender<LoadedImage>,
        proxy: Option<EventLoopProxy<()>>,
        notified: Arc<AtomicBool>,
    },
    ResizeRaw {
        cache_key: String,
        src_url: String,
        raw_img: Arc<image::DynamicImage>,
        tw: u32,
        th: u32,
        cover: bool,
        tx: Sender<LoadedImage>,
        proxy: Option<EventLoopProxy<()>>,
        notified: Arc<AtomicBool>,
    },
}

fn shared_http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(8))
            .max_idle_connections(16)
            .max_idle_connections_per_host(6)
            .build()
    })
}

fn enqueue_image_job(job: ImageJob) {
    static POOL: OnceLock<Arc<(Mutex<VecDeque<ImageJob>>, Condvar)>> = OnceLock::new();
    let q = POOL.get_or_init(|| {
        let shared = Arc::new((Mutex::new(VecDeque::<ImageJob>::new()), Condvar::new()));
        let n_workers = 6usize;
        for wi in 0..n_workers {
            let shared_w = shared.clone();
            let _ = std::thread::Builder::new()
                .name(format!("forma-img-{wi}"))
                .spawn(move || loop {
                    let job = {
                        let (lock, cvar) = &*shared_w;
                        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while guard.is_empty() {
                            guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                        }
                        guard.pop_front()
                    };
                    let Some(job) = job else { continue };
                    match job {
                        ImageJob::FetchHttp {
                            cache_key,
                            url,
                            tw,
                            th,
                            cover,
                            tx,
                            proxy,
                            notified,
                        } => {
                            let (rgba, svg_raw, raw_img, anim_frames) =
                                fetch_and_decode_http(&url, tw, th, cover);
                            let _ = tx.send(LoadedImage {
                                cache_key,
                                src_url: url,
                                svg_raw: svg_raw.map(Arc::new),
                                raw_img: raw_img.map(Arc::new),
                                rgba,
                                anim_frames,
                            });
                            if !notified.swap(true, Ordering::AcqRel) {
                                if let Some(p) = proxy {
                                    let _ = p.send_event(());
                                }
                            }
                        }
                        ImageJob::RasterizeSvg {
                            cache_key,
                            src_url,
                            raw_bytes,
                            tw,
                            th,
                            cover,
                            tx,
                            proxy,
                            notified,
                        } => {
                            let rgba = rasterize_svg_fitted(&raw_bytes, tw, th, cover);
                            let _ = tx.send(LoadedImage {
                                cache_key,
                                src_url,
                                svg_raw: None,
                                raw_img: None,
                                rgba,
                                anim_frames: None,
                            });
                            if !notified.swap(true, Ordering::AcqRel) {
                                if let Some(p) = proxy {
                                    let _ = p.send_event(());
                                }
                            }
                        }
                        ImageJob::ResizeRaw {
                            cache_key,
                            src_url,
                            raw_img,
                            tw,
                            th,
                            cover,
                            tx,
                            proxy,
                            notified,
                        } => {
                            let rgba = Some(resize_lanczos_fitted(&raw_img, tw, th, cover));
                            let _ = tx.send(LoadedImage {
                                cache_key,
                                src_url,
                                svg_raw: None,
                                raw_img: None,
                                rgba,
                                anim_frames: None,
                            });
                            if !notified.swap(true, Ordering::AcqRel) {
                                if let Some(p) = proxy {
                                    let _ = p.send_event(());
                                }
                            }
                        }
                    }
                });
        }
        shared
    });
    let (lock, cvar) = &**q;
    if let Ok(mut guard) = lock.lock() {
        guard.push_back(job);
        cvar.notify_one();
    }
}

static COLOR_EMOJI_FONT: OnceLock<Option<&'static [u8]>> = OnceLock::new();

#[cfg(unix)]
fn mmap_readonly_static(path: &str) -> Option<&'static [u8]> {
    use std::os::unix::io::AsRawFd;
    extern "C" {
        fn mmap(
            addr: *mut std::ffi::c_void,
            len: usize,
            prot: std::ffi::c_int,
            flags: std::ffi::c_int,
            fd: std::ffi::c_int,
            offset: i64,
        ) -> *mut std::ffi::c_void;
    }
    const PROT_READ: std::ffi::c_int = 1;
    const MAP_PRIVATE: std::ffi::c_int = 2;
    const MAP_FAILED: *mut std::ffi::c_void = !0usize as *mut std::ffi::c_void;

    let file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len() as usize;
    if len == 0 {
        return None;
    }
    // SAFETY: Read-only private mapping of an immutable system font file kept for process lifetime;
    // maps directly from the OS shared page cache (~0 MB private heap instead of copying 180 MB!).
    let ptr = unsafe { mmap(std::ptr::null_mut(), len, PROT_READ, MAP_PRIVATE, file.as_raw_fd(), 0) };
    if ptr.is_null() || ptr == MAP_FAILED {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(ptr as *const u8, len) })
}

fn color_emoji_font_bytes() -> Option<&'static [u8]> {
    *COLOR_EMOJI_FONT.get_or_init(|| {
        for p in [
            "/System/Library/Fonts/Apple Color Emoji.ttc",
            "/Library/Fonts/NotoColorEmoji.ttf",
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
            "C:\\Windows\\Fonts\\seguiemj.ttf",
        ] {
            #[cfg(unix)]
            if let Some(mapped) = mmap_readonly_static(p) {
                return Some(mapped);
            }
            #[cfg(not(unix))]
            if let Ok(b) = std::fs::read(p) {
                return Some(Box::leak(b.into_boxed_slice()));
            }
        }
        None
    })
}

pub fn rasterize_color_emoji(emoji: &str, target_px: u32) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = color_emoji_font_bytes()?;
    let font = swash::FontRef::from_index(bytes, 0)?;
    let mut shape_cx = swash::shape::ShapeContext::new();
    let mut shaper = shape_cx.builder(font).size(96.0).build();
    shaper.add_str(emoji);
    let mut gid: Option<u16> = None;
    shaper.shape_with(|cluster| {
        for g in cluster.glyphs {
            if g.id != 0 && gid.is_none() {
                gid = Some(g.id);
            }
        }
    });
    let gid = gid.or_else(|| {
        emoji
            .chars()
            .filter(|&c| c != '\u{FE0F}' && c != '\u{200D}')
            .find_map(|c| {
                let id = font.charmap().map(c);
                if id != 0 { Some(id) } else { None }
            })
    })?;
    let mut scale_cx = swash::scale::ScaleContext::new();
    let mut scaler = scale_cx.builder(font).size(96.0).build();
    let img = swash::scale::Render::new(&[
        swash::scale::Source::ColorBitmap(swash::scale::StrikeWith::BestFit),
        swash::scale::Source::ColorOutline(0),
    ])
    .render(&mut scaler, gid)?;
    let w = img.placement.width;
    let h = img.placement.height;
    if w == 0 || h == 0 || img.data.len() < (w * h * 4) as usize {
        return None;
    }
    let dyn_img = image::RgbaImage::from_raw(w, h, img.data)?;
    let dim = target_px.clamp(16, 128);
    let resized = image::DynamicImage::ImageRgba8(dyn_img)
        .resize(dim, dim, FilterType::Lanczos3)
        .to_rgba8();
    let (rw, rh) = resized.dimensions();
    Some((rw, rh, resized.into_raw()))
}

pub const IMAGE_ATLAS_SIZE: u32 = 4096;
const MAX_IMAGE_DIM: u32 = 1280;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct CachedImage {
    pub uv: [f32; 4],
    pub w: u32,
    pub h: u32,
}

enum ImageEntry {
    Loading,
    Failed,
    Ready(CachedImage),
}

struct AnimatedGif {
    ax: u32,
    ay: u32,
    w: u32,
    h: u32,
    frames: Vec<(u32, Arc<Vec<u8>>)>,
    idx: usize,
    next_at: Instant,
    touched: bool,
}

struct LoadedImage {
    cache_key: String,
    src_url: String,
    svg_raw: Option<Arc<Vec<u8>>>,
    raw_img: Option<Arc<image::DynamicImage>>,
    rgba: Option<(u32, u32, Vec<u8>)>,
    anim_frames: Option<(u32, u32, Vec<(u32, Arc<Vec<u8>>)>)>,
}

pub struct DirectCanvasUpload {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub stride_w: u32,
    pub data: Arc<Vec<u8>>,
}

pub struct PendingImageBlit {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub stride_w: u32,
    pub data: Vec<u8>,
}

pub struct ImageAtlas {
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    cache: HashMap<String, ImageEntry>,
    key_buf: String,
    svg_sources: HashMap<String, Arc<Vec<u8>>>,
    raw_images: HashMap<String, Arc<image::DynamicImage>>,
    anim_gifs: HashMap<String, AnimatedGif>,
    canvas_slots: HashMap<String, (u64, u32, u32, u32, u32, CachedImage)>,
    direct_uploads: HashMap<String, DirectCanvasUpload>,
    active_canvases: Vec<(String, bool, u32, u32, u32)>,
    pending_yuv: Option<forma_core::YuvFrame>,
    pub dirty: bool,
    needs_clear: bool,
    pending_blits: Vec<PendingImageBlit>,
    tx: Sender<LoadedImage>,
    rx: Receiver<LoadedImage>,
    proxy: Option<EventLoopProxy<()>>,
    redraw_notified: Arc<AtomicBool>,
}

impl ImageAtlas {
    pub fn new(proxy: Option<EventLoopProxy<()>>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            cache: HashMap::new(),
            key_buf: String::with_capacity(128),
            svg_sources: HashMap::new(),
            raw_images: HashMap::new(),
            anim_gifs: HashMap::new(),
            canvas_slots: HashMap::new(),
            direct_uploads: HashMap::new(),
            active_canvases: Vec::new(),
            pending_yuv: None,
            dirty: false,
            needs_clear: false,
            pending_blits: Vec::new(),
            tx,
            rx,
            proxy,
            redraw_notified: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Zero-copy update of a dynamic GPU `Canvas` surface: queues a direct tightly-packed
    /// `write_texture` upload into the reserved atlas slot without copying through `self.pixels`.
    pub fn update_canvas(
        &mut self,
        key: &str,
        version: u64,
        w: u32,
        h: u32,
        rgba: Arc<Vec<u8>>,
    ) -> Option<CachedImage> {
        let max_dim = IMAGE_ATLAS_SIZE.saturating_sub(2);
        let gw = w.clamp(1, max_dim);
        let gh = h.clamp(1, max_dim);
        if rgba.len() < (w * h * 4) as usize {
            return None;
        }
        let inv = 1.0 / IMAGE_ATLAS_SIZE as f32;
        if let Some((prev_ver, ax, ay, cap_w, cap_h, cached)) = self.canvas_slots.get_mut(key) {
            if gw <= *cap_w && gh <= *cap_h {
                if *prev_ver == version && cached.w == gw && cached.h == gh {
                    return Some(*cached);
                }
                *prev_ver = version;
                let (ax_v, ay_v) = (*ax, *ay);
                *cached = CachedImage {
                    uv: [
                        ax_v as f32 * inv,
                        ay_v as f32 * inv,
                        (ax_v + gw) as f32 * inv,
                        (ay_v + gh) as f32 * inv,
                    ],
                    w: gw,
                    h: gh,
                };
                let cached_v = *cached;
                self.direct_uploads.insert(
                    key.to_string(),
                    DirectCanvasUpload {
                        x: ax_v,
                        y: ay_v,
                        w: gw,
                        h: gh,
                        stride_w: w,
                        data: rgba,
                    },
                );
                return Some(cached_v);
            }
        }
        // Pre-reserve up to 1920x1080 ONLY for live video/screen/emulator canvases so adaptive
        // WebRTC resolution ramps reuse the same slot without blowing up the atlas for HiDPI thumbnails.
        let is_video_surface = key.contains("video")
            || key.contains("screen")
            || key.contains("stage-frame")
            || key.contains("emu");
        let want_cap_w = if is_video_surface && gw >= 320 && gh >= 180 {
            gw.max(1920).min(max_dim)
        } else {
            gw
        };
        let want_cap_h = if is_video_surface && gw >= 320 && gh >= 180 {
            gh.max(1080).min(max_dim)
        } else {
            gh
        };
        let (cap_w, cap_h) = if self.cursor_y + want_cap_h + 1 < IMAGE_ATLAS_SIZE {
            (want_cap_w, want_cap_h)
        } else {
            (gw, gh)
        };
        if self.cursor_x + cap_w + 1 >= IMAGE_ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 1;
            self.shelf_h = 0;
        }
        if self.cursor_y + cap_h + 1 >= IMAGE_ATLAS_SIZE {
            self.reset_atlas();
        }
        if self.cursor_y + cap_h + 1 >= IMAGE_ATLAS_SIZE {
            return None;
        }
        let ax = self.cursor_x;
        let ay = self.cursor_y;
        self.cursor_x += cap_w + 1;
        self.shelf_h = self.shelf_h.max(cap_h);
        self.direct_uploads.insert(
            key.to_string(),
            DirectCanvasUpload {
                x: ax,
                y: ay,
                w: gw,
                h: gh,
                stride_w: w,
                data: rgba,
            },
        );
        let cached = CachedImage {
            uv: [
                ax as f32 * inv,
                ay as f32 * inv,
                (ax + gw) as f32 * inv,
                (ay + gh) as f32 * inv,
            ],
            w: gw,
            h: gh,
        };
        self.canvas_slots
            .insert(key.to_string(), (version, ax, ay, cap_w, cap_h, cached));
        Some(cached)
    }

    pub fn take_direct_uploads(&mut self) -> Vec<DirectCanvasUpload> {
        self.direct_uploads.drain().map(|(_, v)| v).collect()
    }

    pub fn begin_frame_canvases(&mut self) {
        self.active_canvases.clear();
        self.pending_yuv = None;
        for gif in self.anim_gifs.values_mut() {
            gif.touched = false;
        }
    }

    pub fn has_touched_animated_gifs(&self) -> bool {
        self.anim_gifs
            .values()
            .any(|g| g.touched && g.frames.len() > 1)
    }

    pub fn record_yuv_canvas(&mut self, key: &str, frame: forma_core::YuvFrame) {
        let aspect_bits = forma_core::read_canvas_display_aspect(key)
            .unwrap_or(0.0)
            .to_bits();
        self.active_canvases
            .push((key.to_string(), true, frame.w, frame.h, aspect_bits));
        self.pending_yuv = Some(frame);
    }

    pub fn record_rgba_canvas(&mut self, key: &str, w: u32, h: u32) {
        let aspect_bits = forma_core::read_canvas_display_aspect(key)
            .unwrap_or(0.0)
            .to_bits();
        self.active_canvases
            .push((key.to_string(), false, w, h, aspect_bits));
    }

    pub fn active_canvases(&self) -> &[(String, bool, u32, u32, u32)] {
        &self.active_canvases
    }

    pub fn take_pending_yuv(&mut self) -> Option<forma_core::YuvFrame> {
        self.pending_yuv.take()
    }

    pub fn take_pending_blits(&mut self) -> (bool, Vec<PendingImageBlit>) {
        if !self.dirty && !self.needs_clear {
            return (false, Vec::new());
        }
        self.dirty = false;
        let clear = std::mem::take(&mut self.needs_clear);
        let blits = std::mem::take(&mut self.pending_blits);
        (clear, blits)
    }

    pub fn has_pending(&self) -> bool {
        self.cache
            .values()
            .any(|e| matches!(e, ImageEntry::Loading))
    }

    /// Drain any background-decoded HTTP/file images and pack them into the GPU atlas.
    pub fn poll_loaded(&mut self) -> bool {
        self.redraw_notified.store(false, Ordering::Release);
        let mut any = false;
        while let Ok(msg) = self.rx.try_recv() {
            any = true;
            if let Some(svg_bytes) = msg.svg_raw {
                self.svg_sources.insert(msg.src_url.clone(), svg_bytes);
            }
            if let Some(raw_img) = msg.raw_img {
                if self.raw_images.len() >= 40 && !self.raw_images.contains_key(&msg.src_url) {
                    self.raw_images.clear();
                }
                self.raw_images.insert(msg.src_url.clone(), raw_img);
            }
            if let Some((w, h, frames)) = msg.anim_frames {
                if !frames.is_empty() {
                    let first_delay = frames[0].0.clamp(20, 1000);
                    let (ax, ay, cached) = self.pack_rgba_with_origin(w, h, &frames[0].1);
                    self.cache.insert(msg.cache_key.clone(), ImageEntry::Ready(cached));
                    if frames.len() > 1 {
                        self.anim_gifs.insert(
                            msg.cache_key,
                            AnimatedGif {
                                ax,
                                ay,
                                w,
                                h,
                                frames,
                                idx: 0,
                                next_at: Instant::now() + Duration::from_millis(first_delay as u64),
                                touched: true,
                            },
                        );
                    }
                    continue;
                }
            }
            if let Some((w, h, rgba)) = msg.rgba {
                let cached = self.pack_rgba(w, h, &rgba);
                self.cache.insert(msg.cache_key, ImageEntry::Ready(cached));
            } else if msg.src_url.contains("/avatar") {
                let (w, h, rgba) = generate_procedural_avatar(&msg.src_url, 64);
                let cached = self.pack_rgba(w, h, &rgba);
                self.cache.insert(msg.cache_key, ImageEntry::Ready(cached));
            } else {
                self.cache.insert(msg.cache_key, ImageEntry::Failed);
            }
        }
        any
    }

    /// Advance any animated GIFs that were drawn during the current frame, queuing direct
    /// sub-rect GPU texture uploads and returning the soonest next-frame wait duration.
    pub fn advance_animated_gifs(&mut self, now: Instant) -> Option<Duration> {
        static IS_PARITY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *IS_PARITY.get_or_init(|| {
            std::env::var("FORMA_PARITY_PORT")
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        }) {
            return None;
        }
        let mut soonest: Option<Duration> = None;
        for (key, gif) in self.anim_gifs.iter_mut() {
            if !gif.touched {
                continue;
            }
            if gif.frames.len() <= 1 {
                continue;
            }
            if now >= gif.next_at {
                gif.idx = (gif.idx + 1) % gif.frames.len();
                let (delay_ms, ref data) = gif.frames[gif.idx];
                self.direct_uploads.insert(
                    format!("gif::{key}"),
                    DirectCanvasUpload {
                        x: gif.ax,
                        y: gif.ay,
                        w: gif.w,
                        h: gif.h,
                        stride_w: gif.w,
                        data: data.clone(),
                    },
                );
                let d = Duration::from_millis(delay_ms.clamp(20, 1000) as u64);
                gif.next_at = now + d;
                soonest = Some(match soonest {
                    Some(cur) => cur.min(d),
                    None => d,
                });
            } else {
                let rem = gif.next_at.saturating_duration_since(now).max(Duration::from_millis(16));
                soonest = Some(match soonest {
                    Some(cur) => cur.min(rem),
                    None => rem,
                });
            }
        }
        soonest
    }

    #[allow(dead_code)]
    pub fn get_or_load(&mut self, src: &str) -> Option<CachedImage> {
        self.get_or_load_fitted(src, 128, 128, false)
    }

    #[allow(dead_code)]
    pub fn get_or_load_sized(&mut self, src: &str, target_px: u32) -> Option<CachedImage> {
        self.get_or_load_fitted(src, target_px, target_px, false)
    }

    /// Load & rasterize `src` to the EXACT physical pixel box `(target_w, target_h)` for `cover`
    /// (`object-cover`) or `contain` (`object-contain`), guaranteeing 1:1 texel-to-pixel mapping
    /// with zero GPU upscaling or fractional-UV bilinear blur!
    pub fn get_or_load_fitted(
        &mut self,
        src: &str,
        target_w: u32,
        target_h: u32,
        cover: bool,
    ) -> Option<CachedImage> {
        if src.is_empty() {
            return None;
        }
        let max_req = target_w.max(target_h).max(1);
        let (tw, th) = if max_req > MAX_IMAGE_DIM {
            let scale = MAX_IMAGE_DIM as f32 / max_req as f32;
            (
                ((target_w as f32 * scale).round() as u32).clamp(8, MAX_IMAGE_DIM),
                ((target_h as f32 * scale).round() as u32).clamp(8, MAX_IMAGE_DIM),
            )
        } else {
            (target_w.clamp(8, MAX_IMAGE_DIM), target_h.clamp(8, MAX_IMAGE_DIM))
        };
        let is_synthetic = src.starts_with("swatch://") || src.starts_with("avatar://");
        use std::fmt::Write as _;
        self.key_buf.clear();
        if is_synthetic {
            self.key_buf.push_str(src);
        } else if cover {
            let _ = write!(self.key_buf, "{src}@{tw}x{th}:c");
        } else {
            let _ = write!(self.key_buf, "{src}@{tw}x{th}");
        }

        if let Some(entry) = self.cache.get(self.key_buf.as_str()) {
            if let Some(gif) = self.anim_gifs.get_mut(self.key_buf.as_str()) {
                gif.touched = true;
            }
            return match entry {
                ImageEntry::Ready(c) => Some(*c),
                ImageEntry::Loading | ImageEntry::Failed => None,
            };
        }
        let cache_key = self.key_buf.clone();

        // Fast path: SVG already downloaded -> rasterize off the UI thread on the worker pool
        // so opening a game page with dozens of SVGs never stalls the main UI thread!
        if let Some(raw_bytes) = self.svg_sources.get(src).cloned() {
            self.cache.insert(cache_key.clone(), ImageEntry::Loading);
            enqueue_image_job(ImageJob::RasterizeSvg {
                cache_key,
                src_url: src.to_string(),
                raw_bytes,
                tw,
                th,
                cover,
                tx: self.tx.clone(),
                proxy: self.proxy.clone(),
                notified: self.redraw_notified.clone(),
            });
            return None;
        }

        // Fast path: PNG/WebP/JPEG already downloaded -> resize off the UI thread on the worker pool!
        if let Some(raw_img) = self.raw_images.get(src).cloned() {
            self.cache.insert(cache_key.clone(), ImageEntry::Loading);
            enqueue_image_job(ImageJob::ResizeRaw {
                cache_key,
                src_url: src.to_string(),
                raw_img,
                tw,
                th,
                cover,
                tx: self.tx.clone(),
                proxy: self.proxy.clone(),
                notified: self.redraw_notified.clone(),
            });
            return None;
        }

        // 0b. Blurred atmospheric banner (`blur://<url>`) matching `opacity-35 blur-xl saturate-150` + dark vignette!
        if let Some(inner_url) = src.strip_prefix("blur://") {
            let banner_key = format!("blur://{inner_url}");
            if let Some(entry) = self.cache.get(&banner_key) {
                return match entry {
                    ImageEntry::Ready(c) => Some(*c),
                    ImageEntry::Loading | ImageEntry::Failed => None,
                };
            }
            if let Some(raw_img) = self.raw_images.get(inner_url) {
                let (w, h, rgba) = make_blurred_banner(raw_img);
                let cached = self.pack_rgba(w, h, &rgba);
                self.cache.insert(banner_key, ImageEntry::Ready(cached));
                return Some(cached);
            }
            // Kick off load of underlying image if not loaded yet
            let _ = self.get_or_load_fitted(inner_url, 64, 64, true);
            return None;
        }

        // 0a. Solid-color dynamic swatch (`swatch://#rrggbb`) for data-driven team color bars!
        if let Some(hex) = src.strip_prefix("swatch://") {
            let h = hex.trim().trim_start_matches('#');
            let (r, g, b) = if h.len() >= 6 {
                (
                    u8::from_str_radix(&h[0..2], 16).unwrap_or(161),
                    u8::from_str_radix(&h[2..4], 16).unwrap_or(161),
                    u8::from_str_radix(&h[4..6], 16).unwrap_or(170),
                )
            } else {
                (161, 161, 170)
            };
            let rgba = [r, g, b, 255].repeat(4 * 12);
            let cached = self.pack_rgba(4, 12, &rgba);
            self.cache.insert(cache_key, ImageEntry::Ready(cached));
            return Some(cached);
        }

        // 0. Full-color system emoji font (`emoji://😀`) — instant offline RGBA!
        if let Some(em) = src.strip_prefix("emoji://") {
            let em_px = tw.max(th).clamp(16, 128);
            if let Some((w, h, rgba)) = rasterize_color_emoji(em, em_px) {
                let cached = self.pack_rgba(w, h, &rgba);
                self.cache.insert(cache_key, ImageEntry::Ready(cached));
                return Some(cached);
            }
            self.cache.insert(cache_key, ImageEntry::Failed);
            return None;
        }

        // 1. Procedural crisp gradient+emblem avatar: `avatar://<seed>` (instant, offline!)
        if let Some(seed) = src.strip_prefix("avatar://") {
            let (w, h, rgba) = generate_procedural_avatar(seed, 64);
            let cached = self.pack_rgba(w, h, &rgba);
            self.cache.insert(cache_key, ImageEntry::Ready(cached));
            return Some(cached);
        }

        // 2. Local file path (decode synchronously if small, or background)
        let local_path = src.strip_prefix("file://").unwrap_or(src);
        if !src.starts_with("http://") && !src.starts_with("https://") {
            if let Ok(img) = image::open(local_path) {
                let (w, h, rgba) = resize_lanczos_fitted(&img, tw, th, cover);
                if self.raw_images.len() >= 128 && !self.raw_images.contains_key(src) {
                    self.raw_images.clear();
                }
                self.raw_images.insert(src.to_string(), Arc::new(img));
                let cached = self.pack_rgba(w, h, &rgba);
                self.cache.insert(cache_key, ImageEntry::Ready(cached));
                return Some(cached);
            }
            self.cache.insert(cache_key, ImageEntry::Failed);
            return None;
        }

        // 3. HTTP/HTTPS URL -> bounded keep-alive worker pool fetch + exact-fit decode
        self.cache.insert(cache_key.clone(), ImageEntry::Loading);
        enqueue_image_job(ImageJob::FetchHttp {
            cache_key,
            url: src.to_string(),
            tw,
            th,
            cover,
            tx: self.tx.clone(),
            proxy: self.proxy.clone(),
            notified: self.redraw_notified.clone(),
        });
        None
    }

    fn reset_atlas(&mut self) {
        self.pending_blits.clear();
        self.needs_clear = true;
        self.dirty = true;
        self.cache.clear();
        self.canvas_slots.clear();
        self.direct_uploads.clear();
        self.anim_gifs.clear();
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.shelf_h = 0;
    }

    fn pack_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> CachedImage {
        self.pack_rgba_with_origin(w, h, rgba).2
    }

    fn pack_rgba_with_origin(&mut self, w: u32, h: u32, rgba: &[u8]) -> (u32, u32, CachedImage) {
        let gw = w.clamp(1, IMAGE_ATLAS_SIZE - 4);
        let gh = h.clamp(1, IMAGE_ATLAS_SIZE - 4);
        if self.cursor_x + gw + 2 >= IMAGE_ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 2;
            self.shelf_h = 0;
        }
        if self.cursor_y + gh + 2 >= IMAGE_ATLAS_SIZE {
            self.reset_atlas();
        }

        let ax = self.cursor_x;
        let ay = self.cursor_y;
        self.cursor_x += gw + 2;
        self.shelf_h = self.shelf_h.max(gh);

        let need = ((gh - 1) * w + gw) as usize * 4;
        if need <= rgba.len() {
            let (stride_w, data) = if gw == w && gh == h && rgba.len() == (w * h * 4) as usize {
                (w, rgba.to_vec())
            } else {
                let mut tight = vec![0u8; (gw * gh * 4) as usize];
                let row_bytes = (gw * 4) as usize;
                for row in 0..gh {
                    let src_off = (row * w * 4) as usize;
                    let dst_off = (row * gw * 4) as usize;
                    tight[dst_off..dst_off + row_bytes]
                        .copy_from_slice(&rgba[src_off..src_off + row_bytes]);
                }
                (gw, tight)
            };
            self.pending_blits.push(PendingImageBlit {
                x: ax,
                y: ay,
                w: gw,
                h: gh,
                stride_w,
                data,
            });
            self.dirty = true;
        }

        let inv = 1.0 / IMAGE_ATLAS_SIZE as f32;
        (
            ax,
            ay,
            CachedImage {
                uv: [
                    ax as f32 * inv,
                    ay as f32 * inv,
                    (ax + gw) as f32 * inv,
                    (ay + gh) as f32 * inv,
                ],
                w: gw,
                h: gh,
            },
        )
    }
}

fn make_blurred_banner(img: &image::DynamicImage) -> (u32, u32, Vec<u8>) {
    // Replicate `scale-150 object-cover opacity-35 blur-xl saturate-150` + dark vertical vignette into `#0d0d0d`
    let bw = 140u32;
    let bh = 32u32;
    let small = img.resize_to_fill(bw, bh, FilterType::Triangle).to_rgba8();
    let blurred = image::imageops::blur(&small, 12.0);
    let mut out = vec![0u8; (bw * bh * 4) as usize];
    for y in 0..bh {
        let t = y as f32 / (bh.saturating_sub(1).max(1)) as f32;
        // Fade from 35% image over #0d0d0d at top -> pure #0d0d0d at bottom
        let vis = 0.32 * (1.0 - t * 0.85);
        for x in 0..bw {
            let p = blurred.get_pixel(x, y);
            let r = 13.0 * (1.0 - vis) + (p[0] as f32) * vis;
            let g = 13.0 * (1.0 - vis) + (p[1] as f32) * vis;
            let b = 13.0 * (1.0 - vis) + (p[2] as f32) * vis;
            let idx = ((y * bw + x) * 4) as usize;
            out[idx] = r.clamp(0.0, 255.0) as u8;
            out[idx + 1] = g.clamp(0.0, 255.0) as u8;
            out[idx + 2] = b.clamp(0.0, 255.0) as u8;
            out[idx + 3] = 255;
        }
    }
    (bw, bh, out)
}

fn resize_lanczos_fitted(
    img: &image::DynamicImage,
    target_w: u32,
    target_h: u32,
    cover: bool,
) -> (u32, u32, Vec<u8>) {
    let tw = target_w.clamp(8, MAX_IMAGE_DIM);
    let th = target_h.clamp(8, MAX_IMAGE_DIM);
    let filter = if tw <= 96 && th <= 96 {
        FilterType::Triangle
    } else {
        FilterType::Lanczos3
    };
    let rgba = if cover {
        img.resize_to_fill(tw, th, filter).to_rgba8()
    } else if img.width() > tw || img.height() > th {
        img.resize(tw, th, filter).to_rgba8()
    } else {
        img.to_rgba8()
    };
    let (w, h) = rgba.dimensions();
    (w, h, rgba.into_raw())
}

fn decode_animated_gif(
    bytes: &[u8],
    target_w: u32,
    target_h: u32,
    cover: bool,
) -> Option<(u32, u32, Vec<(u32, Arc<Vec<u8>>)>)> {
    if bytes.len() < 6 || (&bytes[..6] != b"GIF87a" && &bytes[..6] != b"GIF89a") {
        return None;
    }
    let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let raw_frames = decoder.into_frames().take(80);
    let tw = target_w.clamp(16, 480);
    let th = target_h.clamp(16, 480);
    let mut out_w = 0u32;
    let mut out_h = 0u32;
    let mut frames = Vec::new();
    for fr in raw_frames.flatten() {
        let (num, den) = fr.delay().numer_denom_ms();
        let delay_ms = if den > 0 { num / den } else { 80 }.clamp(30, 1000);
        let dyn_img = image::DynamicImage::ImageRgba8(fr.into_buffer());
        let (w, h, rgba) = resize_lanczos_fitted(&dyn_img, tw, th, cover);
        if out_w == 0 {
            out_w = w;
            out_h = h;
        }
        if w == out_w && h == out_h {
            frames.push((delay_ms, Arc::new(rgba)));
        }
    }
    if frames.len() > 1 && out_w > 0 && out_h > 0 {
        Some((out_w, out_h, frames))
    } else {
        None
    }
}

fn fetch_and_decode_http(
    url: &str,
    target_w: u32,
    target_h: u32,
    cover: bool,
) -> (
    Option<(u32, u32, Vec<u8>)>,
    Option<Vec<u8>>,
    Option<image::DynamicImage>,
    Option<(u32, u32, Vec<(u32, Arc<Vec<u8>>)>)>,
) {
    let agent = shared_http_agent();
    let ua = if url.contains("tawks.app") {
        "TawksForma/1.0"
    } else {
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36"
    };
    let Ok(resp) = agent
        .get(url)
        .set("User-Agent", ua)
        .set("Accept", "image/webp,image/png,image/jpeg,image/gif,image/svg+xml,image/*;q=0.8,*/*;q=0.5")
        .call()
    else {
        return (None, None, None, None);
    };
    let mut bytes = Vec::with_capacity(32 * 1024);
    use std::io::Read;
    if resp
        .into_reader()
        .take(12 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return (None, None, None, None);
    }
    if looks_like_svg(url, &bytes) {
        let decoded = rasterize_svg_fitted(&bytes, target_w, target_h, cover);
        return (decoded, Some(bytes), None, None);
    }
    if let Some(anim) = decode_animated_gif(&bytes, target_w, target_h, cover) {
        return (None, None, None, Some(anim));
    }
    if let Ok(img) = image::load_from_memory(&bytes) {
        let base = if img.width() > MAX_IMAGE_DIM || img.height() > MAX_IMAGE_DIM {
            img.resize(MAX_IMAGE_DIM, MAX_IMAGE_DIM, FilterType::Lanczos3)
        } else {
            img
        };
        let decoded = resize_lanczos_fitted(&base, target_w, target_h, cover);
        return (Some(decoded), None, Some(base), None);
    }
    (None, None, None, None)
}

fn looks_like_svg(url: &str, bytes: &[u8]) -> bool {
    if url.to_ascii_lowercase().contains(".svg") {
        return true;
    }
    let prefix = std::str::from_utf8(&bytes[..bytes.len().min(256)]).unwrap_or("");
    let trimmed = prefix.trim_start();
    trimmed.starts_with("<svg") || trimmed.starts_with("<?xml")
}

/// Rasterize an SVG directly at exact physical pixel dimensions using tiny-skia's native
/// analytical anti-aliasing (matching Chrome/Skia 1:1 with zero box-filter blur or GPU upscaling).
fn rasterize_svg_fitted(
    bytes: &[u8],
    target_w: u32,
    target_h: u32,
    cover: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(bytes, &opt).ok()?;
    let sz = tree.size();
    let sw = sz.width().max(1.0);
    let sh = sz.height().max(1.0);
    let tw = target_w.clamp(8, MAX_IMAGE_DIM);
    let th = target_h.clamp(8, MAX_IMAGE_DIM);

    let (out_w, out_h, tf) = if cover {
        let scale = (tw as f32 / sw).max(th as f32 / sh);
        let tx = (tw as f32 - sw * scale) * 0.5;
        let ty = (th as f32 - sh * scale) * 0.5;
        (
            tw,
            th,
            resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty),
        )
    } else {
        let scale = (tw as f32 / sw).min(th as f32 / sh);
        let ow = (sw * scale).round().clamp(1.0, tw as f32) as u32;
        let oh = (sh * scale).round().clamp(1.0, th as f32) as u32;
        (
            ow,
            oh,
            resvg::tiny_skia::Transform::from_scale(ow as f32 / sw, oh as f32 / sh),
        )
    };

    let mut pixmap = resvg::tiny_skia::Pixmap::new(out_w, out_h)?;
    resvg::render(&tree, tf, &mut pixmap.as_mut());
    let src = pixmap.data();
    let mut rgba = vec![0u8; (out_w * out_h * 4) as usize];
    for px in (0..src.len()).step_by(4) {
        let a = src[px + 3];
        if a == 0 {
            continue;
        }
        if a == 255 {
            rgba[px] = src[px];
            rgba[px + 1] = src[px + 1];
            rgba[px + 2] = src[px + 2];
            rgba[px + 3] = 255;
        } else {
            let af = a as f32 / 255.0;
            rgba[px] = ((src[px] as f32 / af) + 0.5).min(255.0) as u8;
            rgba[px + 1] = ((src[px + 1] as f32 / af) + 0.5).min(255.0) as u8;
            rgba[px + 2] = ((src[px + 2] as f32 / af) + 0.5).min(255.0) as u8;
            rgba[px + 3] = a;
        }
    }
    Some((out_w, out_h, rgba))
}

/// Deterministic crisp procedural avatar (`avatar://<seed>`) with vibrant Tawks gradient & visor emblem.
pub fn generate_procedural_avatar(seed: &str, size: u32) -> (u32, u32, Vec<u8>) {
    let mut h: u32 = 2166136261;
    for b in seed.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    let palettes: [([f32; 3], [f32; 3], [f32; 3]); 7] = [
        ([0.08, 0.14, 0.10], [0.22, 1.00, 0.08], [0.95, 1.00, 0.95]), // Tawks Neon
        ([0.07, 0.14, 0.28], [0.22, 0.74, 0.97], [0.90, 0.98, 1.00]), // Arctic Blue
        ([0.24, 0.08, 0.18], [0.96, 0.28, 0.65], [1.00, 0.90, 0.96]), // Synthwave Pink
        ([0.26, 0.12, 0.06], [0.98, 0.56, 0.14], [1.00, 0.95, 0.85]), // Blaze Orange
        ([0.16, 0.09, 0.28], [0.66, 0.44, 0.98], [0.94, 0.90, 1.00]), // Ultraviolet
        ([0.06, 0.22, 0.18], [0.16, 0.85, 0.62], [0.90, 1.00, 0.96]), // Emerald Mint
        ([0.24, 0.06, 0.08], [0.94, 0.26, 0.26], [1.00, 0.90, 0.90]), // Crimson Red
    ];
    let (c0, c1, acc) = palettes[(h as usize) % palettes.len()];

    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / size as f32;
            let v = (y as f32 + 0.5) / size as f32;
            let diag = (u * 0.65 + v * 0.85).clamp(0.0, 1.0);
            let mut r = c0[0] + (c1[0] - c0[0]) * diag;
            let mut g = c0[1] + (c1[1] - c0[1]) * diag;
            let mut b = c0[2] + (c1[2] - c0[2]) * diag;

            // Soft radial specular highlight
            let dx = u - 0.32;
            let dy = v - 0.28;
            let glow = (1.0 - ((dx * dx + dy * dy).sqrt() * 2.2)).clamp(0.0, 1.0);
            r += glow * glow * 0.18;
            g += glow * glow * 0.18;
            b += glow * glow * 0.18;

            // Tawks stylized dual-lens glasses emblem in the center!
            let lx = u - 0.34;
            let rx = u - 0.66;
            let ey = v - 0.48;
            let left_d = (lx * lx + ey * ey).sqrt();
            let right_d = (rx * rx + ey * ey).sqrt();
            let in_lens = (left_d < 0.145 && left_d > 0.09)
                || (right_d < 0.145 && right_d > 0.09)
                || ((u > 0.46 && u < 0.54) && (v > 0.45 && v < 0.50));
            let in_fill = left_d <= 0.09 || right_d <= 0.09;
            if in_lens {
                r = acc[0];
                g = acc[1];
                b = acc[2];
            } else if in_fill {
                r *= 0.32;
                g *= 0.32;
                b *= 0.32;
            }

            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = (r.clamp(0.0, 1.0) * 255.0) as u8;
            rgba[idx + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
            rgba[idx + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }
    (size, size, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_avatar_packs_into_image_atlas() {
        let mut atlas = ImageAtlas::new(None);
        let c1 = atlas.get_or_load("avatar://dazed").expect("avatar ready");
        let c2 = atlas.get_or_load("avatar://zeddy").expect("avatar ready");
        assert_eq!((c1.w, c1.h), (64, 64));
        assert_ne!(c1.uv, c2.uv);
        assert!(atlas.dirty);
    }

    #[test]
    fn svg_fitted_cover_and_contain_rasterize_exact_physical_pixels() {
        // 960x640 (3:2) SVG matching real NHL team SVGs (VGK_dark.svg / EDM_dark.svg)
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 640"><rect x="280" y="40" width="400" height="560" fill="#ffffff"/></svg>"##;
        let (cw, ch, crgba) = rasterize_svg_fitted(svg, 80, 80, true).expect("cover svg");
        assert_eq!((cw, ch), (80, 80), "cover=true must produce exact 80x80 physical pixels with zero upscaling");
        assert_eq!(crgba.len(), (80 * 80 * 4) as usize);

        let (kw, kh, krgba) = rasterize_svg_fitted(svg, 80, 80, false).expect("contain svg");
        assert_eq!((kw, kh), (80, 53), "contain=false must preserve 3:2 aspect inside 80x80");
        assert_eq!(krgba.len(), (80 * 53 * 4) as usize);
    }

    #[test]
    fn system_color_emoji_rasterizes_nonzero_rgba() {
        if color_emoji_font_bytes().is_none() {
            return;
        }
        for em in ["😀", "🔥", "👍", "❤️", "🎉", "😂"] {
            let (w, h, rgba) = rasterize_color_emoji(em, 40)
                .unwrap_or_else(|| panic!("expected color emoji rasterization for {em}"));
            assert!(w > 0 && h > 0, "non-zero dimensions for {em}");
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            let visible = rgba.chunks_exact(4).filter(|px| px[3] > 20).count();
            assert!(visible > 20, "expected visible non-transparent pixels for {em}, got {visible}");
        }
    }
}

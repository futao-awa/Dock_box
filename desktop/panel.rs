//! Raster caches exist only while the control center is open. Only the current
//! page is retained; long lists use a bounded tile, not one bitmap per entry.
use crate::{
    model::Config,
    render::{Canvas, Image},
    ui::{self, Hit},
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const TILE_BUDGET: f32 = 8. * 1024. * 1024.;

pub struct Cache {
    chrome: Canvas,
    content: Canvas,
    fixed_hits: Vec<Hit>,
    content_hits: Vec<Hit>,
    page: usize,
    tile_start: f32,
    tile_height: f32,
    maximum: f32,
    pub builds: u32,
}
impl Cache {
    pub fn new(
        frame: &Canvas,
        config: &Config,
        page: usize,
        images: &HashMap<String, Image>,
        status: &str,
        scroll: f32,
    ) -> Result<Self, String> {
        Self::with_backdrop(frame, config, page, images, status, scroll, None)
    }
    pub fn with_backdrop(
        frame: &Canvas,
        config: &Config,
        page: usize,
        images: &HashMap<String, Image>,
        status: &str,
        scroll: f32,
        backdrop: Option<&Canvas>,
    ) -> Result<Self, String> {
        let mut chrome = Canvas::new(frame.w, frame.h, frame.scale)?;
        let fixed_hits = if let Some(backdrop) = backdrop {
            chrome.copy_from(backdrop);
            ui::panel_chrome_content(&mut chrome, page, status)
        } else {
            ui::panel_chrome(&mut chrome, config, page, images, status)
        };
        let visible = frame.h as f32 / frame.scale - 257.;
        let maximum = ui::panel_scroll_max(config, page);
        let tile_height = (maximum + visible)
            .min((TILE_BUDGET / (frame.w as f32 * 4. * frame.scale)).max(visible + 64.));
        let content = Canvas::new(
            frame.w,
            (tile_height * frame.scale).ceil() as i32,
            frame.scale,
        )?;
        let mut cache = Self {
            chrome,
            content,
            fixed_hits,
            content_hits: vec![],
            page,
            tile_start: -1.,
            tile_height,
            maximum,
            builds: 0,
        };
        cache.render_tile(config, images, scroll);
        Ok(cache)
    }
    fn render_tile(&mut self, config: &Config, images: &HashMap<String, Image>, scroll: f32) {
        let visible = self.chrome.h as f32 / self.chrome.scale - 257.;
        let spare = (self.tile_height - visible).max(0.);
        self.tile_start = (scroll - spare * 0.5).clamp(0., (self.maximum - spare).max(0.));
        // Align to physical pixels so repeated copies never resample text.
        self.tile_start = (self.tile_start * self.chrome.scale).ceil() / self.chrome.scale;
        self.content_hits = ui::panel_tile(
            &mut self.content,
            config,
            self.page,
            images,
            self.tile_start,
            self.chrome.h as f32 / self.chrome.scale,
        );
        self.builds += 1;
    }
    pub fn draw(
        &mut self,
        frame: &mut Canvas,
        config: &Config,
        images: &HashMap<String, Image>,
        scroll: f32,
        progress: f32,
        direction: f32,
    ) -> Vec<Hit> {
        let scale = frame.scale;
        let h = frame.h as f32 / scale;
        let visible = h - 257.;
        let visible_pixels = (visible * scale).ceil() as i32;
        let source_pixel = ((scroll - self.tile_start) * scale).round() as i32;
        if source_pixel < 0 || source_pixel + visible_pixels > self.content.h {
            self.render_tile(config, images, scroll);
        }
        frame.copy_from(&self.chrome);
        let shift = 1. - ui::panel_ease(progress);
        let source_y = ((scroll - self.tile_start) * scale).round().max(0.) as i32;
        let height = ((visible * scale).ceil() as i32).min(self.content.h - source_y);
        frame.composite(
            &self.content,
            source_y,
            (direction * shift * 28. * scale).round() as i32,
            ((200. + shift * 7.) * scale).round() as i32,
            height,
            ui::panel_viewport(frame.w as f32 / scale, h, self.page),
        );
        ui::panel_overlay(frame, config, self.page, scroll, progress);
        let mut hits = self.fixed_hits.clone();
        hits.extend(ui::panel_content_hits(
            &self.content_hits,
            self.page,
            scroll,
            h,
            progress,
            direction,
        ));
        hits
    }
    pub fn bytes(&self) -> usize {
        (self.chrome.w as usize * self.chrome.h as usize
            + self.content.w as usize * self.content.h as usize)
            * 4
    }
}

pub struct Scroll {
    from: f32,
    pub target: f32,
    start: Instant,
}
impl Scroll {
    pub fn new(from: f32, target: f32) -> Self {
        Self {
            from,
            target,
            start: Instant::now(),
        }
    }
    pub fn sample(&self) -> (f32, bool) {
        self.at(self.start.elapsed().as_secs_f32())
    }
    fn at(&self, elapsed: f32) -> (f32, bool) {
        let t = (elapsed / 0.14).clamp(0., 1.);
        (
            self.from + (self.target - self.from) * ui::panel_ease(t),
            t >= 1.,
        )
    }
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}
/// Request accurate timer scheduling only during a panel animation. Pair every
/// successful request even when the window is closed in the middle of a frame.
pub struct AnimationClock {
    active: Arc<AtomicBool>,
    pending: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl AnimationClock {
    pub fn start(window: isize, message: u32) -> Option<Self> {
        if unsafe { timeBeginPeriod(1) } != 0 {
            return None;
        }
        let active = Arc::new(AtomicBool::new(true));
        let pending = Arc::new(AtomicBool::new(false));
        let (running, queued) = (active.clone(), pending.clone());
        // WM_TIMER is a low-priority message and its 16 ms interval can round
        // up to two system ticks. A temporary sleeper posts at most one frame
        // at a time; all painting remains on the UI thread, with no busy wait.
        let worker = thread::Builder::new()
            .name("dock-panel-frames".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let period = Duration::from_nanos(16_666_667);
                let mut deadline = Instant::now() + period;
                while running.load(Ordering::Acquire) {
                    thread::park_timeout(deadline.saturating_duration_since(Instant::now()));
                    if !running.load(Ordering::Acquire) {
                        break;
                    }
                    let now = Instant::now();
                    if now < deadline {
                        continue;
                    }
                    if !queued.swap(true, Ordering::AcqRel)
                        && unsafe {
                            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                                window as _,
                                message,
                                0,
                                0,
                            )
                        } == 0
                    {
                        break;
                    }
                    deadline += period;
                    if deadline < now {
                        deadline = now + period;
                    }
                }
            });
        match worker {
            Ok(worker) => Some(Self {
                active,
                pending,
                worker: Some(worker),
            }),
            Err(_) => {
                unsafe {
                    timeEndPeriod(1);
                }
                None
            }
        }
    }
    pub fn acknowledge(&self) {
        self.pending.store(false, Ordering::Release);
    }
}
impl Drop for AnimationClock {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
        unsafe {
            timeEndPeriod(1);
        }
    }
}

/// Reproducible CPU raster benchmark, deliberately excluding display refresh
/// and compositor timing. Both paths render the same controls in this binary.
pub fn benchmark(out: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut config = Config::default();
    config.items = (0..60)
        .map(|i| crate::model::Item {
            id: format!("app-{i}"),
            name: format!("示例应用 {i}"),
            ..crate::model::Item::default()
        })
        .collect();
    let mut results = vec![];
    for scale in [1., 1.5] {
        let mut images = HashMap::new();
        for background in ["solid", "builtin"] {
            if background == "builtin" {
                if let Some(image) = Image::bytes_sized(crate::background::BUILTINS[0], 1280) {
                    images.insert("__background".into(), image);
                }
            }
            for page in [1, 2, 3, 5] {
                let mut frame = Canvas::new((1020. * scale) as i32, (735. * scale) as i32, scale)?;
                let maximum = ui::panel_scroll_max(&config, page);
                let started = Instant::now();
                let mut cache = Cache::new(&frame, &config, page, &images, "基准测试", 0.)?;
                let cold_ms = started.elapsed().as_secs_f64() * 1000.;
                let mut backdrop = Canvas::new(frame.w, frame.h, frame.scale)?;
                ui::panel_background(&mut backdrop, &images);
                let started = Instant::now();
                let reused = Cache::with_backdrop(
                    &frame,
                    &config,
                    page,
                    &images,
                    "基准测试",
                    0.,
                    Some(&backdrop),
                )?;
                let switch_ms = started.elapsed().as_secs_f64() * 1000.;
                drop(reused);
                let mut uncached = vec![];
                let mut cached = vec![];
                for i in 0..36 {
                    let scroll = maximum * i as f32 / 35.;
                    let progress = (i as f32 / 14.).min(1.);
                    let t = Instant::now();
                    ui::panel_animated(
                        &mut frame,
                        &config,
                        page,
                        &images,
                        scroll,
                        "基准测试",
                        progress,
                        1.,
                    );
                    uncached.push(t.elapsed().as_secs_f64() * 1000.);
                    let t = Instant::now();
                    cache.draw(&mut frame, &config, &images, scroll, progress, 1.);
                    cached.push(t.elapsed().as_secs_f64() * 1000.);
                }
                let stats = |mut values: Vec<f64>| {
                    values.sort_by(f64::total_cmp);
                    serde_json::json!({"medianMs":values[values.len()/2],
                        "p95Ms":values[(values.len() as f32 * 0.95) as usize],
                        "maxMs":values.last(), "frames":values.len()})
                };
                if scale == 1. && background == "builtin" {
                    frame.save_png(&out.join(format!("cached-page-{page}.png")))?;
                }
                results.push(
                    serde_json::json!({"page":page,"scale":scale,"background":background,
                    "uncached":stats(uncached),"cached":stats(cached),"coldCacheMs":cold_ms,
                    "switchCacheMs":switch_ms,"cacheBytes":cache.bytes(),"backdropBytes":frame.w*frame.h*4,"tileBuilds":cache.builds}),
                );
            }
        }
    }
    let report = serde_json::json!({"version":env!("CARGO_PKG_VERSION"),
        "workload":"36 frames across complete scroll range, including page transitions and tile rebuilds; same process and UI; no network",
        "metric":"CPU raster time only; not a measurement of on-screen FPS", "results":results});
    std::fs::write(
        out.join("panel-benchmark.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Item, render::Engine};
    #[test]
    fn scroll_has_intermediate_frames_exact_end_and_no_overshoot() {
        for (from, target) in [(0., 48.), (110., 0.), (0., 1780.)] {
            let motion = Scroll::new(from, target);
            assert_eq!(motion.at(0.), (from, false));
            let (mid, done) = motion.at(0.07);
            assert!(!done && mid > from.min(target) && mid < from.max(target));
            assert_eq!(motion.at(1.), (target, true));
        }
    }
    #[test]
    fn cached_pages_keep_chrome_hits_and_visible_content_after_scrolling() {
        let _engine = Engine::start().unwrap();
        let mut config = Config::default();
        config.items = (0..60)
            .map(|i| Item {
                id: format!("item-{i}"),
                name: format!("应用 {i}"),
                ..Item::default()
            })
            .collect();
        let images = HashMap::new();
        for scale in [0.8, 1., 1.5] {
            let mut frame =
                Canvas::new((1020. * scale) as i32, (735. * scale) as i32, scale).unwrap();
            let mut reference = Canvas::new(frame.w, frame.h, scale).unwrap();
            for page in [1, 2, 3, 5] {
                let mut cache = Cache::new(&frame, &config, page, &images, "", 0.).unwrap();
                for scroll in [0., 360., ui::panel_scroll_max(&config, page)] {
                    let hits = cache.draw(&mut frame, &config, &images, scroll, 1., 1.);
                    let expected = ui::panel(&mut reference, &config, page, &images, scroll, "");
                    assert_eq!(
                        hits.len(),
                        expected.len(),
                        "page={page} scroll={scroll} scale={scale}"
                    );
                    for (a, b) in hits.iter().zip(&expected) {
                        assert_eq!(format!("{:?}", a.action), format!("{:?}", b.action));
                        assert!(
                            (a.rect.x - b.rect.x).abs() < 0.01
                                && (a.rect.y - b.rect.y).abs() < 0.01
                        );
                    }
                    for (x, y) in [(60., 120.), (140., 650.), (250., 310.), (900., 700.)] {
                        let (x, y) = ((x * scale) as usize, (y * scale) as usize);
                        assert_eq!(
                            frame.pixel(x, y),
                            reference.pixel(x, y),
                            "page={page} scroll={scroll} scale={scale} pixel={x},{y}"
                        );
                    }
                }
                let builds = cache.builds;
                for _ in 0..3 {
                    cache.draw(
                        &mut frame,
                        &config,
                        &images,
                        ui::panel_scroll_max(&config, page),
                        1.,
                        1.,
                    );
                }
                assert_eq!(
                    cache.builds, builds,
                    "last tile should remain cached at scale={scale}"
                );
                assert!(
                    cache.bytes()
                        <= (8 * 1024 * 1024)
                            + (frame.w * frame.h * 4) as usize
                            + frame.w as usize * 4
                );
            }
        }
    }
}

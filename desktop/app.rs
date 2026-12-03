//! The window procedure only validates paint messages and queues input. It never
//! borrows App, so synchronous Win32 callbacks cannot alias the application state.
use crate::{
    audio, background, editor, migration,
    model::{self, Config, Interaction, Item, Store},
    network, panel,
    platform::{self, Desktop},
    render::{wide, Canvas, Engine, Image},
    ui::{self, Action, Hit},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    mem,
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Com::*, LibraryLoader::*, ProcessStatus::*, Threading::*},
    UI::{
        Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
    },
};

const CLASS: &str = "DockBox.Rust.Window.v2";
const M_MOVE: u32 = WM_APP + 1;
const M_PRESS: u32 = WM_APP + 2;
const M_ESCAPE: u32 = WM_APP + 3;
const M_LAUNCH: u32 = WM_APP + 4;
const M_TRAY: u32 = WM_APP + 5;
const M_SHOW: u32 = WM_APP + 6;
const M_FOREGROUND: u32 = WM_APP + 7;
const M_NETWORK: u32 = WM_APP + 8;
const M_PANEL_FRAME: u32 = WM_APP + 9;
const HIDE_TIMER: usize = 1;
const SAVE_TIMER: usize = 2;
const SMOKE_TIMER: usize = 3;
const ANIMATION_TIMER: usize = 4;
const WAVE_TIMER: usize = 5;
const GROUP_TIMER: usize = 6;
const PAGE_TIMER: usize = 7;
const CLICK_TIMER: usize = 8;
const VOLUME_TIMER: usize = 9;
const DESKTOP_TIMER: usize = 10;
const NETWORK_TIMER: usize = 11;
const BACKGROUND_TIMER: usize = 12;
static HOST: AtomicIsize = AtomicIsize::new(0);
static MX: AtomicI32 = AtomicI32::new(0);
static MY: AtomicI32 = AtomicI32::new(0);
static MOVE_PENDING: AtomicBool = AtomicBool::new(false);
static WATCH_MOVE: AtomicBool = AtomicBool::new(false);
static POPUP_OPEN: AtomicBool = AtomicBool::new(false);
static GROUP_WINDOW: AtomicIsize = AtomicIsize::new(0);
static UPDATE_WINDOW: AtomicIsize = AtomicIsize::new(0);
static MIDDLE: AtomicBool = AtomicBool::new(false);
static TEST_INPUT: AtomicBool = AtomicBool::new(false);
static PAINTS: AtomicU64 = AtomicU64::new(0);
static BX: AtomicI32 = AtomicI32::new(0);
static BY: AtomicI32 = AtomicI32::new(0);
static BR: AtomicI32 = AtomicI32::new(0);
static BB: AtomicI32 = AtomicI32::new(0);
thread_local! {static EVENTS:RefCell<VecDeque<Event>>=RefCell::new(VecDeque::new());}
#[derive(Clone, Copy)]
struct Event {
    w: HWND,
    m: u32,
    a: usize,
    b: isize,
}
fn queue(w: HWND, m: u32, a: usize, b: isize) {
    EVENTS.with(|q| q.borrow_mut().push_back(Event { w, m, a, b }));
}
fn xy(value: isize) -> (i32, i32) {
    (
        (value as u16 as i16) as i32,
        ((value >> 16) as u16 as i16) as i32,
    )
}
fn pack(p: POINT) -> isize {
    (p.x as u16 as usize | ((p.y as u16 as usize) << 16)) as isize
}

unsafe extern "system" fn mouse_hook(code: i32, a: usize, b: isize) -> isize {
    if code >= 0 && !TEST_INPUT.load(Ordering::Relaxed) {
        let h = HOST.load(Ordering::Relaxed) as HWND;
        let e = &*(b as *const MSLLHOOKSTRUCT);
        if !h.is_null() {
            match a as u32 {
                WM_MOUSEMOVE => {
                    let inside = e.pt.x >= BX.load(Ordering::Relaxed)
                        && e.pt.x < BR.load(Ordering::Relaxed)
                        && e.pt.y >= BY.load(Ordering::Relaxed)
                        && e.pt.y < BB.load(Ordering::Relaxed);
                    if inside || WATCH_MOVE.load(Ordering::Relaxed) {
                        MX.store(e.pt.x, Ordering::Relaxed);
                        MY.store(e.pt.y, Ordering::Relaxed);
                        if !MOVE_PENDING.swap(true, Ordering::Relaxed) {
                            PostMessageW(h, M_MOVE, 0, 0);
                        }
                    }
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                    if a as u32 == WM_LBUTTONDOWN
                        || POPUP_OPEN.load(Ordering::Relaxed)
                        || (a as u32 == WM_MBUTTONDOWN && MIDDLE.load(Ordering::Relaxed))
                    {
                        PostMessageW(h, M_PRESS, a, pack(e.pt));
                    }
                }
                WM_MOUSEWHEEL => {
                    let update = UPDATE_WINDOW.load(Ordering::Relaxed) as HWND;
                    if !update.is_null() && platform::contains(update, e.pt) {
                        PostMessageW(update, WM_MOUSEWHEEL, e.mouseData as usize, pack(e.pt));
                        return 1;
                    }
                    let group = GROUP_WINDOW.load(Ordering::Relaxed) as HWND;
                    if !group.is_null() && platform::contains(group, e.pt) {
                        PostMessageW(group, WM_MOUSEWHEEL, e.mouseData as usize, pack(e.pt));
                        return 1;
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(ptr::null_mut(), code, a, b)
}
unsafe extern "system" fn foreground_hook(
    _: HWINEVENTHOOK,
    _: u32,
    w: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let h = HOST.load(Ordering::Relaxed) as HWND;
    if !h.is_null() && !TEST_INPUT.load(Ordering::Relaxed) {
        PostMessageW(h, M_FOREGROUND, w as usize, 0);
    }
}
unsafe extern "system" fn keyboard_hook(code: i32, a: usize, b: isize) -> isize {
    if code >= 0
        && !TEST_INPUT.load(Ordering::Relaxed)
        && (a as u32 == WM_KEYDOWN || a as u32 == WM_SYSKEYDOWN)
        && POPUP_OPEN.load(Ordering::Relaxed)
    {
        let key = &*(b as *const KBDLLHOOKSTRUCT);
        if key.vkCode == VK_ESCAPE as u32 {
            PostMessageW(HOST.load(Ordering::Relaxed) as HWND, M_ESCAPE, 0, 0);
        }
    }
    CallNextHookEx(ptr::null_mut(), code, a, b)
}
unsafe extern "system" fn wndproc(w: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_PAINT => {
            PAINTS.fetch_add(1, Ordering::Relaxed);
            let mut ps = mem::zeroed();
            BeginPaint(w, &mut ps);
            EndPaint(w, &ps);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE if GetWindowLongPtrW(w, GWLP_USERDATA) != 3 => {
            return MA_NOACTIVATE as isize
        }
        WM_NCHITTEST if GetWindowLongPtrW(w, GWLP_USERDATA) == 4 => return HTTRANSPARENT as isize,
        WM_NCHITTEST if GetWindowLongPtrW(w, GWLP_USERDATA) == 3 => {
            let (x, y) = xy(b);
            let r = platform::rect(w);
            let s = platform::scale(w);
            let lx = (x - r.left) as f32 / s;
            let ly = (y - r.top) as f32 / s;
            let width = (r.right - r.left) as f32 / s;
            if (22. ..100.).contains(&ly) && (110. ..width - 335.).contains(&lx) {
                return HTCAPTION as isize;
            }
        }
        WM_CLOSE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_RBUTTONUP | WM_MOUSEWHEEL
        | WM_KEYDOWN | WM_TIMER | WM_HOTKEY | WM_DROPFILES | WM_DISPLAYCHANGE | WM_DPICHANGED
        | WM_DEVICECHANGE | WM_SETTINGCHANGE => {
            queue(w, m, a, b);
            return 0;
        }
        M_MOVE | M_PRESS | M_ESCAPE | M_LAUNCH | M_TRAY | M_SHOW | M_FOREGROUND | M_NETWORK
        | M_PANEL_FRAME => {
            queue(w, m, a, b);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(w, m, a, b)
}

struct Surface {
    w: HWND,
    canvas: Canvas,
    hits: Vec<Hit>,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.w);
        }
    }
}
fn surface(
    tag: isize,
    title: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: f32,
) -> Result<Surface, String> {
    unsafe {
        let noactivate = if tag == 3 { 0 } else { WS_EX_NOACTIVATE };
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED
                | if tag == 3 {
                    WS_EX_APPWINDOW
                } else {
                    WS_EX_TOOLWINDOW
                }
                | noactivate
                | if tag == 4 { WS_EX_TRANSPARENT } else { 0 },
            wide(CLASS).as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            ptr::null_mut(),
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        );
        if hwnd.is_null() {
            return Err(format!(
                "无法创建原生窗口：{}",
                std::io::Error::last_os_error()
            ));
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, tag);
        match Canvas::new(w, h, scale) {
            Ok(canvas) => Ok(Surface {
                w: hwnd,
                canvas,
                hits: Vec::new(),
            }),
            Err(e) => {
                DestroyWindow(hwnd);
                Err(e)
            }
        }
    }
}

struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct Input {
    thread_id: u32,
    thread: Option<thread::JoinHandle<()>>,
}
impl Input {
    fn start() -> Result<Self, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        let thread = thread::spawn(move || unsafe {
            let mut msg: MSG = mem::zeroed();
            PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let mouse = SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse_hook),
                GetModuleHandleW(ptr::null()),
                0,
            );
            let keyboard = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_hook),
                GetModuleHandleW(ptr::null()),
                0,
            );
            if mouse.is_null() || keyboard.is_null() {
                if !mouse.is_null() {
                    UnhookWindowsHookEx(mouse);
                }
                if !keyboard.is_null() {
                    UnhookWindowsHookEx(keyboard);
                }
                let _ = tx.send(Err("无法注册桌面输入事件".to_string()));
                return;
            }
            let _ = tx.send(Ok(GetCurrentThreadId()));
            let foreground = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                ptr::null_mut(),
                Some(foreground_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(mouse);
            UnhookWindowsHookEx(keyboard);
            if !foreground.is_null() {
                UnhookWinEvent(foreground);
            }
        });
        match rx.recv().map_err(|e| e.to_string())? {
            Ok(thread_id) => Ok(Self {
                thread_id,
                thread: Some(thread),
            }),
            Err(e) => {
                let _ = thread.join();
                Err(e)
            }
        }
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
// Shell extensions can retain per-thread GDI caches. Reuse one STA with a real
// message pump instead of creating a new STA for every click.
struct Launcher {
    thread_id: u32,
    jobs: mpsc::SyncSender<Item>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Launcher {
    fn start(hwnd: isize, results: mpsc::Sender<Result<(), String>>) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (jobs, rx) = mpsc::sync_channel::<Item>(8);
        let thread = thread::Builder::new()
            .name("dock-shell".into())
            .spawn(move || unsafe {
                let _apartment = match platform::ComApartment::new() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let mut msg: MSG = mem::zeroed();
                PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
                let _ = ready_tx.send(Ok(GetCurrentThreadId()));
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_APP + 100 {
                        while let Ok(item) = rx.try_recv() {
                            if HOST.load(Ordering::Relaxed) != hwnd {
                                break;
                            }
                            let result = platform::launch(&item);
                            if HOST.load(Ordering::Relaxed) == hwnd {
                                let _ = results.send(result);
                                PostMessageW(hwnd as HWND, M_LAUNCH, 0, 0);
                            }
                        }
                    } else {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv().map_err(|e| e.to_string())? {
            Ok(thread_id) => Ok(Self {
                thread_id,
                jobs,
                thread: Some(thread),
            }),
            Err(e) => {
                let _ = thread.join();
                Err(e)
            }
        }
    }
    fn send(&self, item: Item) -> Result<(), String> {
        self.jobs
            .try_send(item)
            .map_err(|_| "启动队列暂时不可用，请稍后重试".to_string())?;
        if unsafe { PostThreadMessageW(self.thread_id, WM_APP + 100, 0, 0) } == 0 {
            return Err("无法唤醒 Shell 启动线程".into());
        }
        Ok(())
    }
}
impl Drop for Launcher {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(thread) = self.thread.take() {
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}
struct App {
    store: Store,
    dock: Surface,
    group: Option<Surface>,
    volume: Option<VolumePopup>,
    context_popup: Option<Surface>,
    context_actions: Vec<(String, Action)>,
    context_title: String,
    context_hover: Option<usize>,
    update_popup: Option<Surface>,
    latest_release: Option<network::Release>,
    update_scroll: f32,
    network_gate: std::sync::Arc<network::Gate>,
    network_tx: mpsc::Sender<NetworkResult>,
    network_rx: mpsc::Receiver<NetworkResult>,
    network_busy: [bool; 2],
    wallpaper_attempted: bool,
    panel: Option<Surface>,
    panel_cache: Option<panel::Cache>,
    panel_backdrop: Option<Canvas>,
    panel_scroll_motion: Option<panel::Scroll>,
    panel_clock: Option<panel::AnimationClock>,
    panel_timer_running: bool,
    corners: Vec<Surface>,
    images: HashMap<String, Image>,
    icon_attempted: HashMap<String, u32>,
    reflections: HashMap<String, Image>,
    clicked: Option<(String, Instant)>,
    desktop_revealed: bool,
    desktop_press: Option<POINT>,
    fullscreen_hidden: bool,
    state: Interaction,
    layout: ui::DockLayout,
    pointer: Option<(f32, f32)>,
    pointer_target: Option<(f32, f32)>,
    hover_amount: f32,
    wave_running: bool,
    group_started: Option<Instant>,
    group_progress: f32,
    group_hover: Option<(f32, f32)>,
    page_started: Option<Instant>,
    page_direction: f32,
    row_drag: Option<RowDrag>,
    promoted: bool,
    page: usize,
    panel_scroll: f32,
    group_scroll: f32,
    desktop: Desktop,
    input: Option<Input>,
    launcher: Option<Launcher>,
    tray: bool,
    hotkey: bool,
    status: String,
    dirty: bool,
    tx: mpsc::Sender<Result<(), String>>,
    rx: mpsc::Receiver<Result<(), String>>,
    launches: usize,
    drag: Option<(HWND, Hit)>,
    isolated: bool,
    smoke: Option<Smoke>,
    renders: u64,
    events: [u64; 4],
    startup_frame: u8,
}
struct NetworkResult {
    epoch: u64,
    kind: usize,
    manual: bool,
    result: Result<Vec<u8>, String>,
}
struct VolumePopup {
    surface: Surface,
    endpoint: Option<audio::Volume>,
    level: f32,
    muted: bool,
}
#[derive(Clone)]
struct RowDrag {
    id: String,
    start: (f32, f32),
    active: bool,
    target: Option<(String, bool, bool)>, // target, after, into the group
}
struct Smoke {
    out: PathBuf,
    step: usize,
    start: Instant,
    cpu_start: u64,
    baseline_renders: u64,
    checks: Vec<String>,
    paints: u64,
    handles: u32,
    gdi: Vec<(usize, u32)>,
    repeated: u8,
    motion_returned: bool,
    panel_frame_ms: Vec<f64>,
    panel_intervals_ms: Vec<f64>,
    panel_last_frame: Option<Instant>,
}

pub fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--launch-probe") {
        let out = args.get(i + 1).ok_or("probe 输出路径缺失")?;
        let data = serde_json::json!({"arguments":&args[i+2..],"cwd":std::env::current_dir().map_err(|e|e.to_string())?});
        std::fs::write(out, serde_json::to_vec_pretty(&data).unwrap())
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
    }
    let option = |key: &str| {
        args.iter()
            .position(|s| s == key)
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from)
    };
    let smoke = option("--smoke").or_else(|| option("--benchmark"));
    let snapshot = option("--snapshot");
    let profile = option("--profile")
        .or_else(|| smoke.as_ref().map(|d| d.join("profile")))
        .or_else(|| std::env::var("DOCK_BOX_PROFILE").ok().map(PathBuf::from))
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("dock_box")
        });
    let store = Store::load(profile)?;
    if let Some(out) = &smoke {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    }
    let engine = Engine::start()?;
    if let Some(out) = option("--panel-benchmark") {
        panel::benchmark(&out)?;
        return Ok(());
    }
    if let Some(out) = option("--network-probe") {
        network::probe(&out)?;
        return Ok(());
    }
    if let Some(out) = snapshot {
        snapshots(&store.config, &out)?;
        drop(engine);
        unsafe {
            CoUninitialize();
        }
        return Ok(());
    }
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    store.root.to_string_lossy().to_lowercase().hash(&mut hash);
    let identity = format!("dock_box.rust.{:016x}", hash.finish());
    let lock =
        unsafe { CreateMutexW(ptr::null(), 0, wide(&format!("Local\\{identity}")).as_ptr()) };
    if lock.is_null() {
        return Err("无法创建单实例锁".into());
    }
    let existing = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let instance = Instance(lock);
    if existing {
        unsafe {
            let w = FindWindowW(wide(CLASS).as_ptr(), wide(&identity).as_ptr());
            if !w.is_null() {
                PostMessageW(w, M_SHOW, 0, 0);
            }
        }
        return Ok(());
    }
    unsafe {
        let class_name = wide(CLASS);
        let class = WNDCLASSEXW {
            cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: GetModuleHandleW(ptr::null()),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            lpszClassName: class_name.as_ptr(),
            ..mem::zeroed()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    let mut app = App::create(store, &identity, smoke)?;
    if !args.iter().any(|a| a == "--autostart") && app.smoke.is_none() {
        app.show_panel()?;
    }
    if let Some(message) = app.store.recovery.clone() {
        platform::show_error(app.dock.w, &message);
    }
    let result = app.message_loop();
    drop(app);
    drop(instance);
    drop(engine);
    unsafe {
        CoUninitialize();
    }
    result
}
fn monitor(config: &Config) -> MONITORINFO {
    let list = platform::monitors();
    config
        .settings
        .display_id
        .parse::<usize>()
        .ok()
        .and_then(|i| list.get(i).copied())
        .or_else(|| list.iter().find(|m| m.dwFlags & 1 != 0).copied())
        .or_else(|| list.first().copied())
        .unwrap_or_else(|| unsafe { mem::zeroed() })
}
impl App {
    fn open_external(&mut self, url: &str) -> Result<(), String> {
        if self.store.config.settings.block_network {
            self.status = "已禁止联网，请先在通用设置中关闭此选项".into();
            self.draw_panel();
            return Ok(());
        }
        self.queue_launch(Item {
            kind: "url".into(),
            target: url.into(),
            ..Item::default()
        })
    }
    fn start_network(&mut self, kind: usize, manual: bool) {
        if self.isolated || self.store.config.settings.block_network {
            if manual {
                self.status = "已禁止联网，无法检查更新或获取在线壁纸".into();
                self.draw_panel();
            }
            return;
        }
        if self.network_busy[kind] {
            if manual {
                self.status = "正在连接，请稍候…".into();
                self.draw_panel();
            }
            return;
        }
        self.network_busy[kind] = true;
        let gate = self.network_gate.clone();
        let epoch = gate.epoch();
        let tx = self.network_tx.clone();
        let window = self.dock.w as isize;
        if manual {
            self.status = if kind == 0 {
                "正在检查 GitHub 更新…"
            } else {
                "正在获取随机壁纸…"
            }
            .into();
            self.draw_panel();
        }
        thread::spawn(move || {
            let result = if kind == 0 {
                network::release_bytes(&gate, epoch)
            } else {
                network::wallpaper_bytes(&gate, epoch)
            };
            if tx
                .send(NetworkResult {
                    epoch,
                    kind,
                    manual,
                    result,
                })
                .is_ok()
            {
                unsafe {
                    PostMessageW(window as HWND, M_NETWORK, 0, 0);
                }
            }
        });
    }
    fn network_tick(&mut self) {
        if self.store.config.settings.block_network || self.isolated {
            return;
        }
        let s = &self.store.config.settings;
        let now = network::now();
        if s.auto_update && now >= s.update_remind_after {
            if self
                .latest_release
                .as_ref()
                .is_some_and(|r| r.newer() && r.tag_name != s.ignored_version)
            {
                if self.update_popup.is_none() {
                    let _ = self.show_update();
                }
            } else if now.saturating_sub(s.last_update_check) >= 86400 {
                self.start_network(0, false);
            }
        }
        if self.store.config.settings.background_mode == "random" && !self.wallpaper_attempted {
            self.wallpaper_attempted = true;
            self.start_network(1, false);
        }
    }
    fn finish_network(&mut self) -> Result<(), String> {
        while let Ok(message) = self.network_rx.try_recv() {
            self.network_busy[message.kind] = false;
            if !self.network_gate.allowed(message.epoch) {
                continue;
            }
            match message.result {
                Ok(bytes) if message.kind == 0 => {
                    self.store.config.settings.last_update_check = network::now();
                    match network::Release::parse(&bytes) {
                        Ok(release) => {
                            let s = &self.store.config.settings;
                            let show =
                                network::should_notify(&release, s, network::now(), message.manual);
                            self.status = if release.newer() {
                                format!("发现新版本 {}", release.tag_name)
                            } else {
                                format!("当前 {} 已是最新版本", env!("CARGO_PKG_VERSION"))
                            };
                            self.latest_release = Some(release);
                            if show {
                                self.show_update()?;
                            }
                        }
                        Err(error) => self.status = error,
                    }
                    let result_status = self.status.clone();
                    self.dirty = true;
                    self.save();
                    if !self.dirty {
                        self.status = result_status;
                    }
                    self.draw_panel();
                }
                Ok(bytes) => {
                    if let Some(image) = Image::bytes_sized(&bytes, 192) {
                        std::fs::write(self.store.root.join("wallpaper-cache.jpg"), &bytes)
                            .map_err(|e| e.to_string())?;
                        drop(image);
                        if self.store.config.settings.background_mode == "random" {
                            self.reload_background();
                        }
                        self.status = "随机壁纸已更新，离线时可继续使用".into();
                    } else {
                        self.status = "返回的壁纸格式无法读取，已使用内置图片".into();
                    }
                    self.draw_panel();
                }
                Err(error) => {
                    if message.kind == 0 {
                        self.store.config.settings.last_update_check = network::now();
                        self.dirty = true;
                        self.save();
                    }
                    self.status = if message.kind == 1 {
                        format!("{error}，继续使用本地壁纸")
                    } else {
                        error
                    };
                    self.draw_panel();
                }
            }
        }
        Ok(())
    }
    fn draw_update(&mut self) {
        if let (Some(p), Some(release)) = (&mut self.update_popup, &self.latest_release) {
            p.hits = ui::update_dialog(&mut p.canvas, release, self.update_scroll);
            p.canvas.present(p.w, true);
        }
    }
    fn show_update(&mut self) -> Result<(), String> {
        if self.latest_release.is_none() || self.store.config.settings.block_network {
            return Ok(());
        }
        self.close_context();
        self.close_group();
        self.close_volume();
        let m = monitor(&self.store.config);
        let scale = self.dock.canvas.scale;
        let w = (620. * scale) as i32;
        let h = (520. * scale) as i32;
        self.update_popup = Some(surface(
            7,
            "dock_box · 发现新版本",
            m.rcWork.left + (m.rcWork.right - m.rcWork.left - w) / 2,
            m.rcWork.top + (m.rcWork.bottom - m.rcWork.top - h) / 2,
            w,
            h,
            scale,
        )?);
        self.update_scroll = 0.;
        self.draw_update();
        unsafe {
            SetWindowPos(
                self.update_popup.as_ref().unwrap().w,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        POPUP_OPEN.store(true, Ordering::Relaxed);
        UPDATE_WINDOW.store(
            self.update_popup.as_ref().unwrap().w as isize,
            Ordering::Relaxed,
        );
        Ok(())
    }
    fn create(store: Store, title: &str, smoke: Option<PathBuf>) -> Result<Self, String> {
        let m = monitor(&store.config);
        let d = surface(1, title, m.rcWork.left, m.rcWork.top, 32, 32, 1.)?;
        let (tx, rx) = mpsc::channel();
        let isolated = smoke.is_some() || std::env::args().any(|s| s == "--isolated");
        let gate = network::Gate::new(store.config.settings.block_network);
        let (network_tx, network_rx) = mpsc::channel();
        let mut app = Self {
            store,
            dock: d,
            group: None,
            volume: None,
            context_popup: None,
            context_actions: vec![],
            context_title: String::new(),
            context_hover: None,
            update_popup: None,
            latest_release: None,
            update_scroll: 0.,
            network_gate: gate,
            network_tx,
            network_rx,
            network_busy: [false; 2],
            wallpaper_attempted: false,
            panel: None,
            panel_cache: None,
            panel_backdrop: None,
            panel_scroll_motion: None,
            panel_clock: None,
            panel_timer_running: false,
            corners: Vec::new(),
            images: HashMap::new(),
            icon_attempted: HashMap::new(),
            reflections: HashMap::new(),
            clicked: None,
            desktop_revealed: false,
            desktop_press: None,
            fullscreen_hidden: false,
            state: Interaction::default(),
            layout: ui::DockLayout::default(),
            pointer: None,
            pointer_target: None,
            hover_amount: 0.,
            wave_running: false,
            group_started: None,
            group_progress: 1.,
            group_hover: None,
            page_started: None,
            page_direction: 1.,
            row_drag: None,
            promoted: false,
            page: 0,
            panel_scroll: 0.,
            group_scroll: 0.,
            desktop: Desktop::new(),
            input: None,
            launcher: None,
            tray: false,
            hotkey: false,
            status: "更改会自动保存".into(),
            dirty: false,
            tx,
            rx,
            launches: 0,
            drag: None,
            isolated,
            smoke: smoke.map(|out| Smoke {
                out,
                step: if std::env::args().any(|a| a == "--benchmark") {
                    171
                } else {
                    0
                },
                start: Instant::now(),
                cpu_start: 0,
                baseline_renders: 0,
                checks: Vec::new(),
                paints: 0,
                handles: 0,
                gdi: Vec::new(),
                repeated: 0,
                motion_returned: false,
                panel_frame_ms: vec![],
                panel_intervals_ms: vec![],
                panel_last_frame: None,
            }),
            renders: 0,
            events: [0; 4],
            startup_frame: 12,
        };
        HOST.store(app.dock.w as isize, Ordering::Relaxed);
        TEST_INPUT.store(app.smoke.is_some(), Ordering::Relaxed);
        unsafe {
            app.hotkey = RegisterHotKey(
                app.dock.w,
                1,
                MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                b'D' as u32,
            ) != 0;
            DragAcceptFiles(app.dock.w, 1);
        }
        app.input = Some(Input::start()?);
        app.launcher = Some(Launcher::start(app.dock.w as isize, app.tx.clone())?);
        app.reload_icons();
        app.scan_drives();
        app.reflow()?;
        app.state.hidden = app.store.config.settings.auto_hide;
        app.draw_dock();
        unsafe {
            SetWindowPos(
                app.dock.w,
                ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        app.lower();
        app.update_zorder();
        app.integrations()?;
        if !app.isolated && app.store.config.settings.launch_on_startup {
            if let Err(e) = platform::startup(true) {
                app.status = e;
            }
        }
        if app.store.config.settings.startup_animation
            && !app.store.config.settings.reduce_motion
            && !app.isolated
        {
            app.startup_frame = 0;
            app.draw_dock();
            unsafe {
                SetTimer(app.dock.w, ANIMATION_TIMER, 16, None);
            }
        }
        if app.smoke.is_some() {
            unsafe {
                SetTimer(app.dock.w, SMOKE_TIMER, 40, None);
            }
        }
        if !app.isolated {
            unsafe {
                SetTimer(app.dock.w, NETWORK_TIMER, 2000, None);
            }
        }
        Ok(app)
    }
    fn reload_background(&mut self) {
        self.panel_backdrop = None;
        self.images.remove("__background");
        if self.panel.is_none() {
            return;
        }
        if let Some(image) = background::load(&self.store.config.settings, &self.store.root) {
            self.images.insert("__background".into(), image);
        }
    }
    fn reload_icons(&mut self) {
        let bg = self.images.remove("__background");
        self.images.clear();
        if let Some(bg) = bg {
            self.images.insert("__background".into(), bg);
        }
        self.icon_attempted.clear();
        self.sync_icons();
        self.reflections = ui::reflection_cache(
            &self.store.config.settings,
            &self.store.config.items,
            &self.images,
        );
    }
    fn sync_icons(&mut self) -> bool {
        let expanded = self.panel.is_some() && self.page == 3;
        let scale = platform::scale(self.dock.w);
        let settings = &self.store.config.settings;
        let dock_pixels = settings.icon_size * settings.zoom / 100.
            * (1. + (settings.magnification - 1.) * settings.wave_strength)
            * scale;
        let panel_pixels = self.panel.as_ref().map_or(0., |p| 48. * p.canvas.scale);
        let rounded = |pixels: f32| {
            ((pixels * 1.15 + 2.) / 8.)
                .ceil()
                .mul_add(8., 0.)
                .clamp(32., 192.) as u32
        };
        let top_limit = rounded(
            dock_pixels
                .max(panel_pixels)
                .max(if settings.icon_reflection { 96. } else { 0. }),
        );
        let preview_limit = rounded(dock_pixels * 0.28);
        let group_limit = rounded((settings.group_icon_size * scale).max(panel_pixels));
        let mut required = Vec::new();
        for item in &self.store.config.items {
            required.push((item, top_limit));
            let children = item
                .children
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .filter(|i| i.kind != "separator");
            if expanded || self.state.group.as_deref() == Some(&item.id) {
                required.extend(children.map(|i| (i, group_limit.max(preview_limit))));
            } else {
                required.extend(children.take(4).map(|i| (i, preview_limit)));
            }
        }
        let ids: HashSet<&str> = required.iter().map(|(i, _)| i.id.as_str()).collect();
        let before = self.images.len();
        self.images
            .retain(|id, _| id == "__background" || ids.contains(id.as_str()));
        self.icon_attempted
            .retain(|id, _| ids.contains(id.as_str()));
        let mut changed = self.images.len() != before;
        for (item, limit) in required {
            if self.icon_attempted.get(&item.id) != Some(&limit) {
                self.icon_attempted.insert(item.id.clone(), limit);
                self.images.remove(&item.id);
                if let Some(image) = platform::icon_sized(item, limit) {
                    self.images.insert(item.id.clone(), image);
                }
                changed = true;
            }
        }
        changed
    }
    fn reflow(&mut self) -> Result<(), String> {
        if self.sync_icons() {
            self.reflections = ui::reflection_cache(
                &self.store.config.settings,
                &self.store.config.items,
                &self.images,
            );
        }
        let m = monitor(&self.store.config);
        let s = platform::scale(self.dock.w);
        let settings = &self.store.config.settings;
        let vertical = settings.position == "left" || settings.position == "right";
        self.dock.canvas.set_font_family(&settings.font_family);
        let text_width = (settings
            .label_max_width
            .min((m.rcWork.right - m.rcWork.left) as f32 / s - 32.)
            - settings.label_padding * 2.
            - 4.)
            .max(20.);
        let label_height = if settings.show_labels && !vertical {
            self.store
                .config
                .items
                .iter()
                .map(|i| {
                    self.dock
                        .canvas
                        .measure_text(&i.name, settings.font_size, text_width)
                        .1
                })
                .fold(0f32, f32::max)
        } else {
            0.
        };
        let label_width = self
            .store
            .config
            .items
            .iter()
            .map(|i| {
                (i.name.chars().count() as f32 * settings.font_size
                    + settings.label_padding * 2.
                    + 16.)
                    .clamp(80., settings.label_max_width)
            })
            .fold(0f32, f32::max);
        let max_icon = settings.icon_size * settings.zoom / 100.
            * (1. + (settings.magnification - 1.) * settings.wave_strength);
        let depth = ((max_icon
            + settings.edge_margin.max(0.)
            + ui::dock_outset(settings)
            + settings.click_height
            + settings.dock_inset * 2.
            + if settings.icon_reflection {
                max_icon * settings.reflection_length / 100.
                    + settings.reflection_gap
                    + settings.click_height * 0.5
            } else {
                0.
            }
            + if vertical && settings.show_labels {
                label_width + 45.
            } else {
                label_height + settings.label_gap + settings.wave_lift + 78.
            })
            * s)
            .ceil() as i32;
        let available = if vertical {
            m.rcWork.bottom - m.rcWork.top
        } else {
            m.rcWork.right - m.rcWork.left
        };
        let along =
            (ui::dock_surface_along(settings, &self.store.config.items, available as f32 / s) * s)
                .ceil() as i32;
        let (w, h) = if vertical {
            (depth, along)
        } else {
            (along, depth)
        };
        let center_x = m.rcWork.left + (m.rcWork.right - m.rcWork.left - w) / 2;
        let center_y = m.rcWork.top + (m.rcWork.bottom - m.rcWork.top - h) / 2;
        let outset = (ui::dock_outset(settings) * s).round() as i32;
        let (x, y) = match settings.position.as_str() {
            "top" => (center_x, m.rcWork.top - outset),
            "left" => (m.rcWork.left - outset, center_y),
            "right" => (m.rcWork.right - w + outset, center_y),
            _ => (center_x, m.rcWork.bottom - h + outset),
        };
        unsafe {
            SetWindowPos(
                self.dock.w,
                ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let s = platform::scale(self.dock.w);
        if self.dock.canvas.w != w
            || self.dock.canvas.h != h
            || (self.dock.canvas.scale - s).abs() > 0.01
        {
            self.dock.canvas = Canvas::new(w, h, s)?;
        }
        self.pointer = None;
        self.pointer_target = None;
        self.hover_amount = 0.;
        self.draw_dock();
        if self.group.is_some() {
            self.position_group()?;
        }
        Ok(())
    }
    fn draw_dock(&mut self) {
        let (layout, hits) = ui::dock_effects(
            &mut self.dock.canvas,
            &self.store.config.settings,
            &self.store.config.items,
            &self.images,
            self.pointer,
            self.state.hidden,
            self.hover_amount,
            &self.reflections,
            self.clicked.as_ref().map(|(id, t)| {
                (
                    id.as_str(),
                    t.elapsed().as_secs_f32() * 1000. / self.store.config.settings.click_duration,
                )
            }),
        );
        self.layout = layout;
        self.dock.hits = hits;
        self.dock
            .canvas
            .present_alpha(self.dock.w, (self.startup_frame as u32 * 255 / 12) as u8);
        self.renders += 1;
        let r = platform::rect(self.dock.w);
        let s = self.dock.canvas.scale;
        let strip = self.layout.bounds;
        BX.store(r.left + (strip.x * s).floor() as i32 - 2, Ordering::Relaxed);
        BY.store(r.top + (strip.y * s).floor() as i32 - 2, Ordering::Relaxed);
        BR.store(
            r.left + ((strip.x + strip.w) * s).ceil() as i32 + 2,
            Ordering::Relaxed,
        );
        BB.store(
            r.top + ((strip.y + strip.h) * s).ceil() as i32 + 2,
            Ordering::Relaxed,
        );
        if self.group.is_some() {
            let _ = self.position_group();
        }
    }
    fn draw_group(&mut self) {
        if let (Some(g), Some(id)) = (&mut self.group, &self.state.group) {
            if let Some(item) = self.store.config.find(id) {
                g.hits = ui::group_animated(
                    &mut g.canvas,
                    &self.store.config.settings,
                    item,
                    &self.images,
                    self.group_scroll,
                    self.group_progress,
                    self.group_hover,
                );
                g.canvas
                    .present_alpha(g.w, (255. * (self.group_progress * 3.).min(1.)) as u8);
                self.renders += 1;
            }
        }
    }
    fn draw_panel(&mut self) {
        self.panel_cache = None;
        self.draw_panel_frame();
    }
    fn draw_panel_frame(&mut self) {
        let frame_started = Instant::now();
        if let Some(p) = &mut self.panel {
            let progress = self.page_started.map_or(1., |t| {
                (t.elapsed().as_secs_f32() * 1000. / self.store.config.settings.page_duration)
                    .min(1.)
            });
            if self.panel_cache.is_none() {
                if self.panel_backdrop.is_none() {
                    self.panel_backdrop = Canvas::new(p.canvas.w, p.canvas.h, p.canvas.scale).ok();
                    if let Some(backdrop) = &mut self.panel_backdrop {
                        ui::panel_background(backdrop, &self.images);
                    }
                }
                self.panel_cache = panel::Cache::with_backdrop(
                    &p.canvas,
                    &self.store.config,
                    self.page,
                    &self.images,
                    &self.status,
                    self.panel_scroll,
                    self.panel_backdrop.as_ref(),
                )
                .ok();
            }
            p.hits = if let Some(cache) = &mut self.panel_cache {
                cache.draw(
                    &mut p.canvas,
                    &self.store.config,
                    &self.images,
                    self.panel_scroll,
                    progress,
                    self.page_direction,
                )
            } else {
                ui::panel_animated(
                    &mut p.canvas,
                    &self.store.config,
                    self.page,
                    &self.images,
                    self.panel_scroll,
                    &self.status,
                    progress,
                    self.page_direction,
                )
            };
            if let Some(drag) = &self.row_drag {
                if drag.active {
                    if let Some((id, after, into)) = &drag.target {
                        if let Some(hit) = p
                            .hits
                            .iter()
                            .find(|h| matches!(&h.action,Action::Row(row) if row==id))
                        {
                            if *into {
                                p.canvas.stroke_round(hit.rect, 12., 2., 0xff7197e3);
                            } else {
                                let r = hit.rect;
                                p.canvas.round(
                                    model::Rect::new(
                                        r.x,
                                        r.y + if *after { r.h + 2. } else { -4. },
                                        r.w,
                                        3.,
                                    ),
                                    1.5,
                                    0xff7197e3,
                                );
                            }
                        }
                    }
                }
            }
            p.canvas.present(p.w, true);
            self.renders += 1;
            if self.page_started.is_some() || self.panel_scroll_motion.is_some() {
                if let Some(smoke) = &mut self.smoke {
                    let now = Instant::now();
                    smoke
                        .panel_frame_ms
                        .push(frame_started.elapsed().as_secs_f64() * 1000.);
                    if let Some(previous) = smoke.panel_last_frame.replace(now) {
                        smoke
                            .panel_intervals_ms
                            .push(now.duration_since(previous).as_secs_f64() * 1000.);
                    }
                }
            }
        }
    }
    fn show_panel(&mut self) -> Result<(), String> {
        if self.panel.is_none() {
            let m = monitor(&self.store.config);
            let s = self.dock.canvas.scale;
            let fit = s
                .min((m.rcWork.right - m.rcWork.left) as f32 / 1020.)
                .min((m.rcWork.bottom - m.rcWork.top) as f32 / 735.);
            let w = (1020. * fit) as i32;
            let h = (735. * fit) as i32;
            let p = surface(
                3,
                "dock_box · 控制中心",
                m.rcWork.left + (m.rcWork.right - m.rcWork.left - w) / 2,
                m.rcWork.top + (m.rcWork.bottom - m.rcWork.top - h) / 2,
                w,
                h,
                fit,
            )?;
            self.panel = Some(p);
            self.reload_background();
        }
        self.sync_icons();
        self.draw_panel();
        if let Some(p) = &self.panel {
            unsafe {
                SetWindowPos(
                    p.w,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
                SetForegroundWindow(p.w);
            }
        }
        Ok(())
    }
    fn close_panel(&mut self) {
        self.panel = None;
        self.panel_cache = None;
        self.panel_backdrop = None;
        self.panel_scroll_motion = None;
        self.panel_clock = None;
        self.panel_timer_running = false;
        self.images.remove("__background");
        self.page_started = None;
        self.row_drag = None;
        if self.drag.as_ref().is_some_and(|(w, _)| *w != self.dock.w) {
            self.drag = None;
        }
        unsafe {
            KillTimer(self.dock.w, PAGE_TIMER);
            KillTimer(self.dock.w, BACKGROUND_TIMER);
        }
        self.sync_icons();
    }
    fn schedule_panel_animation(&mut self) {
        let active = self.panel.is_some()
            && (self.page_started.is_some() || self.panel_scroll_motion.is_some());
        unsafe {
            if active {
                if !self.panel_timer_running {
                    self.panel_clock =
                        panel::AnimationClock::start(self.dock.w as isize, M_PANEL_FRAME);
                    self.panel_timer_running = self.panel_clock.is_some()
                        || SetTimer(self.dock.w, PAGE_TIMER, 10, None) != 0;
                }
            } else {
                KillTimer(self.dock.w, PAGE_TIMER);
                self.panel_clock = None;
                self.panel_timer_running = false;
            }
        }
    }
    fn tick_panel(&mut self) {
        if let Some(clock) = &self.panel_clock {
            clock.acknowledge();
        }
        if self.panel.is_none()
            || (self.page_started.is_none() && self.panel_scroll_motion.is_none())
        {
            self.schedule_panel_animation();
            return;
        }
        if self.page_started.is_none_or(|t| {
            t.elapsed().as_secs_f32() * 1000. >= self.store.config.settings.page_duration
        }) {
            self.page_started = None;
        }
        if let Some(motion) = &self.panel_scroll_motion {
            let (scroll, finished) = motion.sample();
            self.panel_scroll = scroll;
            if finished {
                self.panel_scroll_motion = None;
            }
        }
        self.draw_panel_frame();
        if self.page_started.is_none() && self.panel_scroll_motion.is_none() {
            self.schedule_panel_animation();
        }
    }
    fn close_volume(&mut self) {
        if self
            .drag
            .as_ref()
            .is_some_and(|(_, h)| matches!(h.action, Action::Number("volume", _)))
        {
            self.drag = None;
            unsafe {
                ReleaseCapture();
            }
        }
        self.volume = None;
        unsafe {
            KillTimer(self.dock.w, VOLUME_TIMER);
        }
        POPUP_OPEN.store(
            self.group.is_some() || self.context_popup.is_some() || self.update_popup.is_some(),
            Ordering::Relaxed,
        );
        self.update_zorder();
        self.arm_hide();
    }
    fn draw_volume(&mut self) {
        if let Some(v) = &mut self.volume {
            v.surface.hits = ui::volume(
                &mut v.surface.canvas,
                v.level,
                v.muted,
                v.endpoint.is_some(),
            );
            v.surface.canvas.present(v.surface.w, true);
            self.renders += 1;
        }
    }
    fn toggle_volume(&mut self) -> Result<(), String> {
        if self.volume.is_some() {
            self.close_volume();
            return Ok(());
        }
        self.close_group();
        let endpoint = audio::Volume::open();
        let (endpoint, level, muted) = match endpoint.and_then(|e| e.read().map(|(l, m)| (e, l, m)))
        {
            Ok((e, l, m)) => (Some(e), l, m),
            Err(e) => {
                self.status = e;
                (None, 0., false)
            }
        };
        let m = monitor(&self.store.config);
        let scale = self.dock.canvas.scale;
        let (w, h) = ((76. * scale) as i32, (208. * scale) as i32);
        let d = platform::rect(self.dock.w);
        let r = self
            .store
            .config
            .items
            .iter()
            .find(|i| i.target == "sound")
            .and_then(|i| {
                self.layout
                    .icons
                    .iter()
                    .find(|(id, _)| *id == i.id)
                    .map(|(_, r)| *r)
            })
            .unwrap_or(self.layout.strip);
        let cx = d.left + ((r.x + r.w / 2.) * scale) as i32;
        let cy = d.top + ((r.y + r.h / 2.) * scale) as i32;
        let (x, y) = match self.store.config.settings.position.as_str() {
            "top" => (cx - w / 2, d.top + ((r.y + r.h) * scale) as i32 + 8),
            "left" => (d.left + ((r.x + r.w) * scale) as i32 + 8, cy - h / 2),
            "right" => (d.left + (r.x * scale) as i32 - w - 8, cy - h / 2),
            _ => (cx - w / 2, d.top + (r.y * scale) as i32 - h - 8),
        };
        let surface = surface(
            5,
            "dock_box · 音量",
            x.clamp(m.rcWork.left, (m.rcWork.right - w).max(m.rcWork.left)),
            y.clamp(m.rcWork.top, (m.rcWork.bottom - h).max(m.rcWork.top)),
            w,
            h,
            scale,
        )?;
        self.volume = Some(VolumePopup {
            surface,
            endpoint,
            level,
            muted,
        });
        self.draw_volume();
        POPUP_OPEN.store(true, Ordering::Relaxed);
        self.update_zorder();
        unsafe {
            SetWindowPos(
                self.volume.as_ref().unwrap().surface.w,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            SetTimer(self.dock.w, VOLUME_TIMER, 250, None);
            KillTimer(self.dock.w, HIDE_TIMER);
        }
        Ok(())
    }
    fn close_group(&mut self) {
        GROUP_WINDOW.store(0, Ordering::Relaxed);
        POPUP_OPEN.store(
            self.volume.is_some() || self.context_popup.is_some() || self.update_popup.is_some(),
            Ordering::Relaxed,
        );
        self.state.group = None;
        self.group = None;
        self.group_scroll = 0.;
        self.group_started = None;
        self.group_progress = 1.;
        self.group_hover = None;
        self.sync_icons();
        unsafe {
            KillTimer(self.dock.w, GROUP_TIMER);
        }
        POPUP_OPEN.store(
            self.volume.is_some() || self.context_popup.is_some() || self.update_popup.is_some(),
            Ordering::Relaxed,
        );
        self.update_zorder();
        self.arm_hide();
    }
    fn toggle_group(&mut self, id: &str) -> Result<(), String> {
        self.close_volume();
        if self.state.group.as_deref() == Some(id) {
            self.close_group();
            return Ok(());
        }
        self.close_group();
        self.state.toggle_group(id);
        self.sync_icons();
        self.state.hidden = false;
        self.group_scroll = 0.;
        self.draw_dock();
        self.position_group()?;
        self.group_progress =
            if self.store.config.settings.reduce_motion || TEST_INPUT.load(Ordering::Relaxed) {
                1.
            } else {
                0.
            };
        if self.group_progress < 1. {
            self.group_started = Some(Instant::now());
            unsafe {
                SetTimer(self.dock.w, GROUP_TIMER, 16, None);
            }
        }
        self.draw_group();
        GROUP_WINDOW.store(
            self.group.as_ref().map_or(0, |g| g.w as isize),
            Ordering::Relaxed,
        );
        POPUP_OPEN.store(true, Ordering::Relaxed);
        self.update_zorder();
        if let Some(g) = &self.group {
            unsafe {
                ShowWindow(g.w, SW_SHOWNOACTIVATE);
            }
        }
        Ok(())
    }
    fn position_group(&mut self) -> Result<(), String> {
        let Some(id) = self.state.group.as_ref() else {
            return Ok(());
        };
        let Some(item) = self.store.config.find(id) else {
            self.close_group();
            return Ok(());
        };
        let m = monitor(&self.store.config);
        let s = self.dock.canvas.scale;
        let (work_w, work_h) = (
            (m.rcWork.right - m.rcWork.left) as f32,
            (m.rcWork.bottom - m.rcWork.top) as f32,
        );
        let (w, h) = ui::group_size(
            &self.store.config.settings,
            item.children.as_ref().map_or(0, Vec::len),
            work_h / s,
        );
        let (w, h) = ((w * s).min(work_w) as i32, (h * s).min(work_h) as i32);
        let d = platform::rect(self.dock.w);
        let icon = self
            .layout
            .icons
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, r)| *r)
            .unwrap_or(self.layout.strip);
        let cx = d.left + ((icon.x + icon.w / 2.) * s) as i32;
        let cy = d.top + ((icon.y + icon.h / 2.) * s) as i32;
        let anchor_x = (ui::group_anchor_x(&self.store.config.settings, w as f32 / s) * s) as i32;
        let (x, y) = match self.store.config.settings.position.as_str() {
            "top" => (cx - anchor_x, d.top + ((icon.y + icon.h) * s) as i32 + 8),
            "left" => (d.left + ((icon.x + icon.w) * s) as i32 + 12, cy - h / 2),
            "right" => (d.left + (icon.x * s) as i32 - w - 12, cy - h / 2),
            _ => (cx - anchor_x, d.top + (icon.y * s) as i32 - h - 8),
        };
        let x = x.clamp(m.rcWork.left, (m.rcWork.right - w).max(m.rcWork.left));
        let y = y.clamp(m.rcWork.top, (m.rcWork.bottom - h).max(m.rcWork.top));
        if let Some(g) = &mut self.group {
            unsafe {
                SetWindowPos(
                    g.w,
                    ptr::null_mut(),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            if g.canvas.w != w || g.canvas.h != h {
                g.canvas = Canvas::new(w, h, s)?;
            }
        } else {
            self.group = Some(surface(2, "dock_box · 分类", x, y, w, h, s)?);
            unsafe {
                DragAcceptFiles(self.group.as_ref().unwrap().w, 1);
            }
        }
        Ok(())
    }
    fn update_zorder(&mut self) {
        let top = self
            .state
            .promoted(&self.store.config.settings, self.desktop_revealed)
            || self.volume.is_some();
        if top != self.promoted {
            if top {
                unsafe {
                    SetWindowPos(
                        self.dock.w,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            } else {
                self.lower();
            }
            self.promoted = top;
        }
        if let Some(g) = &self.group {
            unsafe {
                SetWindowPos(
                    g.w,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
    fn sync_fullscreen(&mut self) {
        let hidden = self.store.config.settings.hide_fullscreen
            && platform::fullscreen_foreground(self.dock.w);
        if hidden != self.fullscreen_hidden {
            self.fullscreen_hidden = hidden;
            unsafe {
                ShowWindow(
                    self.dock.w,
                    if hidden { SW_HIDE } else { SW_SHOWNOACTIVATE },
                );
            }
        }
    }
    fn lower(&self) {
        unsafe {
            SetWindowPos(
                self.dock.w,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            // NOTOPMOST alone puts a window at the front of the normal band.
            // Explicitly return the dock behind the foreground application's window.
            let foreground = GetForegroundWindow();
            if self.store.config.settings.dock_layer == "bottom" {
                platform::lower_to_desktop(self.dock.w);
                return;
            }
            if foreground != self.dock.w
                && !foreground.is_null()
                && IsWindowVisible(foreground) != 0
                && GetWindowLongPtrW(foreground, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
            {
                SetWindowPos(
                    self.dock.w,
                    foreground,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
    fn global_move(&mut self, p: POINT) {
        self.sync_fullscreen();
        let d = platform::rect(self.dock.w);
        let s = self.dock.canvas.scale;
        let local = ((p.x - d.left) as f32 / s, (p.y - d.top) as f32 / s);
        let inside = self.layout.bounds.contains(local.0, local.1)
            && platform::dock_exposed(self.dock.w, p)
            && !(self.store.config.settings.hide_fullscreen
                && platform::fullscreen_foreground(self.dock.w));
        let in_group = self
            .group
            .as_ref()
            .map_or(false, |g| platform::contains(g.w, p));
        if !in_group && self.group_hover.take().is_some() {
            self.draw_group();
        }
        let changed = self.state.hovering != inside;
        self.state.hovering = inside;
        WATCH_MOVE.store(inside || in_group, Ordering::Relaxed);
        if inside {
            unsafe {
                KillTimer(self.dock.w, HIDE_TIMER);
            }
            self.state.hidden = false;
        }
        let target = if inside { Some(local) } else { None };
        if self.pointer_target != target || changed {
            self.pointer_target = target;
            if self.store.config.settings.reduce_motion || TEST_INPUT.load(Ordering::Relaxed) {
                self.pointer = target;
                self.hover_amount = if inside { 1. } else { 0. };
                self.draw_dock();
            } else {
                if self.pointer.is_none() {
                    self.pointer = target;
                }
                if !self.wave_running {
                    self.wave_running = true;
                    unsafe {
                        SetTimer(self.dock.w, WAVE_TIMER, 16, None);
                    }
                }
            }
        }
        if changed {
            self.update_zorder();
            if !inside {
                self.arm_hide();
            }
        }
    }
    fn outside_press(&mut self, p: POINT, m: u32) {
        if self
            .context_popup
            .as_ref()
            .is_some_and(|c| !platform::contains(c.w, p))
        {
            self.close_context();
        }
        let d = platform::rect(self.dock.w);
        let local = (
            (p.x - d.left) as f32 / self.dock.canvas.scale,
            (p.y - d.top) as f32 / self.dock.canvas.scale,
        );
        let in_dock =
            self.layout.bounds.contains(local.0, local.1) && platform::dock_exposed(self.dock.w, p);
        if self
            .volume
            .as_ref()
            .is_some_and(|v| unsafe { WindowFromPoint(p) != v.surface.w })
            && !in_dock
        {
            self.close_volume();
        }
        let in_group = self.group.as_ref().map_or(false, |g| {
            if unsafe { WindowFromPoint(p) } != g.w {
                return false;
            }
            let r = platform::rect(g.w);
            let s = g.canvas.scale;
            let p = ((p.x - r.left) as f32 / s, (p.y - r.top) as f32 / s);
            g.hits.iter().any(|h| h.rect.contains(p.0, p.1))
        });
        self.state.outside_press(in_dock, in_group);
        if self.state.group.is_none() && self.group.is_some() {
            self.close_group();
        }
        if m == WM_LBUTTONDOWN && Desktop::is_desktop(p) {
            self.desktop_press = Some(p);
            unsafe {
                SetTimer(self.dock.w, DESKTOP_TIMER, 35, None);
            }
        }
        if m == WM_MBUTTONDOWN
            && self.store.config.settings.middle_click_desktop
            && !self.isolated
            && Desktop::is_desktop(p)
        {
            self.store.config.settings.hide_desktop_icons = self.desktop.toggle();
            self.changed(false);
        }
    }
    fn arm_hide(&self) {
        if self.store.config.settings.auto_hide
            && !self.state.hovering
            && self.group.is_none()
            && self.volume.is_none()
            && !self.state.context
        {
            unsafe {
                SetTimer(
                    self.dock.w,
                    HIDE_TIMER,
                    self.store.config.settings.hide_delay as u32,
                    None,
                );
            }
        }
    }
    fn update_corners(&mut self) -> Result<(), String> {
        self.corners.clear();
        if !self.store.config.settings.screen_corners {
            return Ok(());
        }
        for m in platform::monitors() {
            let mut dpi_x = 96;
            let mut dpi_y = 96;
            unsafe {
                GetDpiForMonitor(
                    MonitorFromPoint(
                        POINT {
                            x: m.rcMonitor.left,
                            y: m.rcMonitor.top,
                        },
                        MONITOR_DEFAULTTONEAREST,
                    ),
                    MDT_EFFECTIVE_DPI,
                    &mut dpi_x,
                    &mut dpi_y,
                );
            }
            let s = dpi_x as f32 / 96.;
            let radius = (self.store.config.settings.corner_radius * s).ceil() as i32;
            for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
                let x = if right {
                    m.rcMonitor.right - radius
                } else {
                    m.rcMonitor.left
                };
                let y = if bottom {
                    m.rcMonitor.bottom - radius
                } else {
                    m.rcMonitor.top
                };
                let mut c = surface(4, "dock_box · 屏幕圆角", x, y, radius, radius, s)?;
                c.canvas
                    .raw_pixels(&model::corner_pixels(radius as usize, right, bottom));
                c.canvas.present(c.w, true);
                unsafe {
                    SetWindowPos(
                        c.w,
                        HWND_TOPMOST,
                        x,
                        y,
                        radius,
                        radius,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                self.corners.push(c);
            }
        }
        Ok(())
    }
    fn tray(&mut self) {
        let enabled = self.store.config.settings.show_tray && !self.isolated;
        if self.tray == enabled {
            return;
        }
        unsafe {
            let mut n: NOTIFYICONDATAW = mem::zeroed();
            n.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
            n.hWnd = self.dock.w;
            n.uID = 1;
            n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            n.uCallbackMessage = M_TRAY;
            n.hIcon = LoadIconW(GetModuleHandleW(ptr::null()), 1usize as *const u16);
            if n.hIcon.is_null() {
                n.hIcon = LoadIconW(ptr::null_mut(), IDI_APPLICATION);
            }
            let tip = wide("dock_box · 双击打开控制中心");
            n.szTip[..tip.len()].copy_from_slice(&tip);
            if Shell_NotifyIconW(if enabled { NIM_ADD } else { NIM_DELETE }, &n) != 0 {
                self.tray = enabled;
            }
        }
    }
    fn integrations(&mut self) -> Result<(), String> {
        MIDDLE.store(
            self.store.config.settings.middle_click_desktop && !self.isolated,
            Ordering::Relaxed,
        );
        self.tray();
        if !self.isolated {
            self.desktop.apply(&self.store.config.settings);
        }
        self.sync_fullscreen();
        self.update_corners()?;
        Ok(())
    }
    fn changed(&mut self, layout: bool) {
        self.dirty = true;
        self.status = "更改已应用，正在保存…".into();
        unsafe {
            SetTimer(self.dock.w, SAVE_TIMER, 350, None);
        }
        if layout {
            if let Err(e) = self.reflow() {
                self.error(e);
            }
        } else {
            self.draw_dock();
            if self.group.is_some() {
                if let Err(e) = self.position_group() {
                    self.error(e);
                }
            }
        }
        self.draw_group();
        self.draw_panel();
    }
    fn save(&mut self) {
        if self.dirty {
            match self.store.save() {
                Ok(()) => {
                    self.dirty = false;
                    self.status = "已保存到本机".into();
                }
                Err(e) => self.status = format!("保存失败：{e}"),
            };
            self.draw_panel();
        }
    }
    fn error(&mut self, e: String) {
        self.status = e.clone();
        self.draw_panel();
        platform::show_error(self.panel.as_ref().map_or(self.dock.w, |p| p.w), &e);
    }
    fn launch(&mut self, id: &str) -> Result<(), String> {
        let Some(item) = self.store.config.find(id).cloned() else {
            return Ok(());
        };
        if !self.store.config.settings.reduce_motion
            && self.store.config.settings.click_effect != "none"
        {
            self.clicked = Some((id.into(), Instant::now()));
            unsafe {
                SetTimer(self.dock.w, CLICK_TIMER, 16, None);
            }
            self.draw_dock();
        }
        if item.kind == "group" {
            return self.toggle_group(id);
        }
        if item.kind == "builtin" && item.target == "settings" {
            self.close_group();
            return self.show_panel();
        }
        if item.kind == "builtin" && item.target == "sound" {
            return self.toggle_volume();
        }
        self.close_volume();
        self.close_group();
        self.queue_launch(item)
    }
    fn queue_launch(&mut self, item: Item) -> Result<(), String> {
        if self.launches >= 8 {
            return Err("正在启动应用，请稍后重试".into());
        }
        self.launcher
            .as_ref()
            .ok_or("Shell启动线程已退出")?
            .send(item)?;
        self.launches += 1;
        Ok(())
    }
    fn owner(&self) -> HWND {
        self.panel.as_ref().map_or(self.dock.w, |p| p.w)
    }
    fn action(&mut self, a: Action, source: HWND) -> Result<(), String> {
        if matches!(
            a,
            Action::UpdateOpen | Action::UpdateLater | Action::UpdateIgnore
        ) {
            UPDATE_WINDOW.store(0, Ordering::Relaxed);
            POPUP_OPEN.store(
                self.group.is_some() || self.volume.is_some() || self.context_popup.is_some(),
                Ordering::Relaxed,
            );
        }
        if self.context_popup.as_ref().is_some_and(|p| p.w == source) {
            self.close_context();
        }
        match a {
            Action::OpenProject => self.open_external(network::PROJECT)?,
            Action::OpenLicense => unsafe {
                MessageBoxW(
                    self.owner(),
                    wide(include_str!("../LICENSE")).as_ptr(),
                    wide("MIT 许可证").as_ptr(),
                    MB_OK,
                );
            },
            Action::PickBackground => {
                if let Some(path) = platform::pick_file(self.owner(), false, false) {
                    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024
                    {
                        return Err("背景图片不能超过 16 MB".into());
                    }
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    if bytes.len() > 16 * 1024 * 1024 || Image::bytes_sized(&bytes, 192).is_none() {
                        return Err("请选择有效的 PNG / JPEG 图片（不超过 16 MB）".into());
                    }
                    let dest = self.store.root.join("background-custom.img");
                    std::fs::write(&dest, bytes).map_err(|e| e.to_string())?;
                    self.store.config.settings.background_path =
                        dest.to_string_lossy().into_owned();
                    self.store.config.settings.background_mode = "custom".into();
                    self.reload_background();
                    self.changed(false);
                }
            }
            Action::NextBackground => {
                let settings = &mut self.store.config.settings;
                settings.background_index = (settings.background_index + 1.) % 4.;
                if settings.background_mode == "random" && !settings.block_network {
                    self.start_network(1, true);
                } else {
                    settings.background_mode = "builtin".into();
                }
                self.reload_background();
                self.changed(false);
            }
            Action::CheckUpdate => {
                self.start_network(0, true);
            }
            Action::UpdateOpen => {
                if let Some(release) = &self.latest_release {
                    self.open_external(&release.html_url.clone())?;
                }
                self.update_popup = None;
                self.store.config.settings.update_remind_after = network::now() + 86400;
                self.changed(false);
            }
            Action::UpdateLater => {
                self.update_popup = None;
                self.store.config.settings.update_remind_after = network::now() + 14400;
                self.changed(false);
            }
            Action::UpdateIgnore => {
                if let Some(release) = &self.latest_release {
                    self.store.config.settings.ignored_version = release.tag_name.clone();
                }
                self.update_popup = None;
                self.changed(false);
            }
            Action::Page(page) => {
                if self.page != page.min(6)
                    && self.panel.is_some()
                    && !self.store.config.settings.reduce_motion
                    && !TEST_INPUT.load(Ordering::Relaxed)
                {
                    self.page_direction = if page > self.page { 1. } else { -1. };
                    self.page_started = Some(Instant::now());
                }
                self.page = page.min(6);
                self.panel_scroll = 0.;
                self.panel_scroll_motion = None;
                self.show_panel()?;
                self.schedule_panel_animation();
            }
            Action::Close => {
                if self.update_popup.as_ref().is_some_and(|p| p.w == source) {
                    self.action(Action::UpdateLater, source)?;
                } else if self.panel.as_ref().is_some_and(|p| p.w == source) {
                    self.close_panel();
                } else if self.volume.as_ref().is_some_and(|v| v.surface.w == source) {
                    self.close_volume();
                } else {
                    self.close_group();
                }
            }
            Action::Minimize => {
                self.close_panel();
            }
            Action::Quit => unsafe {
                PostQuitMessage(0);
            },
            Action::Launch(id) => {
                if id == "__taskmgr" {
                    self.queue_launch(Item {
                        kind: "builtin".into(),
                        target: "taskmgr".into(),
                        ..Item::default()
                    })?;
                } else {
                    self.launch(&id)?;
                }
            }
            Action::Volume => self.toggle_volume()?,
            Action::Mute => {
                if let Some(v) = &mut self.volume {
                    if let Some(e) = &v.endpoint {
                        e.mute(!v.muted)?;
                        v.muted = !v.muted;
                    }
                }
                self.draw_volume();
            }
            Action::Toggle(key) => {
                let s = &mut self.store.config.settings;
                let slot = match key {
                    "blockNetwork" => &mut s.block_network,
                    "autoUpdate" => &mut s.auto_update,
                    "autoHide" => &mut s.auto_hide,
                    "showLabels" => &mut s.show_labels,
                    "reduceMotion" => &mut s.reduce_motion,
                    "showGroupAddButton" => &mut s.show_group_add_button,
                    "showGroupIndicator" => &mut s.show_group_indicator,
                    "dockShadow" => &mut s.dock_shadow,
                    "screenCorners" => &mut s.screen_corners,
                    "hideDesktopIcons" => &mut s.hide_desktop_icons,
                    "middleClickDesktop" => &mut s.middle_click_desktop,
                    "launchOnStartup" => &mut s.launch_on_startup,
                    "showTray" => &mut s.show_tray,
                    "detectUsb" => &mut s.detect_usb,
                    "startupAnimation" => &mut s.startup_animation,
                    "iconReflection" => &mut s.icon_reflection,
                    "groupShadow" => &mut s.group_shadow,
                    "hoverRaise" => &mut s.hover_raise,
                    "hideFullscreen" => &mut s.hide_fullscreen,
                    "taskbarBorder" => &mut s.taskbar_border,
                    _ => return Ok(()),
                };
                *slot = !*slot;
                if key == "reduceMotion" && self.store.config.settings.reduce_motion {
                    if let Some(motion) = self.panel_scroll_motion.take() {
                        self.panel_scroll = motion.target;
                    }
                    self.page_started = None;
                    self.schedule_panel_animation();
                }
                if key == "blockNetwork" {
                    self.network_gate
                        .set_blocked(self.store.config.settings.block_network);
                    self.update_popup = None;
                    UPDATE_WINDOW.store(0, Ordering::Relaxed);
                    self.status = if self.store.config.settings.block_network {
                        "已禁止联网，更新与在线壁纸已暂停"
                    } else {
                        "已允许联网"
                    }
                    .into();
                }
                if key == "launchOnStartup" && !self.isolated {
                    if let Err(e) = platform::startup(self.store.config.settings.launch_on_startup)
                    {
                        self.store.config.settings.launch_on_startup =
                            !self.store.config.settings.launch_on_startup;
                        return Err(e);
                    }
                }
                if key == "autoHide" {
                    self.state.hidden = false;
                    self.arm_hide();
                }
                if key == "detectUsb" {
                    self.scan_drives();
                }
                self.integrations()?;
                if key == "iconReflection" {
                    self.reflections = ui::reflection_cache(
                        &self.store.config.settings,
                        &self.store.config.items,
                        &self.images,
                    );
                }
                self.update_zorder();
                self.changed(true);
            }
            Action::Number(key, value) => {
                if key == "volume" {
                    if let Some(v) = &mut self.volume {
                        if let Some(e) = &v.endpoint {
                            e.set(value)?;
                            if v.muted && value > 0. {
                                e.mute(false)?;
                                v.muted = false;
                            }
                            v.level = value.clamp(0., 100.);
                        }
                    }
                    self.draw_volume();
                    return Ok(());
                }
                let s = &mut self.store.config.settings;
                let value = if matches!(key, "magnification" | "waveSmoothing" | "waveStrength") {
                    value / 100.
                } else {
                    value
                };
                let slot = match key {
                    "iconSize" => &mut s.icon_size,
                    "fontSize" => &mut s.font_size,
                    "groupFontSize" => &mut s.group_font_size,
                    "groupIconSize" => &mut s.group_icon_size,
                    "gap" => &mut s.gap,
                    "edgeMargin" => &mut s.edge_margin,
                    "opacity" => &mut s.opacity,
                    "radius" => &mut s.radius,
                    "hideDelay" => &mut s.hide_delay,
                    "magnification" => &mut s.magnification,
                    "cornerRadius" => &mut s.corner_radius,
                    "taskbarOpacity" => &mut s.taskbar_opacity,
                    "dockBorderWidth" => &mut s.dock_border_width,
                    "dockShadowOpacity" => &mut s.dock_shadow_opacity,
                    "waveRange" => &mut s.wave_range,
                    "waveLift" => &mut s.wave_lift,
                    "waveSmoothing" => &mut s.wave_smoothing,
                    "clickDuration" => &mut s.click_duration,
                    "clickHeight" => &mut s.click_height,
                    "labelOpacity" => &mut s.label_opacity,
                    "labelRadius" => &mut s.label_radius,
                    "labelGap" => &mut s.label_gap,
                    "groupOpacity" => &mut s.group_opacity,
                    "groupRadius" => &mut s.group_radius,
                    "groupBorderWidth" => &mut s.group_border_width,
                    "groupGap" => &mut s.group_gap,
                    "gridColumns" => &mut s.grid_columns,
                    "reflectionOpacity" => &mut s.reflection_opacity,
                    "reflectionLength" => &mut s.reflection_length,
                    "reflectionGap" => &mut s.reflection_gap,
                    "triggerLength" => &mut s.trigger_length,
                    "triggerThickness" => &mut s.trigger_thickness,
                    "offset" => &mut s.offset,
                    "zoom" => &mut s.zoom,
                    "dockPadding" => &mut s.dock_padding,
                    "dockInset" => &mut s.dock_inset,
                    "labelMaxWidth" => &mut s.label_max_width,
                    "labelPadding" => &mut s.label_padding,
                    "groupWidth" => &mut s.group_width,
                    "groupDuration" => &mut s.group_duration,
                    "pageDuration" => &mut s.page_duration,
                    "menuVisibleRows" => &mut s.menu_visible_rows,
                    "stackLabelWidth" => &mut s.stack_label_width,
                    "stackGap" => &mut s.stack_gap,
                    "fanCurve" => &mut s.fan_curve,
                    "backgroundOpacity" => &mut s.background_opacity,
                    "backgroundBlur" => &mut s.background_blur,
                    "waveStrength" => &mut s.wave_strength,
                    _ => return Ok(()),
                };
                if (*slot - value).abs() < 0.001 {
                    return Ok(());
                }
                *slot = value;
                s.normalize();
                if key == "groupIconSize" {
                    self.sync_icons();
                }
                if matches!(key, "backgroundBlur" | "backgroundOpacity") && self.panel.is_some() {
                    unsafe {
                        SetTimer(self.dock.w, BACKGROUND_TIMER, 120, None);
                    }
                }
                if key == "cornerRadius" {
                    self.update_corners()?;
                }
                if key == "taskbarOpacity" && !self.isolated {
                    self.desktop.apply(&self.store.config.settings);
                }
                if matches!(key, "reflectionOpacity" | "reflectionLength") {
                    self.reflections = ui::reflection_cache(
                        &self.store.config.settings,
                        &self.store.config.items,
                        &self.images,
                    );
                }
                self.changed(matches!(
                    key,
                    "iconSize"
                        | "fontSize"
                        | "gap"
                        | "edgeMargin"
                        | "magnification"
                        | "waveRange"
                        | "waveLift"
                        | "clickHeight"
                        | "labelGap"
                        | "reflectionLength"
                        | "reflectionGap"
                        | "offset"
                        | "zoom"
                        | "dockPadding"
                        | "dockInset"
                        | "labelMaxWidth"
                        | "labelPadding"
                        | "waveStrength"
                ));
            }
            Action::Choice(key, value) => {
                let s = &mut self.store.config.settings;
                match key {
                    "backgroundMode" => s.background_mode = value,
                    "position" => s.position = value,
                    "theme" => s.theme = value,
                    "dockColor" => s.dock_color = value,
                    "dockBorderColor" => s.dock_border_color = value,
                    "groupLayout" => s.group_layout = value,
                    "hoverEffect" => s.hover_effect = value,
                    "taskbarStyle" => s.taskbar_style = value,
                    "clickEffect" => s.click_effect = value,
                    "labelColor" => s.label_color = value,
                    "labelTextColor" => s.label_text_color = value,
                    "groupColor" => s.group_color = value,
                    "groupTextColor" => s.group_text_color = value,
                    "groupBorderColor" => s.group_border_color = value,
                    "dockLayer" => s.dock_layer = value,
                    "taskbarColor" => s.taskbar_color = value,
                    "taskbarBlur" => s.taskbar_blur = value,
                    "displayId" => s.display_id = value,
                    "fontFamily" => s.font_family = value,
                    "triggerColor" => s.trigger_color = value,
                    "labelPreset" => {
                        s.label_opacity = if value == "clear" { 0. } else { 96. };
                        s.label_color = if value == "dark" {
                            "#293849"
                        } else {
                            "#ffffff"
                        }
                        .into();
                        s.label_text_color = if value == "light" {
                            "#24313c"
                        } else {
                            "#ffffff"
                        }
                        .into();
                    }
                    _ => return Ok(()),
                }
                s.normalize();
                if key == "backgroundMode" {
                    self.reload_background();
                    if self.store.config.settings.background_mode == "random" {
                        self.start_network(1, false);
                    }
                    if self.store.config.settings.background_mode == "custom"
                        && self.store.config.settings.background_path.is_empty()
                    {
                        self.action(Action::PickBackground, source)?;
                    }
                }
                self.integrations()?;
                if key == "position" {
                    self.reflections = ui::reflection_cache(
                        &self.store.config.settings,
                        &self.store.config.items,
                        &self.images,
                    );
                }
                if key == "dockLayer" {
                    self.lower();
                    self.promoted = false;
                }
                self.update_zorder();
                self.changed(true);
            }
            Action::PickColor(key) => {
                let s = &self.store.config.settings;
                let current = match key {
                    "dockBorderColor" => &s.dock_border_color,
                    "labelColor" => &s.label_color,
                    "labelTextColor" => &s.label_text_color,
                    "groupColor" => &s.group_color,
                    "groupTextColor" => &s.group_text_color,
                    "groupBorderColor" => &s.group_border_color,
                    "taskbarColor" => &s.taskbar_color,
                    "triggerColor" => &s.trigger_color,
                    _ => &s.dock_color,
                };
                if let Some(value) = platform::pick_color(self.owner(), current) {
                    self.action(Action::Choice(key, value), source)?;
                }
            }
            Action::Collapse(id) => {
                if let Some(item) = self
                    .store
                    .config
                    .items
                    .iter_mut()
                    .find(|i| i.id == id && i.kind == "group")
                {
                    item.collapsed = !item.collapsed;
                }
                self.panel_scroll = self
                    .panel_scroll
                    .min(ui::panel_scroll_max(&self.store.config, self.page));
                self.changed(false);
            }
            Action::Row(id) => {
                if self
                    .store
                    .config
                    .find(&id)
                    .is_some_and(|i| i.kind == "group")
                {
                    self.action(Action::Collapse(id), source)?;
                }
            }
            Action::MoveMenu(id) => {
                let mut choices = vec![("移到 Dock 主栏".to_string(), None)];
                if self
                    .store
                    .config
                    .find(&id)
                    .is_some_and(|i| i.kind != "group")
                {
                    choices.extend(
                        self.store
                            .config
                            .items
                            .iter()
                            .filter(|i| i.kind == "group")
                            .map(|i| (format!("移入 {}", i.name), Some(i.id.clone()))),
                    );
                }
                let selected = unsafe {
                    let menu = CreatePopupMenu();
                    for (n, (label, _)) in choices.iter().enumerate() {
                        AppendMenuW(menu, MF_STRING, n + 1, wide(label).as_ptr());
                    }
                    let mut p = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    let n = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        p.x,
                        p.y,
                        0,
                        source,
                        ptr::null(),
                    );
                    DestroyMenu(menu);
                    n
                };
                if selected > 0 {
                    self.action(
                        Action::Move(id, choices[selected as usize - 1].1.clone()),
                        source,
                    )?;
                }
            }
            Action::Add(parent) => {
                self.close_group();
                if let Some(item) = editor::edit(self.owner(), &Item::default()) {
                    self.insert(item, parent.as_deref())?;
                }
            }
            Action::NewGroup => {
                self.close_group();
                let i = Item {
                    kind: "group".into(),
                    name: "新分类".into(),
                    glyph: "folder".into(),
                    children: Some(Vec::new()),
                    ..Item::default()
                };
                if let Some(i) = editor::edit(self.owner(), &i) {
                    self.insert(i, None)?;
                }
            }
            Action::Edit(id) => {
                self.close_group();
                if let Some(i) = self.store.config.find(&id).cloned() {
                    if let Some(mut edited) = editor::edit(self.owner(), &i) {
                        if edited.kind == "group"
                            && self
                                .store
                                .config
                                .items
                                .iter()
                                .any(|g| g.children.iter().flatten().any(|c| c.id == id))
                        {
                            return Err("分类内部不支持再嵌套分类".into());
                        }
                        if i.kind == "group"
                            && edited.kind != "group"
                            && i.children.as_ref().is_some_and(|c| !c.is_empty())
                        {
                            return Err("请先移出分类中的应用，再更改分类类型".into());
                        }
                        edited.id = id.clone();
                        replace_item(&mut self.store.config.items, &id, edited);
                        self.reload_icons();
                        self.changed(true);
                    }
                }
            }
            Action::Remove(id) => {
                if let Some(i) = self.store.config.find(&id) {
                    if platform::confirm(self.owner(), &format!("从 Dock 移除“{}”？", i.name))
                    {
                        self.close_group();
                        self.store.config.remove(&id);
                        self.images.remove(&id);
                        self.changed(true);
                    }
                }
            }
            Action::Move(id, parent) => {
                self.close_group();
                let item = self.store.config.find(&id).cloned().ok_or("入口已不存在")?;
                if item.kind == "group" && parent.is_some() {
                    return Err("分类不能放入另一个分类".into());
                }
                let mut next = self.store.config.clone();
                next.remove(&id);
                insert_config(&mut next, item, parent.as_deref())?;
                self.store.config = next;
                self.changed(true);
            }
            Action::Reorder(id, delta) => {
                for items in std::iter::once(&mut self.store.config.items) {
                    reorder(items, &id, delta);
                }
                for g in &mut self.store.config.items {
                    if let Some(c) = &mut g.children {
                        reorder(c, &id, delta);
                    }
                }
                self.changed(true);
            }
            Action::ImportConfig => {
                if let Some(path) = platform::pick_file(self.owner(), false, false) {
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    if bytes.len() > 20 * 1024 * 1024 {
                        return Err("配置超过 20 MB".into());
                    }
                    let raw: serde_json::Value =
                        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    if raw["version"] != 1
                        || !raw["items"].is_array()
                        || !raw["settings"].is_object()
                    {
                        return Err("配置格式不正确".into());
                    }
                    let mut config: Config =
                        serde_json::from_value(raw).map_err(|e| e.to_string())?;
                    config.settings.launch_on_startup =
                        self.store.config.settings.launch_on_startup;
                    config.settings.hide_desktop_icons =
                        self.store.config.settings.hide_desktop_icons;
                    config.settings.taskbar_style =
                        self.store.config.settings.taskbar_style.clone();
                    config.settings.screen_corners = self.store.config.settings.screen_corners;
                    config.normalize();
                    self.store.backup("before-import")?;
                    self.close_group();
                    self.store.config = config;
                    self.network_gate
                        .set_blocked(self.store.config.settings.block_network);
                    self.reload_background();
                    self.reload_icons();
                    self.integrations()?;
                    self.changed(true);
                }
            }
            Action::ExportConfig => {
                if let Some(path) = platform::pick_file(self.owner(), true, false) {
                    std::fs::write(
                        path,
                        serde_json::to_vec_pretty(&self.store.config).map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| e.to_string())?;
                    self.status = "配置已导出".into();
                    self.draw_panel();
                }
            }
            Action::BitDock => {
                let path = migration::locate()
                    .or_else(|| platform::pick_file(self.owner(), false, true).map(PathBuf::from));
                if let Some(path) = path {
                    let draft = migration::load(path)?;
                    let message=format!("来源：{}\n读取到 {} 个主栏入口。\n{}\n\n选择“是”追加导入；“否”取消。导入前自动备份。",draft.source.display(),draft.items.len(),draft.warnings.join("\n"));
                    if platform::confirm(self.owner(), &message) {
                        migration::apply(&mut self.store, draft, false)?;
                        self.close_group();
                        self.reload_icons();
                        self.changed(true);
                    }
                }
            }
            Action::Refresh => {
                self.close_group();
                self.reload_icons();
                self.reflow()?;
                self.draw_panel();
            }
            Action::Restore => {
                let s = &mut self.store.config.settings;
                s.screen_corners = false;
                s.taskbar_style = "system".into();
                s.hide_desktop_icons = false;
                if !self.isolated {
                    self.desktop.restore();
                }
                self.integrations()?;
                self.changed(false);
            }
            Action::PickIcon(id) => {
                if let Some(path) = platform::pick_file(self.owner(), false, false) {
                    let icon = platform::image_data(&path)?;
                    let mut item = self.store.config.find(&id).cloned().ok_or("入口已移除")?;
                    item.icon = Some(icon);
                    item.icon_source = "custom".into();
                    replace_item(&mut self.store.config.items, &id, item);
                    self.reload_icons();
                    self.changed(false);
                }
            }
        }
        Ok(())
    }
    fn insert(&mut self, item: Item, parent: Option<&str>) -> Result<(), String> {
        insert_config(&mut self.store.config, item, parent)?;
        self.reload_icons();
        self.changed(true);
        Ok(())
    }
    fn scan_drives(&mut self) {
        self.store
            .config
            .items
            .retain(|i| !i.id.starts_with("usb-"));
        if self.store.config.settings.detect_usb {
            let available = 60usize
                .saturating_sub(self.store.config.items.len())
                .min(120usize.saturating_sub(self.store.config.count()));
            self.store
                .config
                .items
                .extend(platform::drives().into_iter().take(available));
        }
        self.reload_icons();
    }
    fn hit(&self, w: HWND, x: i32, y: i32) -> Option<Hit> {
        let s = if w == self.dock.w {
            Some(&self.dock)
        } else {
            self.panel
                .as_ref()
                .filter(|s| s.w == w)
                .or_else(|| self.group.as_ref().filter(|s| s.w == w))
                .or_else(|| self.context_popup.as_ref().filter(|s| s.w == w))
                .or_else(|| self.update_popup.as_ref().filter(|s| s.w == w))
                .or_else(|| {
                    self.volume
                        .as_ref()
                        .map(|v| &v.surface)
                        .filter(|s| s.w == w)
                })
        }?;
        let p = (x as f32 / s.canvas.scale, y as f32 / s.canvas.scale);
        s.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(p.0, p.1))
            .cloned()
    }
    fn slider(&mut self, w: HWND, hit: &Hit, x: i32, y: i32) -> Result<(), String> {
        if let (Some((min, max)), Action::Number(key, _)) = (hit.track, &hit.action) {
            let scale = if let Some(p) = &self.panel {
                if p.w == w {
                    p.canvas.scale
                } else {
                    self.dock.canvas.scale
                }
            } else {
                self.dock.canvas.scale
            };
            let fraction = if *key == "volume" {
                let scale = self
                    .volume
                    .as_ref()
                    .map_or(scale, |v| v.surface.canvas.scale);
                (1. - (y as f32 / scale - hit.rect.y) / hit.rect.h).clamp(0., 1.)
            } else {
                ((x as f32 / scale - hit.rect.x) / hit.rect.w).clamp(0., 1.)
            };
            self.action(
                Action::Number(
                    key,
                    if matches!(*key, "dockBorderWidth" | "waveRange") {
                        ((min + (max - min) * fraction) * 10.).round() / 10.
                    } else {
                        (min + (max - min) * fraction).round()
                    },
                ),
                w,
            )?;
        }
        Ok(())
    }
    fn context(&mut self, w: HWND, p: POINT) -> Result<(), String> {
        self.state.context = true;
        self.update_zorder();
        let r = platform::rect(w);
        let hit = self.hit(w, p.x - r.left, p.y - r.top);
        let id = hit.and_then(|h| {
            if let Action::Launch(id) = h.action {
                Some(id)
            } else {
                None
            }
        });
        let mut actions = vec![
            ("控制中心".into(), Action::Page(0)),
            ("添加应用…".into(), Action::Add(self.state.group.clone())),
            ("新建分类…".into(), Action::NewGroup),
            ("音量调节".into(), Action::Volume),
        ];
        if let Some(id) = id {
            actions.push(("编辑入口…".into(), Action::Edit(id.clone())));
            actions.push(("自定义图标…".into(), Action::PickIcon(id.clone())));
            actions.push(("前移".into(), Action::Reorder(id.clone(), -1)));
            actions.push(("后移".into(), Action::Reorder(id.clone(), 1)));
            actions.push(("移到主栏".into(), Action::Move(id.clone(), None)));
            actions.push(("移动到分类…".into(), Action::MoveMenu(id.clone())));
            actions.push(("移除入口".into(), Action::Remove(id)));
        }
        actions.push(("刷新 Dock".into(), Action::Refresh));
        actions.push(("任务管理器".into(), Action::Launch("__taskmgr".into())));
        actions.push(("退出 dock_box".into(), Action::Quit));
        if self.context_popup.is_some() {
            self.close_context();
        }
        let scale = self.dock.canvas.scale;
        let width = (252. * scale) as i32;
        let m = monitor(&self.store.config);
        let height = (((actions.len() as f32 * 34. + 68.) * scale) as i32)
            .min(m.rcWork.bottom - m.rcWork.top);
        let x =
            p.x.clamp(m.rcWork.left, (m.rcWork.right - width).max(m.rcWork.left));
        let y =
            p.y.clamp(m.rcWork.top, (m.rcWork.bottom - height).max(m.rcWork.top));
        let title = "Dock 快捷操作";
        let mut popup = surface(6, title, x, y, width, height, scale)?;
        popup.hits = ui::context_menu(&mut popup.canvas, title, &actions, None);
        popup.canvas.present(popup.w, true);
        unsafe {
            SetWindowPos(
                popup.w,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        self.context_actions = actions;
        self.context_title = title.into();
        self.context_hover = None;
        self.context_popup = Some(popup);
        self.state.context = true;
        POPUP_OPEN.store(true, Ordering::Relaxed);
        Ok(())
    }
    fn close_context(&mut self) {
        self.context_popup = None;
        self.state.context = false;
        self.context_hover = None;
        POPUP_OPEN.store(
            self.group.is_some() || self.volume.is_some() || self.update_popup.is_some(),
            Ordering::Relaxed,
        );
        self.update_zorder();
        self.arm_hide();
    }
    fn event(&mut self, e: Event) -> Result<(), String> {
        match e.m {
            M_PANEL_FRAME => self.tick_panel(),
            M_MOVE => self.events[0] += 1,
            WM_SETTINGCHANGE => self.events[1] += 1,
            WM_DPICHANGED => self.events[2] += 1,
            WM_MOUSEMOVE => self.events[3] += 1,
            _ => {}
        }
        match e.m {
            M_MOVE => {
                MOVE_PENDING.store(false, Ordering::Relaxed);
                self.global_move(POINT {
                    x: MX.load(Ordering::Relaxed),
                    y: MY.load(Ordering::Relaxed),
                });
            }
            M_PRESS => {
                let (x, y) = xy(e.b);
                self.outside_press(POINT { x, y }, e.a as u32);
            }
            M_ESCAPE => {
                self.close_context();
                if self.update_popup.is_some() {
                    self.action(Action::UpdateLater, e.w)?;
                }
                self.close_group();
                self.close_volume();
            }
            M_FOREGROUND => {
                let foreground = e.a as HWND;
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(foreground, &mut pid);
                }
                if pid != unsafe { GetCurrentProcessId() } {
                    self.desktop_revealed = false;
                    self.state.hovering = false;
                    self.pointer_target = None;
                    self.pointer = None;
                    self.hover_amount = 0.;
                    self.close_group();
                    self.close_volume();
                    self.lower();
                    self.promoted = false;
                    self.update_zorder();
                    self.draw_dock();
                }
                self.sync_fullscreen();
            }
            M_SHOW | WM_HOTKEY => self.show_panel()?,
            M_NETWORK => self.finish_network()?,
            M_LAUNCH => {
                while let Ok(result) = self.rx.try_recv() {
                    self.launches = self.launches.saturating_sub(1);
                    result?;
                }
            }
            M_TRAY => {
                if e.b as u32 == WM_LBUTTONDBLCLK {
                    self.show_panel()?;
                } else if e.b as u32 == WM_RBUTTONUP {
                    let mut p = POINT { x: 0, y: 0 };
                    unsafe {
                        GetCursorPos(&mut p);
                    }
                    self.context(self.dock.w, p)?;
                }
            }
            WM_CLOSE => {
                self.action(Action::Close, e.w)?;
            }
            WM_KEYDOWN => {
                if e.a == VK_ESCAPE as usize {
                    self.close_group();
                    self.close_volume();
                }
            }
            WM_LBUTTONDOWN => {
                if self.panel.as_ref().is_some_and(|p| p.w == e.w) {
                    self.panel_scroll_motion = None;
                    self.schedule_panel_animation();
                }
                let (x, y) = xy(e.b);
                if let Some(hit) = self.hit(e.w, x, y) {
                    if let Action::Row(id) = &hit.action {
                        let scale = self.panel.as_ref().map_or(1., |p| p.canvas.scale);
                        self.row_drag = Some(RowDrag {
                            id: id.clone(),
                            start: (x as f32 / scale, y as f32 / scale),
                            active: false,
                            target: None,
                        });
                        unsafe {
                            SetCapture(e.w);
                        }
                    } else if hit.track.is_some() {
                        unsafe {
                            SetCapture(e.w);
                        }
                        self.slider(e.w, &hit, x, y)?;
                        self.drag = Some((e.w, hit));
                    } else {
                        self.action(hit.action, e.w)?;
                    }
                } else if self.group.as_ref().is_some_and(|g| g.w == e.w) {
                    self.close_group();
                }
            }
            WM_LBUTTONUP => {
                if let Some(drag) = self.row_drag.take() {
                    unsafe {
                        ReleaseCapture();
                    }
                    if drag.active {
                        if let Some((target, after, into)) = drag.target {
                            relocate(&mut self.store.config, &drag.id, &target, after, into)?;
                            self.changed(true);
                        } else {
                            self.draw_panel();
                        }
                    } else {
                        self.action(Action::Row(drag.id), e.w)?;
                    }
                }
                if self.drag.take().is_some() {
                    unsafe {
                        ReleaseCapture();
                    }
                    self.save();
                }
            }
            WM_MOUSEMOVE => {
                if let Some(p) = &mut self.context_popup {
                    if p.w == e.w {
                        let (x, y) = xy(e.b);
                        let point = (x as f32 / p.canvas.scale, y as f32 / p.canvas.scale);
                        let hover = p
                            .hits
                            .iter()
                            .position(|h| h.rect.contains(point.0, point.1));
                        if hover != self.context_hover {
                            self.context_hover = hover;
                            p.hits = ui::context_menu(
                                &mut p.canvas,
                                &self.context_title,
                                &self.context_actions,
                                hover,
                            );
                            p.canvas.present(p.w, true);
                        }
                    }
                }
                let (x, y) = xy(e.b);
                if let Some(g) = &self.group {
                    if g.w == e.w {
                        let p = (x as f32 / g.canvas.scale, y as f32 / g.canvas.scale);
                        let old = self
                            .group_hover
                            .and_then(|p| g.hits.iter().position(|h| h.rect.contains(p.0, p.1)));
                        let new = g.hits.iter().position(|h| h.rect.contains(p.0, p.1));
                        if old != new {
                            self.group_hover = Some(p);
                            self.draw_group();
                        }
                    }
                }
                if let Some(mut drag) = self.row_drag.take() {
                    if let Some(p) = &self.panel {
                        let (x, y) = (x as f32 / p.canvas.scale, y as f32 / p.canvas.scale);
                        drag.active |= (x - drag.start.0).abs() + (y - drag.start.1).abs() > 6.;
                        if drag.active {
                            drag.target = p.hits.iter().find_map(|h| {
                                if let Action::Row(id) = &h.action {
                                    if id != &drag.id && h.rect.contains(x, y) {
                                        let fraction = (y - h.rect.y) / h.rect.h;
                                        let into = self
                                            .store
                                            .config
                                            .find(id)
                                            .is_some_and(|i| i.kind == "group")
                                            && self
                                                .store
                                                .config
                                                .find(&drag.id)
                                                .is_some_and(|i| i.kind != "group")
                                            && (0.25..0.75).contains(&fraction)
                                            && x > h.rect.x + 45.;
                                        return Some((id.clone(), fraction > 0.5, into));
                                    }
                                }
                                None
                            });
                            let edge = p.canvas.h as f32 / p.canvas.scale - 90.;
                            if y < 285. {
                                self.panel_scroll = (self.panel_scroll - 12.).max(0.);
                            } else if y > edge {
                                self.panel_scroll = (self.panel_scroll + 12.)
                                    .min(ui::panel_scroll_max(&self.store.config, 3));
                            }
                        }
                    }
                    self.row_drag = Some(drag);
                    self.draw_panel();
                }
                if let Some((w, h)) = self.drag.clone() {
                    if w == e.w {
                        self.slider(w, &h, x, y)?;
                    }
                }
            }
            WM_RBUTTONUP => {
                let (x, y) = xy(e.b);
                let r = platform::rect(e.w);
                self.context(
                    e.w,
                    POINT {
                        x: r.left + x,
                        y: r.top + y,
                    },
                )?;
            }
            WM_MOUSEWHEEL => {
                if self.update_popup.as_ref().is_some_and(|p| p.w == e.w) {
                    let p = self.update_popup.as_mut().unwrap();
                    let body = &self.latest_release.as_ref().unwrap().body;
                    let (_, height) =
                        p.canvas
                            .measure_text(body, 13., p.canvas.w as f32 / p.canvas.scale - 100.);
                    let maximum = (height - (p.canvas.h as f32 / p.canvas.scale - 250.)).max(0.);
                    self.update_scroll = (self.update_scroll
                        - ((e.a >> 16) as u16 as i16) as f32 / 120. * 48.)
                        .clamp(0., maximum);
                    self.draw_update();
                    return Ok(());
                }
                let delta = ((e.a >> 16) as u16 as i16) as f32 / 120. * 48.;
                if self.volume.as_ref().is_some_and(|v| v.surface.w == e.w) {
                    let level = self.volume.as_ref().unwrap().level + delta / 48. * 2.;
                    self.action(Action::Number("volume", level), e.w)?;
                }
                if let Some(g) = &self.group {
                    if g.w == e.w {
                        let item = self
                            .state
                            .group
                            .as_ref()
                            .and_then(|id| self.store.config.find(id));
                        let n = item.and_then(|i| i.children.as_ref()).map_or(0, Vec::len);
                        let s = &self.store.config.settings;
                        let row = if s.group_layout == "grid" {
                            s.group_icon_size + s.group_font_size + s.group_gap + 24.
                        } else {
                            ui::group_row(s)
                        };
                        let content = if s.group_layout == "grid" {
                            n.div_ceil(s.grid_columns as usize) as f32 * row
                        } else {
                            n as f32 * row
                        };
                        let max = (content + 66. - g.canvas.h as f32 / g.canvas.scale).max(0.);
                        self.group_scroll = (self.group_scroll - delta).clamp(0., max);
                        self.draw_group();
                    }
                }
                if self.panel.as_ref().is_some_and(|p| p.w == e.w) {
                    let max = ui::panel_scroll_max(&self.store.config, self.page);
                    let previous = self
                        .panel_scroll_motion
                        .as_ref()
                        .map_or(self.panel_scroll, |m| m.target);
                    let target = (previous - delta).clamp(0., max);
                    if (target - self.panel_scroll).abs() > 0.01 {
                        if self.store.config.settings.reduce_motion || self.row_drag.is_some() {
                            self.panel_scroll = target;
                            self.panel_scroll_motion = None;
                            self.draw_panel_frame();
                        } else {
                            self.panel_scroll_motion =
                                Some(panel::Scroll::new(self.panel_scroll, target));
                        }
                        self.schedule_panel_animation();
                    }
                }
            }
            WM_TIMER => match e.a {
                BACKGROUND_TIMER => {
                    unsafe {
                        KillTimer(self.dock.w, BACKGROUND_TIMER);
                    }
                    self.reload_background();
                    self.draw_panel();
                }
                NETWORK_TIMER => {
                    unsafe {
                        SetTimer(self.dock.w, NETWORK_TIMER, 60000, None);
                    }
                    self.network_tick();
                }
                HIDE_TIMER => {
                    unsafe {
                        KillTimer(self.dock.w, HIDE_TIMER);
                    }
                    if !self.state.hovering
                        && self.group.is_none()
                        && self.volume.is_none()
                        && !self.state.context
                        && self.store.config.settings.auto_hide
                    {
                        self.state.hidden = true;
                        self.pointer = None;
                        self.draw_dock();
                        self.update_zorder();
                    }
                }
                SAVE_TIMER => {
                    unsafe {
                        KillTimer(self.dock.w, SAVE_TIMER);
                    }
                    self.save();
                }
                SMOKE_TIMER => self.smoke_step()?,
                ANIMATION_TIMER => {
                    self.startup_frame = (self.startup_frame + 1).min(12);
                    self.draw_dock();
                    if self.startup_frame == 12 {
                        unsafe {
                            KillTimer(self.dock.w, ANIMATION_TIMER);
                        }
                    }
                }
                WAVE_TIMER => {
                    let goal = if self.pointer_target.is_some() {
                        1.
                    } else {
                        0.
                    };
                    let speed = 0.42 - self.store.config.settings.wave_smoothing * 0.25;
                    self.hover_amount += (goal - self.hover_amount) * speed;
                    let mut distance = 0.;
                    if let Some(target) = self.pointer_target {
                        let p = self.pointer.get_or_insert(target);
                        p.0 += (target.0 - p.0) * speed;
                        p.1 += (target.1 - p.1) * speed;
                        distance = (target.0 - p.0).abs() + (target.1 - p.1).abs();
                    }
                    if (goal - self.hover_amount).abs() < 0.002 && distance < 0.15 {
                        self.hover_amount = goal;
                        self.pointer = self.pointer_target;
                        self.wave_running = false;
                        unsafe {
                            KillTimer(self.dock.w, WAVE_TIMER);
                        }
                    }
                    self.draw_dock();
                }
                GROUP_TIMER => {
                    self.group_progress = self.group_started.map_or(1., |t| {
                        (t.elapsed().as_secs_f32() * 1000.
                            / self.store.config.settings.group_duration)
                            .min(1.)
                    });
                    self.draw_group();
                    if self.group_progress >= 1. {
                        self.group_started = None;
                        unsafe {
                            KillTimer(self.dock.w, GROUP_TIMER);
                        }
                    }
                }
                PAGE_TIMER => self.tick_panel(),
                CLICK_TIMER => {
                    if self.clicked.as_ref().is_none_or(|(_, t)| {
                        t.elapsed().as_secs_f32() * 1000.
                            >= self.store.config.settings.click_duration
                    }) {
                        self.clicked = None;
                        unsafe {
                            KillTimer(self.dock.w, CLICK_TIMER);
                        }
                    }
                    self.draw_dock();
                }
                VOLUME_TIMER => {
                    let mut changed = false;
                    if let Some(v) = &mut self.volume {
                        if let Some(endpoint) = &v.endpoint {
                            match endpoint.read() {
                                Ok((level, muted)) => {
                                    changed = (level - v.level).abs() > 0.2 || muted != v.muted;
                                    v.level = level;
                                    v.muted = muted;
                                }
                                Err(e) => {
                                    self.status = e;
                                    v.endpoint = None;
                                    changed = true;
                                }
                            }
                        }
                    }
                    if changed {
                        self.draw_volume();
                    }
                }
                DESKTOP_TIMER => {
                    unsafe {
                        KillTimer(self.dock.w, DESKTOP_TIMER);
                    }
                    if self
                        .desktop_press
                        .take()
                        .is_some_and(Desktop::blank_desktop)
                    {
                        self.desktop_revealed = true;
                        self.state.hidden = false;
                        self.update_zorder();
                        self.draw_dock();
                    }
                }
                _ => {}
            },
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                self.close_group();
                self.close_volume();
                if e.m == WM_DPICHANGED && self.panel.as_ref().is_some_and(|p| p.w == e.w) {
                    self.close_panel();
                    self.show_panel()?;
                }
                self.reflow()?;
                self.update_corners()?;
            }
            WM_SETTINGCHANGE => {
                if !self.isolated {
                    self.desktop.apply(&self.store.config.settings);
                }
                self.reflow()?;
            }
            WM_DEVICECHANGE => {
                if self.store.config.settings.detect_usb {
                    self.scan_drives();
                    self.changed(true);
                }
            }
            WM_DROPFILES => {
                let drop = e.a as HDROP;
                let count = unsafe { DragQueryFileW(drop, u32::MAX, ptr::null_mut(), 0) };
                let parent = self.state.group.clone();
                let mut paths = Vec::new();
                for i in 0..count {
                    let mut path = vec![0u16; 32768];
                    let n =
                        unsafe { DragQueryFileW(drop, i, path.as_mut_ptr(), path.len() as u32) };
                    if n > 0 {
                        paths.push(String::from_utf16_lossy(&path[..n as usize]));
                    }
                }
                unsafe {
                    DragFinish(drop);
                }
                for p in paths {
                    self.insert(item_for_path(&p), parent.as_deref())?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn message_loop(&mut self) -> Result<(), String> {
        unsafe {
            let mut msg: MSG = mem::zeroed();
            loop {
                let n = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
                if n == 0 {
                    break;
                }
                if n < 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                loop {
                    let event = EVENTS.with(|q| q.borrow_mut().pop_front());
                    let Some(e) = event else { break };
                    let automated = self.smoke.is_some();
                    if let Err(error) = self.event(e) {
                        if automated {
                            return Err(error);
                        }
                        self.error(error);
                    }
                }
            }
        }
        Ok(())
    }
    fn smoke_step(&mut self) -> Result<(), String> {
        let Some(mut smoke) = self.smoke.take() else {
            return Ok(());
        };
        let step = smoke.step;
        if step % 20 == 0 || step >= 160 {
            smoke
                .gdi
                .push((step, unsafe { GetGuiResources(GetCurrentProcess(), 0) }));
        }
        smoke.step += 1;
        if step == 0 {
            std::fs::create_dir_all(&smoke.out).map_err(|e| e.to_string())?;
            self.show_panel()?;
            self.panel
                .as_ref()
                .unwrap()
                .canvas
                .save_png(&smoke.out.join("overview.png"))?;
            self.page = 3;
            self.draw_panel();
            let panel = self.panel.as_ref().unwrap();
            let hwnd = panel.w;
            let scale = panel.canvas.scale;
            let row = |id: &str| {
                panel
                    .hits
                    .iter()
                    .find(|h| matches!(&h.action,Action::Row(row) if row==id))
                    .map(|h| h.rect)
                    .ok_or("管理行缺失")
            };
            let from = row("browser")?;
            let to = row("files")?;
            let point = |r: model::Rect, y: f32| {
                pack(POINT {
                    x: ((r.x + 8.) * scale) as i32,
                    y: ((r.y + y) * scale) as i32,
                })
            };
            self.event(Event {
                w: hwnd,
                m: WM_LBUTTONDOWN,
                a: 0,
                b: point(from, 20.),
            })?;
            self.event(Event {
                w: hwnd,
                m: WM_MOUSEMOVE,
                a: 1, // MK_LBUTTON
                b: point(to, 2.),
            })?;
            self.event(Event {
                w: hwnd,
                m: WM_LBUTTONUP,
                a: 0,
                b: point(to, 2.),
            })?;
            if self.store.config.items[0].id != "browser" {
                return Err("原生拖动事件没有调整顺序".into());
            }
            self.action(Action::Collapse("workspace".into()), hwnd)?;
            if !self.store.config.find("workspace").unwrap().collapsed {
                return Err("分类点击折叠失败".into());
            }
            self.action(Action::Collapse("workspace".into()), hwnd)?;
            relocate(&mut self.store.config, "files", "browser", false, false)?;
            smoke
                .checks
                .push("原生按下/移动/释放拖动排序与分类折叠通过".into());
            self.page = 0;
            self.panel_scroll = 0.;
            self.close_panel();
            editor::regression(self.dock.w)?;
            self.toggle_group("workspace")?;
            self.close_group();
            smoke.handles = unsafe { GetGuiResources(GetCurrentProcess(), 0) };
        } else if step <= 160 {
            match (step - 1) % 4 {
                0 => self.post_group_click("workspace")?,
                1 => {
                    if self.group.is_none() {
                        return Err("分类窗口消息展开失败".into());
                    }
                    let d = platform::rect(self.dock.w);
                    self.global_move(POINT {
                        x: d.left,
                        y: d.top - 20,
                    });
                    if self.group.is_none() {
                        return Err("离开错误关闭分类".into());
                    }
                    unsafe {
                        PostMessageW(
                            self.dock.w,
                            M_PRESS,
                            WM_LBUTTONDOWN as usize,
                            pack(POINT {
                                x: d.left + 2,
                                y: d.top - 100,
                            }),
                        );
                    }
                }
                2 => {
                    if self.group.is_some()
                        || self.promoted
                        || unsafe { GetWindowLongPtrW(self.dock.w, GWL_EXSTYLE) } as u32
                            & WS_EX_TOPMOST
                            != 0
                    {
                        return Err("空白点击未关闭分类或置顶残留".into());
                    }
                    self.post_group_click("workspace")?;
                    unsafe {
                        PostMessageW(self.dock.w, M_ESCAPE, 0, 0);
                    }
                }
                _ => {
                    if self.group.is_some() || self.promoted {
                        return Err("Esc未收起分类".into());
                    }
                }
            }
        } else if step == 161 {
            smoke
                .checks
                .push("80 次分类展开、关闭、离开与空白点击通过".into());
            self.toggle_group("workspace")?;
            self.group
                .as_ref()
                .unwrap()
                .canvas
                .save_png(&smoke.out.join("group.png"))?;
            self.close_group();
            self.store.config.settings.screen_corners = true;
            self.update_corners()?;
            if self.corners.is_empty() {
                return Err("圆角窗口未创建".into());
            }
            for c in &self.corners {
                let ex = unsafe { GetWindowLongPtrW(c.w, GWL_EXSTYLE) } as u32;
                if ex & WS_EX_TRANSPARENT == 0 {
                    return Err("圆角遮罩未穿透".into());
                }
            }
            self.corners.clear();
            self.store.config.settings.screen_corners = false;
            smoke.checks.push("圆角窗口创建与输入穿透标志通过".into());
            self.toggle_group("workspace")?;
            self.group_started = Some(Instant::now());
            self.group_progress = 0.;
            self.draw_group();
            self.group
                .as_ref()
                .unwrap()
                .canvas
                .save_png(&smoke.out.join("group-animation-start.png"))?;
            self.page = 1;
            self.show_panel()?;
            self.page_started = Some(Instant::now());
            self.panel_scroll_motion = Some(panel::Scroll::new(0., 48.));
            self.schedule_panel_animation();
            self.clicked = Some(("files".into(), Instant::now()));
            self.draw_panel();
            self.panel
                .as_ref()
                .unwrap()
                .canvas
                .save_png(&smoke.out.join("page-animation-start.png"))?;
            let r = self.layout.icons[2].1;
            self.pointer = Some((r.x + r.w / 2., r.y + r.h / 2.));
            self.pointer_target = self.pointer;
            self.hover_amount = 0.;
            self.wave_running = true;
            unsafe {
                SetTimer(self.dock.w, GROUP_TIMER, 16, None);
                SetTimer(self.dock.w, WAVE_TIMER, 16, None);
                SetTimer(self.dock.w, CLICK_TIMER, 16, None);
            }
        } else if step == 162
            && (self.group_started.is_some()
                || self.page_started.is_some()
                || self.panel_scroll_motion.is_some()
                || self.wave_running
                || self.clicked.is_some())
        {
            if smoke.start.elapsed().as_secs() > 20 {
                return Err("交互动画定时器未结束".into());
            }
            smoke.step = 162;
        } else if step == 162 && !smoke.motion_returned {
            self.dock
                .canvas
                .save_png(&smoke.out.join("dock-wave-expanded.png"))?;
            self.pointer_target = None;
            self.wave_running = true;
            smoke.motion_returned = true;
            unsafe {
                SetTimer(self.dock.w, WAVE_TIMER, 16, None);
            }
            smoke.step = 162;
        } else if step == 162 {
            if (self.panel_scroll - 48.).abs() > 0.01 || self.panel_clock.is_some() {
                return Err("面板滚动未准确结束或临时计时精度未释放".into());
            }
            if self.pointer.is_some() || self.hover_amount != 0. {
                return Err("鼠标离开后波浪未回到静态".into());
            }
            self.group
                .as_ref()
                .unwrap()
                .canvas
                .save_png(&smoke.out.join("group-animation-complete.png"))?;
            self.panel
                .as_ref()
                .unwrap()
                .canvas
                .save_png(&smoke.out.join("page-animation-complete.png"))?;
            self.close_group();
            self.close_panel();
            if self.panel_cache.is_some()
                || self.panel_scroll_motion.is_some()
                || self.panel_clock.is_some()
            {
                return Err("关闭控制中心后临时绘制资源未释放".into());
            }
            self.page = 0;
            smoke
                .checks
                .push("波浪进入/归位、分类弹开、页面过渡的真实定时器结束检查通过".into());
            smoke.checks.push(
                "2.2.2：缓存切页与平滑滚动准确结束，临时计时精度、面板缓存关闭释放通过".into(),
            );
            let out = smoke.out.join("launch-probe.json");
            let cwd = smoke.out.canonicalize().map_err(|e| e.to_string())?;
            let item = Item {
                id: "smoke-launch".into(),
                name: "启动回归".into(),
                target: std::env::current_exe()
                    .map_err(|e| e.to_string())?
                    .to_string_lossy()
                    .into(),
                arguments: Some(format!(
                    "--launch-probe \"{}\" \"中文 参数\"",
                    out.canonicalize()
                        .unwrap_or_else(|_| cwd.join("launch-probe.json"))
                        .display()
                )),
                working_directory: Some(cwd.to_string_lossy().into()),
                ..Item::default()
            };
            self.store.config.items.push(item);
            self.launch("smoke-launch")?;
        } else if step == 163 {
            if !smoke.out.join("launch-probe.json").exists() {
                smoke.step = 163;
                if smoke.start.elapsed().as_secs() > 20 {
                    return Err("真实 Shell 启动超时".into());
                }
            } else {
                let data: serde_json::Value = serde_json::from_slice(
                    &std::fs::read(smoke.out.join("launch-probe.json")).unwrap(),
                )
                .map_err(|e| e.to_string())?;
                if data["arguments"][0] != "中文 参数" {
                    return Err("Shell 中文参数不匹配".into());
                }
                let actual = PathBuf::from(data["cwd"].as_str().ok_or("启动工作目录缺失")?);
                if actual.canonicalize().map_err(|e| e.to_string())?
                    != smoke.out.canonicalize().map_err(|e| e.to_string())?
                {
                    return Err("Shell工作目录不匹配".into());
                }
                smoke.checks.push("真实 Shell 启动与中文参数通过".into());
                self.store.config.remove("smoke-launch");
                self.reload_icons();
                self.draw_dock();
                self.close_panel();
                self.close_group();
            }
        } else if step == 164 {
            let shortcut = smoke.out.join("probe.lnk");
            if shortcut.is_file() {
                let item = Item {
                    id: "smoke-link".into(),
                    target: shortcut.to_string_lossy().into(),
                    arguments: Some("must-not-override-shortcut".into()),
                    working_directory: Some("invalid-directory-must-not-override-shortcut".into()),
                    ..Item::default()
                };
                self.store.config.items.push(item);
                self.launch("smoke-link")?;
            }
        } else if step == 165 {
            if smoke.out.join("probe.lnk").is_file() {
                let path = smoke.out.join("link-probe.json");
                if !path.is_file() {
                    smoke.step = 165;
                    if smoke.start.elapsed().as_secs() > 20 {
                        return Err("快捷方式启动超时".into());
                    }
                } else {
                    let data: serde_json::Value =
                        serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
                            .map_err(|e| e.to_string())?;
                    if data["arguments"][0] != "快捷方式 参数"
                        || PathBuf::from(data["cwd"].as_str().ok_or("快捷方式工作目录缺失")?)
                            .canonicalize()
                            .map_err(|e| e.to_string())?
                            != smoke.out.canonicalize().map_err(|e| e.to_string())?
                    {
                        return Err("快捷方式参数或工作目录未被保留".into());
                    }
                    self.store.config.remove("smoke-link");
                    smoke.checks.push("真实 .lnk 启动保留参数与工作目录".into());
                }
            }
        } else if step == 166 {
            editor::regression(self.dock.w)?;
            smoke
                .checks
                .push("原生入口编辑保存/取消与中文字段通过".into());
            self.store.config.settings.auto_hide = true;
            self.store.config.settings.hide_delay = 100.;
            self.state.hovering = false;
            self.close_group();
            self.arm_hide();
        } else if step == 170 {
            if !self.state.hidden {
                return Err("自动隐藏定时器未收起Dock".into());
            }
            let rect = platform::rect(self.dock.w);
            let r = self.layout.strip;
            let scale = self.dock.canvas.scale;
            // Establish an actually exposed trigger for this controlled test.
            // Covered triggers are tested separately below.
            unsafe {
                SetWindowPos(
                    self.dock.w,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            self.global_move(POINT {
                x: rect.left + ((r.x + r.w / 2.) * scale) as i32,
                y: rect.top + ((r.y + r.h / 2.) * scale) as i32,
            });
            if self.state.hidden || !self.promoted {
                return Err("隐藏触发条未唤起Dock".into());
            }
            self.store.config.settings.auto_hide = false;
            self.state.hidden = false;
            smoke.checks.push("自动隐藏与悬停唤起通过".into());
            self.components_regression(&smoke.out, &mut smoke.checks)?;
            self.reload_icons();
            self.draw_dock();
        } else if step == 171 {
            if self.clicked.is_some() {
                smoke.step = 171;
                self.smoke = Some(smoke);
                return Ok(());
            }
            if smoke.out.join("probe.lnk").is_file() {
                let probe = smoke.out.join("link-probe.json");
                if self.launches > 0 || !probe.is_file() {
                    smoke.step = 171;
                    if smoke.start.elapsed().as_secs() > 30 {
                        return Err("重复快捷方式启动超时".into());
                    }
                    self.smoke = Some(smoke);
                    return Ok(());
                }
                if smoke.repeated < 3 {
                    if smoke.repeated == 0 {
                        smoke.handles = unsafe { GetGuiResources(GetCurrentProcess(), 0) };
                    }
                    std::fs::remove_file(&probe).map_err(|e| e.to_string())?;
                    if self.store.config.find("smoke-repeat-link").is_none() {
                        self.store.config.items.push(Item {
                            id: "smoke-repeat-link".into(),
                            target: smoke.out.join("probe.lnk").to_string_lossy().into(),
                            ..Item::default()
                        });
                    }
                    self.launch("smoke-repeat-link")?;
                    smoke.repeated += 1;
                    smoke.step = 171;
                    self.smoke = Some(smoke);
                    return Ok(());
                }
                self.store.config.remove("smoke-repeat-link");
                smoke
                    .checks
                    .push("重复快捷方式启动后GDI资源稳定性检查".into());
            }
            if smoke.handles == 0 {
                smoke.handles = unsafe { GetGuiResources(GetCurrentProcess(), 0) };
                smoke.checks.push(format!(
                    "已加载配置：{} 个入口（隔离副本）",
                    self.store.config.count()
                ));
            }
            self.global_move(POINT {
                x: platform::rect(self.dock.w).left - 50,
                y: platform::rect(self.dock.w).top - 50,
            });
            self.close_group();
            self.events = [0; 4];
            smoke.cpu_start = process_cpu();
            smoke.start = Instant::now();
            smoke.baseline_renders = self.renders;
            smoke.paints = PAINTS.load(Ordering::Relaxed);
            unsafe {
                KillTimer(self.dock.w, SMOKE_TIMER);
                SetTimer(self.dock.w, SMOKE_TIMER, 5000, None);
            }
        } else if step == 172 {
            let elapsed = smoke.start.elapsed().as_secs_f64();
            let cpu = process_cpu().saturating_sub(smoke.cpu_start) as f64 / 10_000_000.;
            let mut memory: PROCESS_MEMORY_COUNTERS = unsafe { mem::zeroed() };
            unsafe {
                GetProcessMemoryInfo(
                    GetCurrentProcess(),
                    &mut memory,
                    mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                );
            }
            let topmost =
                unsafe { GetWindowLongPtrW(self.dock.w, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0;
            let redraws = self.renders - smoke.baseline_renders;
            let handles = unsafe { GetGuiResources(GetCurrentProcess(), 0) };
            let report = serde_json::json!({"checks":smoke.checks,"idleSeconds":elapsed,"cpuSeconds":cpu,"oneCoreCpuPercent":cpu/elapsed*100.,"workingSetBytes":memory.WorkingSetSize,"pagefileBytes":memory.PagefileUsage,"idleRedraws":redraws,"idlePaintMessages":PAINTS.load(Ordering::Relaxed)-smoke.paints,"dockTopmost":topmost,"gdiHandlesBefore":smoke.handles,"gdiHandlesAfter":handles,"input":"window messages; physical input forwarding suppressed for repeatable idle sampling; hooks remain installed","events":{"globalMove":self.events[0],"settingChange":self.events[1],"dpiChange":self.events[2],"nativeMove":self.events[3]},"processId":std::process::id(),"runtime":"Rust / Win32 / GDI+","windowCount":1+self.corners.len()+self.panel.is_some()as usize+self.group.is_some()as usize});
            let mut report = report;
            report["gdiTrace"] = serde_json::json!(smoke.gdi);
            report["panelAnimation"] = serde_json::json!({"renderAndPresentMs":smoke.panel_frame_ms,
                "frameIntervalsMs":smoke.panel_intervals_ms,
                "workload":"native timer-driven panel transition and scrolling; simultaneous dock/group animations"});
            std::fs::write(
                smoke.out.join("report.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            )
            .map_err(|e| e.to_string())?;
            if redraws != 0 || topmost || handles > smoke.handles + 8 {
                return Err("空闲重绘、置顶或GDI资源回归不通过，详见 report.json".into());
            }
            unsafe {
                PostQuitMessage(0);
            }
            return Ok(());
        }
        self.smoke = Some(smoke);
        Ok(())
    }
    fn new_features_regression(
        &mut self,
        out: &Path,
        checks: &mut Vec<String>,
    ) -> Result<(), String> {
        let original = self.store.config.settings.clone();
        let had_panel = self.panel.is_some();
        let previous_page = self.page;
        self.close_panel();
        let icon_path = out.join("cache-icon.png");
        let mut icon_canvas = Canvas::new(64, 64, 1.)?;
        icon_canvas.clear(0);
        icon_canvas.round(model::Rect::new(4., 4., 56., 56.), 14., 0xff4f9a8e);
        icon_canvas.save_png(&icon_path)?;
        drop(icon_canvas);
        let icon_data = platform::image_data(&icon_path.to_string_lossy())?;
        self.store.config.items.push(Item {
            id: "cache-regression".into(),
            name: "缓存回归".into(),
            kind: "group".into(),
            children: Some(
                (0..40)
                    .map(|n| Item {
                        id: format!("cache-child-{n}"),
                        icon: Some(icon_data.clone()),
                        icon_source: "custom".into(),
                        ..Item::default()
                    })
                    .collect(),
            ),
            ..Item::default()
        });
        self.reload_icons();
        if !self.images.contains_key("cache-child-0") || self.images.contains_key("cache-child-5") {
            return Err("分类图标未按预览需求加载".into());
        }
        self.toggle_group("cache-regression")?;
        if !self.images.contains_key("cache-child-39") {
            return Err("展开分类未加载所需图标".into());
        }
        self.close_group();
        if self.images.contains_key("cache-child-39") {
            return Err("关闭分类后图标缓存未释放".into());
        }
        self.page = 3;
        self.show_panel()?;
        if !self.images.contains_key("cache-child-39") {
            return Err("应用管理未恢复图标".into());
        }
        self.close_panel();
        if self.images.contains_key("cache-child-39") {
            return Err("关闭应用管理后图标缓存未释放".into());
        }
        self.store.config.remove("cache-regression");
        self.page = previous_page;
        self.reload_icons();
        self.show_panel()?;
        for index in 0..4 {
            self.store.config.settings.background_mode = "builtin".into();
            self.store.config.settings.background_index = index as f32;
            self.reload_background();
            let image = self.images.get("__background").ok_or("内置壁纸未加载")?;
            let dimensions = image.dimensions();
            if dimensions.0.max(dimensions.1) > 1024 {
                return Err("壁纸缓存未限尺寸".into());
            }
        }
        self.store.config.settings.background_mode = "custom".into();
        self.store.config.settings.background_path = "Z:\\missing\\background.png".into();
        self.reload_background();
        if !self.images.contains_key("__background") {
            return Err("背景损坏未回退内置壁纸".into());
        }
        self.store.config.settings.background_mode = "builtin".into();
        self.store.config.settings.background_opacity = 100.;
        self.store.config.settings.background_blur = 0.;
        self.reload_background();
        self.action(Action::Page(5), self.dock.w)?;
        self.panel_scroll = 620.;
        self.draw_panel();
        self.panel
            .as_ref()
            .unwrap()
            .canvas
            .save_png(&out.join("native-theme-settings.png"))?;
        self.action(Action::Number("backgroundBlur", 16.), self.dock.w)?;
        self.action(Action::Number("backgroundOpacity", 85.), self.dock.w)?;
        self.event(Event {
            w: self.dock.w,
            m: WM_TIMER,
            a: BACKGROUND_TIMER,
            b: 0,
        })?;
        let bg = self.images.get("__background").ok_or("模糊背景未生成")?;
        if bg.dimensions().0.max(bg.dimensions().1) > 640 {
            return Err("模糊背景未限制解码尺寸".into());
        }
        self.panel
            .as_ref()
            .unwrap()
            .canvas
            .save_png(&out.join("native-theme-blurred.png"))?;
        self.close_panel();
        if self.images.contains_key("__background") {
            return Err("关闭面板后壁纸仍常驻".into());
        }
        self.show_panel()?;
        if !self.images.contains_key("__background") {
            return Err("重新打开面板未恢复背景".into());
        }
        self.store.config.settings.background_blur = 0.;
        self.store.config.settings.background_opacity = 100.;
        self.reload_background();
        self.action(Action::Page(6), self.dock.w)?;
        self.panel
            .as_ref()
            .unwrap()
            .canvas
            .save_png(&out.join("native-about.png"))?;
        let d = platform::rect(self.dock.w);
        let point = POINT {
            x: d.left + 50,
            y: d.top + 50,
        };
        self.context(self.dock.w, point)?;
        self.context_popup
            .as_ref()
            .ok_or("右键菜单未打开")?
            .canvas
            .save_png(&out.join("native-context.png"))?;
        self.event(Event {
            w: self.dock.w,
            m: M_ESCAPE,
            a: 0,
            b: 0,
        })?;
        if self.context_popup.is_some() || self.state.context {
            return Err("Esc 未关闭右键菜单".into());
        }
        self.context(self.dock.w, point)?;
        self.outside_press(
            POINT {
                x: -32000,
                y: -32000,
            },
            WM_LBUTTONDOWN,
        );
        if self.context_popup.is_some() {
            return Err("外部点击未关闭右键菜单".into());
        }
        self.context(self.dock.w, point)?;
        let menu = self.context_popup.as_ref().unwrap();
        let hit = menu.hits[0].clone();
        let (mx, my) = (
            ((hit.rect.x + 10.) * menu.canvas.scale) as i32,
            ((hit.rect.y + 10.) * menu.canvas.scale) as i32,
        );
        self.event(Event {
            w: menu.w,
            m: WM_LBUTTONDOWN,
            a: 0,
            b: pack(POINT { x: mx, y: my }),
        })?;
        if self.context_popup.is_some() || self.page != 0 {
            return Err("右键菜单操作未执行".into());
        }
        let release=network::Release{tag_name:"v9.0.0".into(),html_url:format!("{}/releases/tag/v9.0.0",network::PROJECT),body:"测试发布说明\n\n• 调整菜单布局\n• 新增主题背景\n• 修复入口编辑\n\n这是回归测试数据。".into(),draft:false,prerelease:false};
        self.store.config.settings.block_network = false;
        self.network_gate.set_blocked(false);
        self.latest_release = Some(release.clone());
        self.show_update()?;
        self.update_popup
            .as_ref()
            .ok_or("更新弹窗未显示")?
            .canvas
            .save_png(&out.join("native-update.png"))?;
        let popup = self.update_popup.as_ref().unwrap();
        let later = popup
            .hits
            .iter()
            .find(|h| matches!(h.action, Action::UpdateLater))
            .unwrap();
        let click = POINT {
            x: ((later.rect.x + 10.) * popup.canvas.scale) as i32,
            y: ((later.rect.y + 10.) * popup.canvas.scale) as i32,
        };
        self.event(Event {
            w: popup.w,
            m: WM_LBUTTONDOWN,
            a: 0,
            b: pack(click),
        })?;
        if self.update_popup.is_some()
            || self.store.config.settings.update_remind_after <= network::now()
        {
            return Err("稍后提醒未保存".into());
        }
        self.show_update()?;
        let popup = self.update_popup.as_ref().unwrap();
        let window = popup.w;
        self.action(Action::UpdateIgnore, window)?;
        self.save();
        let restored = Store::load(self.store.root.clone())?;
        if restored.config.settings.ignored_version != "v9.0.0" {
            return Err("忽略版本未持久化".into());
        }
        let current=br#"{"tag_name":"0.0.0","html_url":"https://github.com/futao-awa/Dock_box/releases/tag/0.0.0","body":"current"}"#.to_vec();
        self.network_tx
            .send(NetworkResult {
                epoch: self.network_gate.epoch(),
                kind: 0,
                manual: true,
                result: Ok(current),
            })
            .map_err(|e| e.to_string())?;
        self.finish_network()?;
        if !self.status.contains("已是最新版本") {
            return Err("检查结果被自动保存提示覆盖".into());
        }
        let epoch = self.network_gate.epoch();
        self.action(Action::Toggle("blockNetwork"), self.dock.w)?;
        let bytes=br#"{"tag_name":"v9.0.0","html_url":"https://github.com/futao-awa/Dock_box/releases/tag/v9.0.0","body":"stale"}"#.to_vec();
        self.network_tx
            .send(NetworkResult {
                epoch,
                kind: 0,
                manual: true,
                result: Ok(bytes),
            })
            .map_err(|e| e.to_string())?;
        self.finish_network()?;
        if self.update_popup.is_some() || self.network_gate.allowed(epoch) {
            return Err("禁止联网后仍使用过期网络结果".into());
        }
        self.action(Action::CheckUpdate, self.dock.w)?;
        if self.network_busy[0] {
            return Err("禁止联网后仍启动请求".into());
        }
        // Opening the update route while blocked must not launch a browser.
        let launches = self.launches;
        self.action(Action::UpdateOpen, self.dock.w)?;
        if self.launches != launches {
            return Err("禁止联网后仍打开更新链接".into());
        }
        self.latest_release = None;
        self.update_popup = None;
        self.store.config.settings = original;
        self.network_gate
            .set_blocked(self.store.config.settings.block_network);
        self.reload_background();
        self.action(Action::Page(0), self.dock.w)?;
        if !had_panel {
            self.close_panel();
        }
        checks.push("2.2.1：图片无灰色遮罩、不透明度/高斯模糊、四张壁纸、背景回退、关闭释放与重新打开恢复通过".into());
        checks.push("2.2.1：40 项分类图标按需加载，分类和应用管理关闭后释放非预览缓存通过".into());
        checks.push("2.2：真实右键菜单的点击 / Esc / 外部关闭；更新稍后提醒、忽略版本重启保存、禁止联网和过期结果拦截通过".into());
        Ok(())
    }
    fn components_regression(
        &mut self,
        out: &Path,
        checks: &mut Vec<String>,
    ) -> Result<(), String> {
        self.state.hidden = false;
        let original_settings = self.store.config.settings.clone();
        self.new_features_regression(out, checks)?;
        for position in ["top", "bottom", "left", "right"] {
            for margin in [-80., 0., 1., 120.] {
                self.store.config.settings.position = position.into();
                self.store.config.settings.edge_margin = margin;
                self.state.hidden = false;
                self.reflow()?;
                let work = monitor(&self.store.config).rcWork;
                let window = platform::rect(self.dock.w);
                let r = self.layout.strip;
                let scale = self.dock.canvas.scale;
                let distance = match position {
                    "top" => window.top as f32 + r.y * scale - work.top as f32,
                    "left" => window.left as f32 + r.x * scale - work.left as f32,
                    "right" => work.right as f32 - window.left as f32 - (r.x + r.w) * scale,
                    _ => work.bottom as f32 - window.top as f32 - (r.y + r.h) * scale,
                };
                if (distance - margin * scale).abs() > 1. {
                    return Err(format!(
                        "Dock 实际边距不匹配：{position} {margin} → {distance}"
                    ));
                }
                self.state.hidden = true;
                self.draw_dock();
                let trigger = self.layout.strip;
                let edge = match position {
                    "top" => trigger.y,
                    "left" => trigger.x,
                    "right" => self.dock.canvas.w as f32 / scale - trigger.x - trigger.w,
                    _ => self.dock.canvas.h as f32 / scale - trigger.y - trigger.h,
                };
                if (edge - ui::dock_outset(&self.store.config.settings) - 3.).abs() > 0.01 {
                    return Err("调整边距后自动隐藏触发条离开边缘".into());
                }
            }
        }
        self.state.hidden = false;
        self.store.config.settings = original_settings.clone();
        self.reflow()?;
        checks
            .push("2.2.2：四边真实窗口 −80/0/1/120 px 边距、自动隐藏触发条不随边距偏移通过".into());
        self.page = 1;
        self.panel_scroll = 0.;
        self.store.config.settings.reduce_motion = false;
        self.show_panel()?;
        let panel = self.panel.as_ref().unwrap().w;
        self.event(Event {
            w: panel,
            m: WM_MOUSEWHEEL,
            a: ((-120i16) as u16 as usize) << 16,
            b: 0,
        })?;
        if !self
            .panel_scroll_motion
            .as_ref()
            .is_some_and(|m| m.target == 48.)
        {
            return Err("滚轮事件未启动平滑滚动".into());
        }
        self.close_panel();
        if self.panel_cache.is_some()
            || self.panel_backdrop.is_some()
            || self.panel_clock.is_some()
            || self.panel_scroll_motion.is_some()
        {
            return Err("关闭正在滚动的面板未释放临时资源".into());
        }
        self.panel_scroll = 0.;
        self.store.config.settings.reduce_motion = true;
        self.show_panel()?;
        let panel = self.panel.as_ref().unwrap().w;
        self.event(Event {
            w: panel,
            m: WM_MOUSEWHEEL,
            a: ((-120i16) as u16 as usize) << 16,
            b: 0,
        })?;
        if self.panel_scroll != 48.
            || self.panel_scroll_motion.is_some()
            || self.panel_clock.is_some()
        {
            return Err("减少动态效果后仍运行滚动动画".into());
        }
        self.close_panel();
        self.panel_scroll = 0.;
        self.page = 0;
        self.store.config.settings = original_settings.clone();
        checks.push("2.2.2：真实滚轮事件、动画中途关闭释放、减少动态效果直接滚动通过".into());
        for (key, value) in [
            ("dockPadding", 24.),
            ("dockInset", 20.),
            ("labelMaxWidth", 220.),
            ("labelPadding", 18.),
            ("groupWidth", 420.),
            ("groupDuration", 450.),
            ("pageDuration", 350.),
            ("waveStrength", 80.),
        ] {
            self.action(Action::Number(key, value), self.dock.w)?;
            let serialized =
                serde_json::to_value(&self.store.config.settings).map_err(|e| e.to_string())?;
            let expected = if key == "waveStrength" {
                value / 100.
            } else {
                value
            };
            if (serialized[key].as_f64().unwrap_or(-1.) - expected as f64).abs() > 0.01 {
                return Err(format!("自定义参数没有生效: {key}"));
            }
        }
        self.action(Action::Choice("fontFamily", "SimSun".into()), self.dock.w)?;
        self.action(
            Action::Choice("triggerColor", "#739b87".into()),
            self.dock.w,
        )?;
        if self.store.config.settings.font_family != "SimSun"
            || self.store.config.settings.trigger_color != "#739b87"
        {
            return Err("字体或触发条颜色未应用".into());
        }
        self.store.save()?;
        let saved = Store::load(self.store.root.clone())?;
        if saved.config.settings.group_width != 420. || saved.config.settings.label_padding != 18. {
            return Err("新参数重启持久化失败".into());
        }
        checks.push("新增参数经实际操作路由、重排、字体绘制和配置重载验证".into());
        self.store.config.settings = original_settings;
        self.reflow()?;
        let unreflected_strip = self.layout.strip;
        self.store.config.settings.icon_reflection = true;
        self.reload_icons();
        self.reflow()?;
        if self.layout.strip.w != unreflected_strip.w || self.layout.strip.h != unreflected_strip.h
        {
            return Err("打开倒影改变了底板尺寸".into());
        }
        checks.push("真实窗口开启倒影后底板宽高不变".into());
        if self.reflections.is_empty() {
            return Err("图标镜像缓存为空".into());
        }
        self.dock
            .canvas
            .save_png(&out.join("dock-reflections.png"))?;
        let rect = platform::rect(self.dock.w);
        let r = self.layout.icons[0].1;
        let p = POINT {
            x: rect.left + ((r.x + r.w / 2.) * self.dock.canvas.scale) as i32,
            y: rect.top + ((r.y + r.h / 2.) * self.dock.canvas.scale) as i32,
        };
        let mut cover = surface(
            6,
            "DockBox regression occluder",
            p.x - 36,
            p.y - 36,
            72,
            72,
            1.,
        )?;
        cover.canvas.clear(0xff354354);
        cover.canvas.present(cover.w, true);
        unsafe {
            SetWindowPos(
                cover.w,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        self.global_move(p);
        if self.state.hovering || self.promoted || self.pointer_target.is_some() {
            return Err("被真实窗口遮挡后仍触发 Dock".into());
        }
        drop(cover);
        self.store.config.settings.dock_layer = "bottom".into();
        self.state.hovering = true;
        self.update_zorder();
        if self.promoted {
            return Err("底层模式错误置顶".into());
        }
        self.store.config.settings.dock_layer = "top".into();
        self.update_zorder();
        if !self.promoted {
            return Err("顶层设置没有生效".into());
        }
        self.store.config.settings.dock_layer = "normal".into();
        self.state.hovering = false;
        self.update_zorder();
        checks.push("真实遮挡窗口下悬停不唤起；顶层/正常/底层模式通过".into());
        let launches = self.launches;
        let sound = Item {
            id: "smoke-native-sound".into(),
            kind: "builtin".into(),
            target: "sound".into(),
            ..Item::default()
        };
        self.store.config.items.push(sound);
        self.launch("smoke-native-sound")?;
        if self.launches != launches || self.volume.is_none() {
            return Err("音量组件没有走原生入口".into());
        }
        let v = self.volume.as_ref().unwrap();
        v.surface.canvas.save_png(&out.join("native-volume.png"))?;
        checks.push(if v.endpoint.is_some() {
            format!(
                "Core Audio 默认输出读取成功（{:.0}%），音量入口未调用 Shell",
                v.level
            )
        } else {
            "无音频设备时显示原生禁用状态，未调用 Shell".into()
        });
        self.event(Event {
            w: self.dock.w,
            m: M_ESCAPE,
            a: 0,
            b: 0,
        })?;
        if self.volume.is_some() {
            return Err("Esc 未关闭音量组件".into());
        }
        self.store.config.remove("smoke-native-sound");
        self.store.config.settings.icon_reflection = false;
        self.clicked = None;
        unsafe {
            KillTimer(self.dock.w, CLICK_TIMER);
        }
        self.reload_icons();
        self.reflow()?;
        self.state.hovering = false;
        self.desktop_revealed = false;
        self.update_zorder();
        checks.push("图标真实倒影与音量窗口创建/释放通过；未更改系统音量".into());
        Ok(())
    }
    fn post_group_click(&self, id: &str) -> Result<(), String> {
        let r = self
            .layout
            .icons
            .iter()
            .find(|(i, _)| i == id)
            .ok_or("回归分类入口缺失")?
            .1;
        let s = self.dock.canvas.scale;
        unsafe {
            PostMessageW(
                self.dock.w,
                WM_LBUTTONDOWN,
                0,
                pack(POINT {
                    x: ((r.x + r.w / 2.) * s) as i32,
                    y: ((r.y + r.h / 2.) * s) as i32,
                }),
            );
        }
        Ok(())
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.panel_clock = None;
        self.network_gate.set_blocked(true);
        HOST.store(0, Ordering::Relaxed);
        POPUP_OPEN.store(false, Ordering::Relaxed);
        WATCH_MOVE.store(false, Ordering::Relaxed);
        GROUP_WINDOW.store(0, Ordering::Relaxed);
        TEST_INPUT.store(false, Ordering::Relaxed);
        self.input = None;
        self.launcher = None;
        unsafe {
            if self.hotkey {
                UnregisterHotKey(self.dock.w, 1);
            }
            for id in [
                HIDE_TIMER,
                SAVE_TIMER,
                SMOKE_TIMER,
                ANIMATION_TIMER,
                WAVE_TIMER,
                GROUP_TIMER,
                PAGE_TIMER,
                CLICK_TIMER,
                VOLUME_TIMER,
                DESKTOP_TIMER,
                NETWORK_TIMER,
                BACKGROUND_TIMER,
            ] {
                KillTimer(self.dock.w, id);
            }
        }
        let show_tray = self.store.config.settings.show_tray;
        self.store.config.settings.show_tray = false;
        self.tray();
        self.store.config.settings.show_tray = show_tray;
        if !self.isolated {
            self.desktop.restore();
        }
        if self.dirty {
            let _ = self.store.save();
        }
    }
}
fn item_for_path(path: &str) -> Item {
    let p = Path::new(path);
    Item {
        name: p.file_stem().unwrap_or_default().to_string_lossy().into(),
        kind: if p.is_dir() {
            "folder"
        } else if path.starts_with("http://") || path.starts_with("https://") {
            "url"
        } else {
            "app"
        }
        .into(),
        target: path.into(),
        glyph: if p.is_dir() { "folder" } else { "box" }.into(),
        ..Item::default()
    }
}
fn replace_item(items: &mut [Item], id: &str, item: Item) -> bool {
    for i in items {
        if i.id == id {
            *i = item;
            return true;
        }
        if let Some(c) = &mut i.children {
            if replace_item(c, id, item.clone()) {
                return true;
            }
        }
    }
    false
}
fn insert_config(config: &mut Config, item: Item, parent: Option<&str>) -> Result<(), String> {
    if config.count() >= 120 {
        return Err("最多支持 120 个入口".into());
    }
    let list = if let Some(id) = parent {
        let group = config
            .items
            .iter_mut()
            .find(|g| g.id == id && g.kind == "group")
            .ok_or("分类已不存在")?;
        if item.kind == "group" {
            return Err("分类内部不支持嵌套分类".into());
        }
        group.children.get_or_insert_with(Vec::new)
    } else {
        &mut config.items
    };
    if list.len() >= 60 {
        return Err("主栏或单个分类最多支持 60 个入口".into());
    }
    list.push(item);
    Ok(())
}
fn reorder(items: &mut [Item], id: &str, delta: i32) {
    if let Some(i) = items.iter().position(|i| i.id == id) {
        let next = (i as i32 + delta).clamp(0, items.len().saturating_sub(1) as i32) as usize;
        items.swap(i, next);
    }
}
/// Validate and apply the whole drag operation on a copy so capacity or target
/// errors cannot remove an entry from the original configuration.
fn relocate(
    config: &mut Config,
    id: &str,
    target: &str,
    after: bool,
    into: bool,
) -> Result<(), String> {
    if id == target {
        return Ok(());
    }
    let item = config.find(id).cloned().ok_or("拖动入口已不存在")?;
    let mut anchor = target.to_string();
    let target_item = config.find(target).ok_or("目标入口已不存在")?;
    let mut parent = if into {
        if target_item.kind != "group" || item.kind == "group" {
            return Err("此入口不能移入分类".into());
        }
        Some(target.to_string())
    } else {
        config
            .items
            .iter()
            .find(|g| g.children.iter().flatten().any(|c| c.id == target))
            .map(|g| g.id.clone())
    };
    if item.kind == "group" {
        if let Some(group) = parent.take() {
            if group == id {
                return Ok(());
            }
            anchor = group;
        }
    }
    if parent.as_deref() == Some(id) {
        return Ok(());
    }
    let mut next = config.clone();
    next.remove(id);
    let list = if let Some(parent) = parent.as_deref() {
        next.items
            .iter_mut()
            .find(|g| g.id == parent && g.kind == "group")
            .ok_or("目标分类已不存在")?
            .children
            .get_or_insert_with(Vec::new)
    } else {
        &mut next.items
    };
    if list.len() >= 60 {
        return Err("主栏或单个分类最多支持 60 个入口".into());
    }
    let index = if into {
        list.len()
    } else {
        list.iter()
            .position(|i| i.id == anchor)
            .ok_or("目标位置已变化")?
            + usize::from(after)
    };
    list.insert(index, item);
    *config = next;
    Ok(())
}
fn process_cpu() -> u64 {
    unsafe {
        let (mut create, mut exit, mut kernel, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) =
            (mem::zeroed(), mem::zeroed(), mem::zeroed(), mem::zeroed());
        GetProcessTimes(
            GetCurrentProcess(),
            &mut create,
            &mut exit,
            &mut kernel,
            &mut user,
        );
        ((kernel.dwHighDateTime as u64) << 32 | kernel.dwLowDateTime as u64)
            + ((user.dwHighDateTime as u64) << 32 | user.dwLowDateTime as u64)
    }
}
fn snapshots(config: &Config, out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut images = HashMap::new();
    for i in &config.items {
        if let Some(image) = platform::icon(i) {
            images.insert(i.id.clone(), image);
        }
        for child in i.children.iter().flatten() {
            if let Some(image) = platform::icon(child) {
                images.insert(child.id.clone(), image);
            }
        }
    }
    let mut c = Canvas::new(1020, 735, 1.)?;
    for p in 0..7 {
        ui::panel(&mut c, config, p, &images, 0., "更改已保存到本机");
        c.save_png(&out.join(format!("panel-{p}.png")))?;
        let maximum = ui::panel_scroll_max(config, p);
        if maximum > 0. {
            ui::panel(&mut c, config, p, &images, maximum, "滚动设置预览");
            c.save_png(&out.join(format!("panel-{p}-scrolled.png")))?;
        }
        if p == 1 || p == 2 || p == 4 {
            for scroll in [360f32, 730.] {
                let scroll = scroll.min(ui::panel_scroll_max(config, p));
                ui::panel(&mut c, config, p, &images, scroll, "设置模块预览");
                c.save_png(&out.join(format!("panel-{p}-scroll-{scroll}.png")))?;
            }
        }
        if p == 5 {
            for scroll in [620., 900.] {
                ui::panel(&mut c, config, p, &images, scroll, "主题与网络设置预览");
                c.save_png(&out.join(format!("panel-5-scroll-{scroll}.png")))?;
            }
        }
    }
    let mut long_list = config.clone();
    long_list.items = (0..50)
        .map(|n| Item {
            id: format!("snapshot-app-{n}"),
            name: format!("应用 {:02}", n + 1),
            target: "C:\\Program Files\\Example\\app.exe".into(),
            ..Item::default()
        })
        .collect();
    for scroll in [360., 900., ui::panel_scroll_max(&long_list, 3)] {
        ui::panel(&mut c, &long_list, 3, &images, scroll, "长列表滚动验证");
        c.save_png(&out.join(format!("apps-long-scroll-{scroll}.png")))?;
    }
    let mut d = Canvas::new(1000, 200, 1.)?;
    ui::dock(
        &mut d,
        &config.settings,
        &config.items,
        &images,
        None,
        false,
    );
    d.save_png(&out.join("dock.png"))?;
    let layout = ui::dock_layout_motion(&config.settings, &config.items, 1000., 200., None, 0.);
    if let Some((_, r)) = layout.icons.get(2).or_else(|| layout.icons.first()) {
        let pointer = Some((r.x + r.w / 2., r.y + r.h / 2.));
        for step in [0, 25, 50, 75, 100] {
            ui::dock_animated(
                &mut d,
                &config.settings,
                &config.items,
                &images,
                pointer,
                false,
                step as f32 / 100.,
            );
            d.save_png(&out.join(format!("dock-wave-{step}.png")))?;
        }
    }
    let mut long = config.clone();
    if let Some(item) = long.items.first_mut() {
        item.name = "文件资源管理器 · Microsoft Windows 文件与文件夹".into();
    }
    let layout = ui::dock_layout_motion(&long.settings, &long.items, 1000., 200., None, 0.);
    if let Some((_, r)) = layout.icons.first() {
        ui::dock_animated(
            &mut d,
            &long.settings,
            &long.items,
            &images,
            Some((r.x + r.w / 2., r.y + r.h / 2.)),
            false,
            1.,
        );
        d.save_png(&out.join("dock-full-label.png"))?;
    }
    if let Some(i) = config.items.iter().find(|i| i.kind == "group") {
        let (w, h) = ui::group_size(
            &config.settings,
            i.children.as_ref().map_or(0, Vec::len),
            800.,
        );
        let mut g = Canvas::new(w as i32, h as i32, 1.)?;
        ui::group(&mut g, &config.settings, i, &images, 0.);
        g.save_png(&out.join("group.png"))?;
        for layout in ["stack", "list", "grid", "fan"] {
            let mut settings = config.settings.clone();
            settings.group_layout = layout.into();
            let (w, h) = ui::group_size(&settings, i.children.as_ref().map_or(0, Vec::len), 800.);
            let mut g = Canvas::new(w as i32, h as i32, 1.)?;
            for step in [0, 25, 50, 100] {
                ui::group_animated(&mut g, &settings, i, &images, 0., step as f32 / 100., None);
                g.save_png(&out.join(format!("group-{layout}-{step}.png")))?;
            }
        }
    }
    let mut settings = config.settings.clone();
    settings.icon_reflection = true;
    for position in ["bottom", "top", "left", "right"] {
        settings.position = position.into();
        let reflections = ui::reflection_cache(&settings, &config.items, &images);
        let (w, h) = if position == "left" || position == "right" {
            (650, 1000)
        } else {
            (1000, 350)
        };
        let mut canvas = Canvas::new(w, h, 1.)?;
        ui::dock_effects(
            &mut canvas,
            &settings,
            &config.items,
            &images,
            None,
            false,
            0.,
            &reflections,
            None,
        );
        canvas.save_png(&out.join(format!("reflection-{position}.png")))?;
        let layout = ui::dock_layout_motion(&settings, &config.items, w as f32, h as f32, None, 0.);
        if let Some((id, r)) = layout.icons.first() {
            for (label, color, text, opacity) in [
                ("light", "#ffffff", "#24313c", 96.),
                ("dark", "#293849", "#ffffff", 96.),
                ("transparent", "#ffffff", "#ffffff", 0.),
            ] {
                settings.label_color = color.into();
                settings.label_text_color = text.into();
                settings.label_opacity = opacity;
                ui::dock_effects(
                    &mut canvas,
                    &settings,
                    &config.items,
                    &images,
                    Some((r.x + r.w / 2., r.y + r.h / 2.)),
                    false,
                    1.,
                    &reflections,
                    Some((id.as_str(), 0.2)),
                );
                canvas.save_png(&out.join(format!("label-{label}-{position}.png")))?;
            }
        }
    }
    let mut volume = Canvas::new(76, 208, 1.)?;
    for level in [0, 35, 75, 100] {
        ui::volume(&mut volume, level as f32, false, true);
        volume.save_png(&out.join(format!("volume-{level}.png")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves_validate_capacity_without_losing_source() {
        let mut c = Config::default();
        let item = c.items[0].clone();
        let before = c.count();
        assert!(insert_config(&mut c, item, Some("missing")).is_err());
        assert_eq!(c.count(), before);
    }
    #[test]
    fn reorder_preserves_items() {
        let mut c = Config::default();
        let id = c.items[2].id.clone();
        reorder(&mut c.items, &id, -1);
        assert_eq!(c.items[1].id, id);
        assert_eq!(c.count(), 11);
    }
    #[test]
    fn dragging_reorders_and_moves_without_losing_entries() {
        let mut c = Config::default();
        let count = c.count();
        relocate(&mut c, "photos", "files", false, false).unwrap();
        assert_eq!(c.items[0].id, "photos");
        relocate(&mut c, "files", "workspace", true, true).unwrap();
        assert!(!c.items.iter().any(|i| i.id == "files"));
        assert_eq!(
            c.find("workspace")
                .unwrap()
                .children
                .as_ref()
                .unwrap()
                .last()
                .unwrap()
                .id,
            "files"
        );
        relocate(&mut c, "files", "browser", true, false).unwrap();
        let browser = c.items.iter().position(|i| i.id == "browser").unwrap();
        assert_eq!(c.items[browser + 1].id, "files");
        assert_eq!(c.count(), count);
    }
    #[test]
    fn invalid_drag_is_atomic_and_groups_cannot_be_nested() {
        let mut c = Config::default();
        let before = serde_json::to_value(&c).unwrap();
        assert!(relocate(&mut c, "files", "missing", false, false).is_err());
        assert!(relocate(&mut c, "workspace", "browser", false, true).is_err());
        assert_eq!(serde_json::to_value(&c).unwrap(), before);
        relocate(&mut c, "workspace", "terminal", true, false).unwrap();
        assert_eq!(serde_json::to_value(&c).unwrap(), before);
        c.items[2].children = Some(
            (0..60)
                .map(|n| Item {
                    id: format!("full-{n}"),
                    ..Item::default()
                })
                .collect(),
        );
        let before = serde_json::to_value(&c).unwrap();
        assert!(relocate(&mut c, "files", "workspace", false, true).is_err());
        assert_eq!(serde_json::to_value(&c).unwrap(), before);
    }
}

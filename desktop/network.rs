//! Cancellable WinHTTP asynchronous I/O. Every call using a live request handle
//! is serialized with policy changes. Callback-owned buffers outlive cancellation.
use crate::render::wide;
use serde::{Deserialize, Serialize};
use std::{
    cell::UnsafeCell,
    collections::VecDeque,
    ffi::c_void,
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;
type Handle = *mut c_void;
struct Owned(Handle);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
struct Completion {
    events: Mutex<VecDeque<(u32, u32)>>,
    changed: Condvar,
    buffer: UnsafeCell<[u8; 32768]>,
}
impl Default for Completion {
    fn default() -> Self {
        Self {
            events: Mutex::new(VecDeque::new()),
            changed: Condvar::new(),
            buffer: UnsafeCell::new([0; 32768]),
        }
    }
}
// One outstanding read at a time. WinHTTP writes only while the worker waits;
// READ_COMPLETE / HANDLE_CLOSING retains the callback's Arc until the last write.
unsafe impl Sync for Completion {}
unsafe extern "system" fn callback(
    _: Handle,
    context: usize,
    status: u32,
    info: *mut c_void,
    length: u32,
) {
    if context == 0 {
        return;
    }
    let state = &*(context as *const Completion);
    if matches!(
        status,
        WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE
            | WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE
            | WINHTTP_CALLBACK_STATUS_READ_COMPLETE
            | WINHTTP_CALLBACK_STATUS_REQUEST_ERROR
            | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING
    ) {
        state
            .events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back((
                status,
                if status == WINHTTP_CALLBACK_STATUS_REQUEST_ERROR
                    && !info.is_null()
                    && length as usize >= std::mem::size_of::<WINHTTP_ASYNC_RESULT>()
                {
                    (*(info as *const WINHTTP_ASYNC_RESULT)).dwError
                } else {
                    length
                },
            ));
        state.changed.notify_all();
    }
    if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        drop(Arc::from_raw(context as *const Completion));
    }
}
#[derive(Default)]
pub struct Gate {
    blocked: AtomicBool,
    generation: AtomicU64,
    requests: Mutex<Vec<(u64, usize)>>,
}
impl Gate {
    pub fn new(blocked: bool) -> Arc<Self> {
        Arc::new(Self {
            blocked: AtomicBool::new(blocked),
            ..Self::default()
        })
    }
    pub fn epoch(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
    pub fn allowed(&self, epoch: u64) -> bool {
        !self.blocked.load(Ordering::SeqCst) && self.epoch() == epoch
    }
    pub fn set_blocked(&self, blocked: bool) {
        let mut requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        self.blocked.store(blocked, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        for (_, request) in requests.drain(..) {
            unsafe {
                WinHttpCloseHandle(request as Handle);
            }
        }
    }
    fn finish(&self, raw: Handle, epoch: u64) {
        let mut requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = requests.iter().position(|r| *r == (epoch, raw as usize)) {
            requests.swap_remove(index);
            unsafe {
                WinHttpCloseHandle(raw);
            }
        }
    }
}
struct Request<'a> {
    raw: Handle,
    epoch: u64,
    gate: &'a Gate,
    state: Arc<Completion>,
    started: Instant,
}
impl Drop for Request<'_> {
    fn drop(&mut self) {
        self.gate.finish(self.raw, self.epoch);
    }
}
impl Request<'_> {
    fn call(&self, operation: impl FnOnce(Handle) -> i32) -> Result<(), String> {
        let requests = self.gate.requests.lock().unwrap_or_else(|e| e.into_inner());
        if !self.gate.allowed(self.epoch) || !requests.contains(&(self.epoch, self.raw as usize)) {
            return Err("已禁止联网".into());
        }
        if operation(self.raw) == 0 {
            return Err(error());
        }
        Ok(())
    }
    fn wait(&self, expected: u32) -> Result<u32, String> {
        let mut events = self.state.events.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if !self.gate.allowed(self.epoch) {
                return Err("已禁止联网".into());
            }
            if self.started.elapsed() > Duration::from_secs(30) {
                return Err("连接超时".into());
            }
            while let Some((status, length)) = events.pop_front() {
                if status == expected {
                    return Ok(length);
                }
                if status == WINHTTP_CALLBACK_STATUS_REQUEST_ERROR {
                    return Err(format!("网络连接失败（Windows 错误 {length}），请稍后重试"));
                }
                if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
                    return Err("网络请求已取消".into());
                }
            }
            events = self
                .state
                .changed
                .wait_timeout(events, Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}
fn error() -> String {
    format!("网络暂时不可用：{}", std::io::Error::last_os_error())
}
fn proxy_server(value: &str) -> Option<String> {
    let server = value
        .trim()
        .strip_prefix("http://")
        .unwrap_or(value.trim())
        .trim_end_matches('/');
    if server.is_empty()
        || server.contains(['@', '/', '\\', '?', '#', ' ', '\r', '\n'])
        || server.contains("://")
    {
        None
    } else {
        Some(server.into())
    }
}
pub fn get(gate: &Gate, epoch: u64, url: &str, max: usize) -> Result<Vec<u8>, String> {
    if !gate.allowed(epoch) {
        return Err("已禁止联网".into());
    }
    let tail = url.strip_prefix("https://").ok_or("仅允许 HTTPS")?;
    let (host, path) = tail
        .split_once('/')
        .map_or((tail, "/".into()), |(h, p)| (h, format!("/{p}")));
    if host.is_empty() || host.contains(['@', ':', '\\']) {
        return Err("网络地址无效".into());
    }
    unsafe {
        let proxy = std::env::var("HTTPS_PROXY")
            .or_else(|_| std::env::var("https_proxy"))
            .ok()
            .and_then(|p| proxy_server(&p));
        let proxy = proxy.as_ref().map(|p| wide(p));
        let session = Owned(WinHttpOpen(
            wide("dock_box/2.2 (+https://github.com/futao-awa/Dock_box)").as_ptr(),
            if proxy.is_some() {
                WINHTTP_ACCESS_TYPE_NAMED_PROXY
            } else {
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
            },
            proxy.as_ref().map_or(ptr::null(), |p| p.as_ptr()),
            ptr::null(),
            WINHTTP_FLAG_ASYNC,
        ));
        if session.0.is_null() {
            return Err(error());
        }
        WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 15000);
        let connect = Owned(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0));
        if connect.0.is_null() {
            return Err(error());
        }
        let raw = WinHttpOpenRequest(
            connect.0,
            wide("GET").as_ptr(),
            wide(&path).as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if raw.is_null() {
            return Err(error());
        }
        let state = Arc::new(Completion::default());
        // Set context before the callback so setup failure never leaves a raw Arc.
        let context = Arc::into_raw(state.clone()) as usize;
        if WinHttpSetOption(
            raw,
            WINHTTP_OPTION_CONTEXT_VALUE,
            &context as *const _ as *const c_void,
            std::mem::size_of::<usize>() as u32,
        ) == 0
        {
            drop(Arc::from_raw(context as *const Completion));
            WinHttpCloseHandle(raw);
            return Err(error());
        }
        let callback_result = WinHttpSetStatusCallback(
            raw,
            Some(callback),
            WINHTTP_CALLBACK_FLAG_ALL_NOTIFICATIONS,
            0,
        );
        if callback_result.map(|f| f as usize) == Some(usize::MAX) {
            drop(Arc::from_raw(context as *const Completion));
            WinHttpCloseHandle(raw);
            return Err(error());
        }
        let decompress: u32 = 3;
        WinHttpSetOption(
            raw,
            WINHTTP_OPTION_DECOMPRESSION,
            &decompress as *const _ as *const c_void,
            4,
        );
        {
            let mut requests = gate.requests.lock().unwrap_or_else(|e| e.into_inner());
            if !gate.allowed(epoch) {
                WinHttpCloseHandle(raw);
                return Err("已禁止联网".into());
            }
            requests.push((epoch, raw as usize));
        }
        let request = Request {
            raw,
            epoch,
            gate,
            state,
            started: Instant::now(),
        };
        let headers = wide(if host == "api.github.com" {
            "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
        } else {
            "Accept: */*\r\n"
        });
        request.call(|h| {
            WinHttpSendRequest(h, headers.as_ptr(), u32::MAX, ptr::null(), 0, 0, context)
        })?;
        request.wait(WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE)?;
        request.call(|h| WinHttpReceiveResponse(h, ptr::null_mut()))?;
        request.wait(WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE)?;
        let mut status = 0u32;
        let mut size = 4u32;
        request.call(|h| {
            WinHttpQueryHeaders(
                h,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                &mut status as *mut _ as *mut c_void,
                &mut size,
                ptr::null_mut(),
            )
        })?;
        if status != 200 {
            return Err(match status {
                404 => "仓库尚未发布可用版本".into(),
                403 | 429 => "检查过于频繁，请稍后再试".into(),
                _ => format!("服务器返回 {status}"),
            });
        }
        let mut output = Vec::new();
        loop {
            request.call(|h| {
                WinHttpReadData(
                    h,
                    request.state.buffer.get() as *mut c_void,
                    32768,
                    ptr::null_mut(),
                )
            })?;
            let read = request.wait(WINHTTP_CALLBACK_STATUS_READ_COMPLETE)? as usize;
            if read == 0 {
                break;
            }
            if read > 32768 || output.len() + read > max {
                return Err("下载内容超过大小限制".into());
            }
            output.extend_from_slice(std::slice::from_raw_parts(
                request.state.buffer.get() as *const u8,
                read,
            ));
        }
        Ok(output)
    }
}
pub const RELEASES: &str = "https://api.github.com/repos/futao-awa/Dock_box/releases/latest";
pub const WALLPAPER: &str = "https://api.elaina.cat/random/";
pub const PROJECT: &str = "https://github.com/futao-awa/Dock_box";
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Release {
    pub tag_name: String,
    pub html_url: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
}
impl Release {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut release: Self = serde_json::from_slice(bytes).map_err(|_| "更新信息格式无效")?;
        if release.draft || release.prerelease || version(&release.tag_name).is_none() {
            return Err("没有可用的正式版本".into());
        }
        if !release
            .html_url
            .starts_with("https://github.com/futao-awa/Dock_box/releases/tag/")
        {
            return Err("更新地址无效".into());
        }
        release.body = release.body.chars().take(24000).collect();
        if release.body.trim().is_empty() {
            release.body = "此版本未提供更新说明。".into();
        }
        Ok(release)
    }
    pub fn newer(&self) -> bool {
        version(&self.tag_name) > version(env!("CARGO_PKG_VERSION"))
    }
}
pub fn version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    if s.contains('-') {
        return None;
    }
    let mut v = s.split('+').next()?.split('.');
    let result = (
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
    );
    if v.next().is_some() {
        None
    } else {
        Some(result)
    }
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn retry_get(gate: &Gate, epoch: u64, url: &str, max: usize) -> Result<Vec<u8>, String> {
    let first = get(gate, epoch, url, max);
    if first.as_ref().err().is_some_and(|e| {
        ["12002", "12029", "12030"]
            .iter()
            .any(|code| e.contains(code))
    }) && gate.allowed(epoch)
    {
        std::thread::sleep(Duration::from_millis(150));
        if !gate.allowed(epoch) {
            return Err("已禁止联网".into());
        }
        return get(gate, epoch, url, max);
    }
    first
}
pub fn wallpaper_bytes(gate: &Gate, epoch: u64) -> Result<Vec<u8>, String> {
    retry_get(gate, epoch, WALLPAPER, 16 * 1024 * 1024)
}
pub fn release_bytes(gate: &Gate, epoch: u64) -> Result<Vec<u8>, String> {
    let result =
        retry_get(gate, epoch, RELEASES, 256 * 1024).and_then(|bytes| Release::parse(&bytes));
    let release = match result {
        Ok(release) => release,
        Err(error) => {
            if !gate.allowed(epoch) {
                return Err(error);
            }
            // GitHub's public Atom feed is independent of the REST API quota.
            let bytes = retry_get(
                gate,
                epoch,
                "https://github.com/futao-awa/Dock_box/releases.atom",
                256 * 1024,
            )?;
            parse_atom(&bytes)?
        }
    };
    serde_json::to_vec(&release).map_err(|e| e.to_string())
}
fn plain_notes(html: &str) -> String {
    let value = html
        .replace("</p>", "\n\n")
        .replace("</li>", "\n")
        .replace("<li>", "• ")
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n");
    let mut tag = false;
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    quick_xml::escape::unescape(&out)
        .map(|s| s.into_owned())
        .unwrap_or(out)
        .trim()
        .chars()
        .take(24000)
        .collect()
}
pub fn parse_atom(bytes: &[u8]) -> Result<Release, String> {
    use quick_xml::{events::Event, Reader};
    let source = std::str::from_utf8(bytes).map_err(|_| "更新信息编码无效")?;
    let mut reader = Reader::from_str(source);
    let mut depth = 0usize;
    let mut in_entry = false;
    let mut in_content = false;
    let mut url = String::new();
    let mut notes = String::new();
    let mut best: Option<Release> = None;
    loop {
        match reader.read_event().map_err(|_| "更新订阅格式无效")? {
            Event::DocType(_) => return Err("更新订阅不允许 DTD".into()),
            Event::Start(e) => {
                depth += 1;
                if depth > 32 {
                    return Err("更新订阅层级无效".into());
                }
                if e.name().as_ref() == b"entry" {
                    in_entry = true;
                    url.clear();
                    notes.clear();
                }
                if in_entry && e.name().as_ref() == b"content" {
                    in_content = true;
                }
            }
            Event::Empty(e) if in_entry && e.name().as_ref() == b"link" => {
                for attribute in e.attributes().flatten() {
                    if attribute.key.as_ref() == b"href" {
                        url = attribute
                            .unescape_value()
                            .map_err(|_| "更新地址无效")?
                            .into_owned();
                    }
                }
            }
            Event::Text(text) if in_content => {
                notes.push_str(&text.unescape().map_err(|_| "更新说明格式无效")?)
            }
            Event::CData(text) if in_content => notes.push_str(&String::from_utf8_lossy(&text)),
            Event::End(e) => {
                if e.name().as_ref() == b"content" {
                    in_content = false;
                }
                if e.name().as_ref() == b"entry" {
                    in_entry = false;
                    if let Some(tag) =
                        url.strip_prefix("https://github.com/futao-awa/Dock_box/releases/tag/")
                    {
                        if let Some(v) = version(tag) {
                            if best.as_ref().is_none_or(|r| Some(v) > version(&r.tag_name)) {
                                let body = plain_notes(&notes);
                                best = Some(Release {
                                    tag_name: tag.into(),
                                    html_url: url.clone(),
                                    body: if body.is_empty() {
                                        "此版本未提供更新说明。".into()
                                    } else {
                                        body
                                    },
                                    draft: false,
                                    prerelease: false,
                                });
                            }
                        }
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    best.ok_or_else(|| "仓库尚未发布可用的正式版本".into())
}

pub fn should_notify(
    release: &Release,
    settings: &crate::model::Settings,
    now: u64,
    manual: bool,
) -> bool {
    !settings.block_network
        && release.newer()
        && (manual
            || settings.auto_update
                && release.tag_name != settings.ignored_version
                && now >= settings.update_remind_after)
}

pub fn probe(out: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let gate = Gate::new(false);
    let epoch = gate.epoch();
    let _ = std::fs::write(
        out.join("network-progress.txt"),
        "Checking GitHub via native WinHTTP\n",
    );
    let release = release_bytes(&gate, epoch).and_then(|data| Release::parse(&data));
    let _ = std::fs::write(
        out.join("network-progress.txt"),
        format!(
            "GitHub completed: {}\nChecking wallpaper\n",
            release.is_ok()
        ),
    );
    let wallpaper = wallpaper_bytes(&gate, epoch).and_then(|data| {
        let image =
            crate::render::Image::bytes_sized(&data, 1280).ok_or("返回数据无法解码为图片")?;
        Ok(serde_json::json!({"downloadBytes":data.len(),"cachedDimensions":image.dimensions()}))
    });
    gate.set_blocked(true);
    let blocked = get(&gate, gate.epoch(), RELEASES, 1024).is_err()
        && get(&gate, gate.epoch(), WALLPAPER, 1024).is_err();
    let cancel_gate = Gate::new(false);
    let worker_gate = cancel_gate.clone();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = get(
            &worker_gate,
            worker_gate.epoch(),
            WALLPAPER,
            16 * 1024 * 1024,
        );
        let _ = done_tx.send(result.is_err());
    });
    let start = Instant::now();
    while cancel_gate
        .requests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty()
        && start.elapsed() < Duration::from_millis(800)
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    let active = !cancel_gate
        .requests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty();
    let cancel_start = Instant::now();
    cancel_gate.set_blocked(true);
    let cancelled = done_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or(false);
    let report = serde_json::json!({"release":release.as_ref().map(|r|serde_json::json!({"tag":r.tag_name,"url":r.html_url,"newer":r.newer()})).map_err(Clone::clone),"wallpaper":wallpaper,"blockNetworkRejectsBoth":blocked,"cancellation":{"activeRequest":active,"workerReturnedError":cancelled,"milliseconds":cancel_start.elapsed().as_millis()}});
    std::fs::write(
        out.join("network-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atom_fallback_preserves_notes_and_skips_prerelease_and_foreign_links() {
        let feed=br#"<feed><entry><link href="https://github.com/futao-awa/Dock_box/releases/tag/v2.3.0-beta"/><content>preview</content></entry><entry><link href="https://github.com/futao-awa/Dock_box/releases/tag/v2.2.1"/><content type="html">&lt;p&gt;Fix &amp;amp; improve&lt;/p&gt;&lt;ul&gt;&lt;li&gt;Menu&lt;/li&gt;&lt;/ul&gt;</content></entry><entry><link href="https://other.test/releases/tag/v9.0.0"/><content>wrong</content></entry></feed>"#;
        let release = parse_atom(feed).unwrap();
        assert_eq!(release.tag_name, "v2.2.1");
        assert!(release.body.contains("Fix & improve"));
        assert!(release.body.contains("Menu"));
        assert!(!release.body.contains("<p>"));
        assert!(
            parse_atom(br#"<!DOCTYPE feed [<!ENTITY x SYSTEM "file:///secret">]><feed/>"#).is_err()
        );
    }
    #[test]
    fn explicit_proxy_never_embeds_credentials_or_header_data() {
        assert_eq!(
            proxy_server("http://127.0.0.1:7890/"),
            Some("127.0.0.1:7890".into())
        );
        assert_eq!(proxy_server("http://user:password@proxy:8080"), None);
        assert_eq!(proxy_server("http://proxy\r\nHeader:yes"), None);
    }
    #[test]
    fn release_versions_and_untrusted_links() {
        assert!(version("v2.10.0") > version("2.9.0"));
        assert_eq!(version("2.2.0+native"), version("2.2.0"));
        assert_eq!(version("3.0.0-beta"), None);
        assert!(Release::parse(br#"{"tag_name":"3.0.0","html_url":"https://evil.test"}"#).is_err());
        let r=Release::parse(br#"{"tag_name":"v3.0.0","html_url":"https://github.com/futao-awa/Dock_box/releases/tag/v3.0.0","body":"Changes"}"#).unwrap();
        assert!(r.newer());
    }
    #[test]
    fn blocked_gate_prevents_every_request_and_stale_result() {
        let gate = Gate::new(true);
        let epoch = gate.epoch();
        assert!(get(&gate, epoch, RELEASES, 1024).is_err());
        assert!(get(&gate, epoch, WALLPAPER, 1024).is_err());
        gate.set_blocked(false);
        assert!(!gate.allowed(epoch));
        let next = gate.epoch();
        assert!(gate.allowed(next));
        gate.set_blocked(true);
        assert!(!gate.allowed(next));
    }
    #[test]
    fn update_reminders_ignore_and_manual_check_are_persistent_policy() {
        let release = Release {
            tag_name: "v9.0.0".into(),
            html_url: format!("{PROJECT}/releases/tag/v9.0.0"),
            body: "Changes".into(),
            draft: false,
            prerelease: false,
        };
        let mut settings = crate::model::Settings::default();
        assert!(should_notify(&release, &settings, 100, false));
        settings.update_remind_after = 200;
        assert!(!should_notify(&release, &settings, 100, false));
        assert!(should_notify(&release, &settings, 200, false));
        settings.ignored_version = "v9.0.0".into();
        assert!(!should_notify(&release, &settings, 300, false));
        assert!(should_notify(&release, &settings, 300, true));
        let restored: crate::model::Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(!should_notify(&release, &restored, 300, false));
        settings.block_network = true;
        assert!(!should_notify(&release, &settings, 300, true));
    }
}

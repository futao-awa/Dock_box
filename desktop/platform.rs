use crate::{
    model::{Item, Settings},
    render::{wide, Image},
};
use base64::Engine;
use std::{collections::HashMap, ffi::c_void, mem, path::Path, ptr, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Storage::FileSystem::*,
    System::{Com::*, LibraryLoader::*, Registry::*, Threading::*},
    UI::{Controls::Dialogs::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
};

// A successful CoInitializeEx, including S_FALSE, owns one CoUninitialize.
// RPC_E_CHANGED_MODE means the caller already owns a different apartment.
pub(crate) struct ComApartment(bool);
impl ComApartment {
    pub(crate) fn new() -> Result<Self, String> {
        let status = unsafe {
            CoInitializeEx(
                ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        if status >= 0 || status == RPC_E_CHANGED_MODE {
            Ok(Self(status >= 0))
        } else {
            Err(format!(
                "无法初始化 Windows Shell (0x{:08X})",
                status as u32
            ))
        }
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn expand_environment(value: &str) -> Result<String, String> {
    let input = wide(value);
    let mut buffer = vec![0u16; 32768];
    loop {
        let n = unsafe {
            windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(
                input.as_ptr(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
            )
        };
        if n == 0 {
            return Err(format!(
                "无法展开启动路径：{}",
                std::io::Error::last_os_error()
            ));
        }
        if n <= buffer.len() as u32 {
            return Ok(String::from_utf16_lossy(&buffer[..n as usize - 1]));
        }
        buffer.resize(n as usize, 0);
    }
}
pub fn rect(hwnd: HWND) -> RECT {
    unsafe {
        let mut r = mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        r
    }
}
pub fn contains(hwnd: HWND, p: POINT) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let r = rect(hwnd);
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}
/// A geometric hit is insufficient: another application may cover the Dock.
pub fn dock_exposed(dock: HWND, p: POINT) -> bool {
    unsafe {
        let w = WindowFromPoint(p);
        w == dock || GetAncestor(w, GA_ROOT) == dock || Desktop::is_desktop(p)
    }
}
pub fn fullscreen_foreground(dock: HWND) -> bool {
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() || w == dock || IsIconic(w) != 0 {
            return false;
        }
        let mut name = [0u16; 128];
        let n = GetClassNameW(w, name.as_mut_ptr(), 128);
        let class = String::from_utf16_lossy(&name[..n.max(0) as usize]);
        if ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&class.as_str()) {
            return false;
        }
        let mut info: MONITORINFO = mem::zeroed();
        info.cbSize = mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
            return false;
        }
        let r = rect(w);
        r.left <= info.rcMonitor.left
            && r.top <= info.rcMonitor.top
            && r.right >= info.rcMonitor.right
            && r.bottom >= info.rcMonitor.bottom
    }
}
pub fn lower_to_desktop(dock: HWND) {
    struct Search {
        dock: HWND,
        last: HWND,
    }
    unsafe extern "system" fn find(w: HWND, p: isize) -> i32 {
        let search = &mut *(p as *mut Search);
        let style = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32;
        if w == search.dock
            || IsWindowVisible(w) == 0
            || IsIconic(w) != 0
            || style & (WS_EX_TOOLWINDOW | WS_EX_TOPMOST) != 0
        {
            return 1;
        }
        let mut name = [0u16; 128];
        let n = GetClassNameW(w, name.as_mut_ptr(), 128);
        let class = String::from_utf16_lossy(&name[..n.max(0) as usize]);
        if ![
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ]
        .contains(&class.as_str())
        {
            search.last = w;
        }
        1
    }
    unsafe {
        let mut search = Search {
            dock,
            last: HWND_TOP,
        };
        EnumWindows(Some(find), &mut search as *mut _ as isize);
        SetWindowPos(
            dock,
            search.last,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}
pub fn scale(hwnd: HWND) -> f32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            1.
        } else {
            dpi as f32 / 96.
        }
    }
}
pub fn monitors() -> Vec<MONITORINFO> {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, p: isize) -> i32 {
        let out = &mut *(p as *mut Vec<MONITORINFO>);
        let mut info: MONITORINFO = mem::zeroed();
        info.cbSize = mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut info) != 0 {
            out.push(info);
        }
        1
    }
    let mut result = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(collect),
            &mut result as *mut _ as isize,
        );
    }
    result
}
pub fn show_error(owner: HWND, text: &str) {
    unsafe {
        MessageBoxW(
            owner,
            wide(text).as_ptr(),
            wide("dock_box · 操作未完成").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
pub fn confirm(owner: HWND, text: &str) -> bool {
    unsafe {
        MessageBoxW(
            owner,
            wide(text).as_ptr(),
            wide("dock_box").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub fn pick_color(owner: HWND, current: &str) -> Option<String> {
    unsafe {
        let rgb = u32::from_str_radix(current.trim_start_matches('#'), 16).unwrap_or(0xeaf3f0);
        let mut custom = [0x00ffffffu32; 16];
        let mut color: CHOOSECOLORW = mem::zeroed();
        color.lStructSize = mem::size_of::<CHOOSECOLORW>() as u32;
        color.hwndOwner = owner;
        color.rgbResult = ((rgb & 255) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 255);
        color.lpCustColors = custom.as_mut_ptr();
        color.Flags = CC_FULLOPEN | CC_RGBINIT;
        if ChooseColorW(&mut color) == 0 {
            return None;
        }
        let c = color.rgbResult;
        Some(format!(
            "#{:02x}{:02x}{:02x}",
            c & 255,
            (c >> 8) & 255,
            (c >> 16) & 255
        ))
    }
}
pub fn image_data(path: &str) -> Result<String, String> {
    use base64::Engine;
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if metadata.len() > 16 * 1024 * 1024 {
        return Err("图片不能超过 16 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let image = Image::bytes(&bytes).ok_or("无法读取图片，请选择 PNG 或 JPEG")?;
    let (w, h) = image.dimensions();
    let mut canvas = crate::render::Canvas::new(192, 192, 1.)?;
    canvas.clear(0);
    let ratio = 192. / w.max(h) as f32;
    canvas.image(
        &image,
        crate::model::Rect::new(
            (192. - w as f32 * ratio) / 2.,
            (192. - h as f32 * ratio) / 2.,
            w as f32 * ratio,
            h as f32 * ratio,
        ),
    );
    let temp = std::env::temp_dir().join(format!("dock-icon-{}.png", crate::model::new_id()));
    canvas.save_png(&temp)?;
    let read = std::fs::read(&temp);
    let _ = std::fs::remove_file(&temp);
    let data = read.map_err(|e| e.to_string())?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(data)
    ))
}
pub fn pick_file(owner: HWND, save: bool, xml: bool) -> Option<String> {
    unsafe {
        let mut buffer = [0u16; 32768];
        let mut ofn: OPENFILENAMEW = mem::zeroed();
        ofn.lStructSize = mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        let filter = wide(if xml {
            "BitDock 配置\0*.xml\0\0"
        } else if save {
            "Dock Box 配置\0*.json\0\0"
        } else {
            "应用、文件和图片\0*.exe;*.lnk;*.url;*.json;*.png;*.jpg;*.ico\0所有文件\0*.*\0\0"
        });
        ofn.lpstrFilter = filter.as_ptr();
        ofn.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let ext = wide("json");
        if save {
            ofn.lpstrDefExt = ext.as_ptr();
        }
        if (if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }) != 0
        {
            Some(String::from_utf16_lossy(
                &buffer[..buffer.iter().position(|v| *v == 0).unwrap_or(buffer.len())],
            ))
        } else {
            None
        }
    }
}
pub fn resolve(item: &Item) -> Result<(String, String, String), String> {
    let target = item.target.trim().trim_matches('"');
    if target.contains('\0')
        || item.arguments.as_deref().is_some_and(|s| s.contains('\0'))
        || item
            .working_directory
            .as_deref()
            .is_some_and(|s| s.contains('\0'))
    {
        return Err("启动路径包含无效字符".into());
    }
    let expanded = expand_environment(target)?;
    let target = if item.kind == "builtin" {
        let root = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let user = std::env::var("USERPROFILE").unwrap_or_default();
        match expanded.as_str() {
            "explorer" => format!("{root}\\explorer.exe"),
            "terminal" => format!("{root}\\System32\\cmd.exe"),
            "notepad" => format!("{root}\\System32\\notepad.exe"),
            "taskmgr" => format!("{root}\\System32\\Taskmgr.exe"),
            "recycle" => "shell:RecycleBinFolder".into(),
            "computer" => "shell:MyComputerFolder".into(),
            "windowsSettings" => "ms-settings:".into(),
            "controlpanel" => format!("{root}\\System32\\control.exe"),
            "sound" => "ms-settings:sound".into(),
            "music" => format!("{user}\\Music"),
            "pictures" => format!("{user}\\Pictures"),
            _ => return Err("未知的系统快捷操作".into()),
        }
    } else if item.kind == "url" {
        if !valid_url(&expanded) {
            return Err("请输入完整的 http / https 网址。".into());
        }
        expanded
    } else {
        let packaged = expanded.starts_with("shell:AppsFolder\\")
            && expanded.len() > "shell:AppsFolder\\".len()
            && expanded["shell:AppsFolder\\".len()..]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.!{}-".contains(c));
        if !packaged && (!Path::new(&expanded).is_absolute() || !Path::new(&expanded).exists()) {
            return Err("应用或文件夹已移动，请右键图标重新选择路径。".into());
        }
        expanded
    };
    let link = target.to_lowercase().ends_with(".lnk");
    let args = if link {
        String::new()
    } else {
        item.arguments.clone().unwrap_or_default()
    };
    let cwd = if link {
        String::new()
    } else {
        item.working_directory
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if target.to_lowercase().ends_with(".exe") {
                    Path::new(&target)
                        .parent()
                        .unwrap_or(Path::new(""))
                        .to_string_lossy()
                        .into()
                } else {
                    String::new()
                }
            })
    };
    let cwd = expand_environment(&cwd)?;
    if !cwd.is_empty() && (!Path::new(&cwd).is_absolute() || !Path::new(&cwd).is_dir()) {
        return Err("工作目录不存在，请右键图标重新选择目录。".into());
    }
    Ok((target, args, cwd))
}
pub fn valid_url(s: &str) -> bool {
    let host = if let Some(v) = s.strip_prefix("https://") {
        v
    } else if let Some(v) = s.strip_prefix("http://") {
        v
    } else {
        return false;
    };
    !host.is_empty()
        && !host.starts_with('/')
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID_SHELL_LINK: Guid = Guid {
    data1: 0x00021401,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_ISHELL_LINK_W: Guid = Guid {
    data1: 0x000214F9,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_IPERSIST_FILE: Guid = Guid {
    data1: 0x0000010B,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};

#[link(name = "ole32")]
extern "system" {
    #[link_name = "CoCreateInstance"]
    fn co_create_instance(
        clsid: *const Guid,
        outer: *mut c_void,
        context: u32,
        iid: *const Guid,
        object: *mut *mut c_void,
    ) -> i32;
}

unsafe fn com_method<T: Copy>(object: *mut c_void, index: usize) -> T {
    let vtable = *(object as *mut *const *const c_void);
    mem::transmute_copy(&*vtable.add(index))
}

unsafe fn com_release(object: *mut c_void) {
    if !object.is_null() {
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = com_method(object, 2);
        release(object);
    }
}

fn utf16_string(buffer: &[u16]) -> String {
    String::from_utf16_lossy(&buffer[..buffer.iter().position(|v| *v == 0).unwrap_or(buffer.len())])
}

fn resolve_shortcut(path: &str) -> Result<(String, String, String), String> {
    unsafe {
        let mut shell_link = ptr::null_mut();
        let status = co_create_instance(
            &CLSID_SHELL_LINK,
            ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut shell_link,
        );
        if status < 0 || shell_link.is_null() {
            return Err(format!("无法读取快捷方式 ({status:#010X})"));
        }

        let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            com_method(shell_link, 0);
        let mut persist = ptr::null_mut();
        let status = query(shell_link, &IID_IPERSIST_FILE, &mut persist);
        if status < 0 || persist.is_null() {
            com_release(shell_link);
            return Err(format!("无法读取快捷方式持久化接口 ({status:#010X})"));
        }

        let load: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32 =
            com_method(persist, 5);
        let file = wide(path);
        let status = load(persist, file.as_ptr(), 0);
        if status < 0 {
            com_release(persist);
            com_release(shell_link);
            return Err(format!("无法加载快捷方式 ({status:#010X})"));
        }

        let resolve: unsafe extern "system" fn(*mut c_void, HWND, u32) -> i32 =
            com_method(shell_link, 19);
        let _ = resolve(shell_link, ptr::null_mut(), 0x1 | 0x8 | 0x10 | 0x20);

        let get_path: unsafe extern "system" fn(
            *mut c_void,
            *mut u16,
            i32,
            *mut c_void,
            u32,
        ) -> i32 = com_method(shell_link, 3);
        let get_directory: unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32 =
            com_method(shell_link, 8);
        let get_arguments: unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32 =
            com_method(shell_link, 10);
        let mut target = vec![0u16; 32768];
        let mut cwd = vec![0u16; 32768];
        let mut args = vec![0u16; 32768];
        let path_status = get_path(
            shell_link,
            target.as_mut_ptr(),
            target.len() as i32,
            ptr::null_mut(),
            0,
        );
        let _ = get_directory(shell_link, cwd.as_mut_ptr(), cwd.len() as i32);
        let _ = get_arguments(shell_link, args.as_mut_ptr(), args.len() as i32);
        let target = utf16_string(&target);
        let cwd = utf16_string(&cwd);
        let args = utf16_string(&args);
        com_release(persist);
        com_release(shell_link);
        if path_status < 0 || target.is_empty() {
            return Err("快捷方式目标为空或已损坏".into());
        }
        Ok((target, args, cwd))
    }
}

fn launch_process(target: &str, args: &str, cwd: &str) -> Result<(), String> {
    unsafe {
        let application = wide(target);
        let mut command = wide(args);
        let directory = wide(cwd);
        let mut startup: STARTUPINFOW = mem::zeroed();
        startup.cb = mem::size_of::<STARTUPINFOW>() as u32;
        startup.dwFlags = STARTF_USESHOWWINDOW;
        startup.wShowWindow = SW_SHOWNORMAL as u16;
        let mut process: PROCESS_INFORMATION = mem::zeroed();
        if CreateProcessW(
            application.as_ptr(),
            if args.is_empty() {
                ptr::null_mut()
            } else {
                command.as_mut_ptr()
            },
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            0,
            ptr::null_mut(),
            if cwd.is_empty() {
                ptr::null()
            } else {
                directory.as_ptr()
            },
            &startup,
            &mut process,
        ) == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
        Ok(())
    }
}

fn shell_execute(target: &str, args: &str, cwd: &str) -> Result<(), String> {
    unsafe {
        let t = wide(target);
        let a = wide(args);
        let c = wide(cwd);
        let verb = wide("open");
        let mut info: SHELLEXECUTEINFOW = mem::zeroed();
        info.cbSize = mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = t.as_ptr();
        info.lpParameters = if args.is_empty() {
            ptr::null()
        } else {
            a.as_ptr()
        };
        info.lpDirectory = if cwd.is_empty() {
            ptr::null()
        } else {
            c.as_ptr()
        };
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(())
        }
    }
}

pub fn launch(item: &Item) -> Result<(), String> {
    let (target, args, cwd) = resolve(item)?;
    let _com = ComApartment::new()?;
    if target.to_ascii_lowercase().ends_with(".lnk") {
        let (shortcut_target, shortcut_args, shortcut_cwd) = resolve_shortcut(&target)?;
        if Path::new(&shortcut_target)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            launch_process(&shortcut_target, &shortcut_args, &shortcut_cwd)
        } else {
            shell_execute(&shortcut_target, &shortcut_args, &shortcut_cwd)
        }
    } else {
        shell_execute(&target, &args, &cwd)
    }
}
pub fn icon(item: &Item) -> Option<Image> {
    icon_sized(item, 192)
}
pub fn icon_sized(item: &Item, limit: u32) -> Option<Image> {
    if item.icon_source == "glyph" {
        return None;
    }
    if let Some(data) = &item.icon {
        if let Some((_, encoded)) = data.split_once(',') {
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) {
                if let Some(image) = Image::bytes_sized(&bytes, limit) {
                    return Some(image);
                }
            }
        }
    }
    if item.kind == "group"
        || item.kind == "url"
        || item.kind == "separator"
        || item.kind == "builtin" && item.target == "sound"
    {
        return None;
    }
    let target = resolve(item).ok()?.0;
    let _com = ComApartment::new().ok()?;
    unsafe {
        let path = wide(&target);
        let mut pidl = ptr::null_mut();
        let namespace = target.starts_with("shell:");
        if namespace
            && (SHParseDisplayName(
                path.as_ptr(),
                ptr::null_mut(),
                &mut pidl,
                0,
                ptr::null_mut(),
            ) < 0
                || pidl.is_null())
        {
            CoTaskMemFree(pidl);
            return None;
        }
        let mut info: SHFILEINFOW = mem::zeroed();
        let result = SHGetFileInfoW(
            if namespace {
                pidl as *const u16
            } else {
                path.as_ptr()
            },
            0,
            &mut info,
            mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | if namespace { SHGFI_PIDL } else { 0 },
        );
        CoTaskMemFree(pidl);
        if !info.hIcon.is_null() {
            let image = if result != 0 {
                Image::icon(info.hIcon)
            } else {
                None
            };
            DestroyIcon(info.hIcon);
            image
        } else {
            None
        }
    }
}
#[link(name = "shell32")]
extern "system" {
    // ITEMIDLIST is opaque here, avoiding an otherwise unnecessary
    // Win32_UI_Shell_Common feature just to hold and release the PIDL.
    fn SHParseDisplayName(
        name: *const u16,
        context: *mut c_void,
        pidl: *mut *mut c_void,
        attributes: u32,
        result_attributes: *mut u32,
    ) -> i32;
}
pub fn startup(enabled: bool) -> Result<(), String> {
    // Resolve before opening the registry key so an error cannot leak HKEY.
    let value = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Some(wide(&format!("\"{}\" --autostart", exe.display())))
    } else {
        None
    };
    unsafe {
        let mut key = ptr::null_mut();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run").as_ptr(),
            0,
            ptr::null(),
            0,
            KEY_SET_VALUE,
            ptr::null(),
            &mut key,
            ptr::null_mut(),
        );
        if status != 0 {
            return Err(format!("无法更新启动项 ({status})"));
        }
        let name = wide("dock_box");
        let result = if let Some(value) = value {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr() as *const u8,
                (value.len() * 2) as u32,
            )
        } else {
            let r = RegDeleteValueW(key, name.as_ptr());
            if r == ERROR_FILE_NOT_FOUND {
                0
            } else {
                r
            }
        };
        RegCloseKey(key);
        if result == 0 {
            Ok(())
        } else {
            Err(format!("无法更新启动项 ({result})"))
        }
    }
}
pub struct Desktop {
    original: Option<bool>,
    changed: bool,
    pub taskbars: HashMap<isize, i32>,
    accents: HashMap<isize, Accent>,
}
impl Desktop {
    pub fn new() -> Self {
        Self {
            original: None,
            changed: false,
            taskbars: HashMap::new(),
            accents: HashMap::new(),
        }
    }
    pub fn list() -> HWND {
        unsafe extern "system" fn find(w: HWND, p: isize) -> i32 {
            let view = FindWindowExW(
                w,
                ptr::null_mut(),
                wide("SHELLDLL_DefView").as_ptr(),
                ptr::null(),
            );
            if !view.is_null() {
                let list = FindWindowExW(
                    view,
                    ptr::null_mut(),
                    wide("SysListView32").as_ptr(),
                    ptr::null(),
                );
                if !list.is_null() {
                    *(p as *mut HWND) = list;
                    return 0;
                }
            }
            1
        }
        let mut result = ptr::null_mut();
        unsafe {
            EnumWindows(Some(find), &mut result as *mut _ as isize);
        }
        result
    }
    pub fn set_icons(&mut self, visible: bool) {
        unsafe {
            let list = Self::list();
            if list.is_null() {
                return;
            }
            let old = IsWindowVisible(list) != 0;
            let original = *self.original.get_or_insert(old);
            if old != visible {
                ShowWindow(list, if visible { SW_SHOWNA } else { SW_HIDE });
            }
            // ShowWindow returns the previous visibility, not success.
            self.changed = (IsWindowVisible(list) != 0) != original;
        }
    }
    pub fn toggle(&mut self) -> bool {
        let list = Self::list();
        if list.is_null() {
            return false;
        }
        let visible = unsafe { IsWindowVisible(list) == 0 };
        self.set_icons(visible);
        unsafe { IsWindow(list) != 0 && IsWindowVisible(list) == 0 }
    }
    pub fn is_desktop(p: POINT) -> bool {
        unsafe {
            let w = WindowFromPoint(p);
            let mut name = [0u16; 128];
            let n = GetClassNameW(w, name.as_mut_ptr(), 128);
            if n <= 0 {
                return false;
            }
            let cls = String::from_utf16_lossy(&name[..n as usize]);
            ["Progman", "WorkerW", "SHELLDLL_DefView"].contains(&cls.as_str())
                || cls == "SysListView32" && w == Self::list()
        }
    }
    pub fn blank_desktop(p: POINT) -> bool {
        if !Self::is_desktop(p) {
            return false;
        }
        unsafe {
            let w = WindowFromPoint(p);
            let list = Self::list();
            // Run after the shell processes the press: an icon click leaves a
            // selected item; a blank-desktop click clears the selection.
            w != list || SendMessageW(list, 0x1000 + 50, 0, 0) == 0
        }
    }
    pub fn restore(&mut self) {
        if self.changed {
            if let Some(v) = self.original {
                self.set_icons(v);
            }
        }
        if !self.changed {
            self.original = None;
        }
        self.restore_taskbars();
    }
    pub fn restore_taskbars(&mut self) {
        self.taskbars.retain(|window, backdrop| {
            unsafe {
                let w = *window as HWND;
                if IsWindow(w) == 0 {
                    self.accents.remove(window);
                    return false;
                }
                let accent = self.accents.get(window).copied().unwrap_or_default();
                let accent_ok = apply_accent(w, &accent);
                // Older Windows versions do not implement attribute 38.
                let backdrop_ok = *backdrop == -1 || dwm_set(w, 38, *backdrop);
                let restored =
                    accent_ok && backdrop_ok && PostMessageW(w, WM_THEMECHANGED, 0, 0) != 0;
                if restored {
                    self.accents.remove(window);
                }
                !restored
            }
        });
    }
    pub fn apply(&mut self, s: &Settings) {
        self.set_icons(!s.hide_desktop_icons);
        if s.taskbar_style == "system" {
            self.restore_taskbars();
            return;
        }
        if composition_api().set.is_none() {
            return;
        }
        unsafe extern "system" fn find(w: HWND, p: isize) -> i32 {
            let out = &mut *(p as *mut Vec<HWND>);
            let mut name = [0u16; 128];
            let n = GetClassNameW(w, name.as_mut_ptr(), 128);
            let cls = String::from_utf16_lossy(&name[..n as usize]);
            if cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd" {
                out.push(w);
            }
            1
        }
        let mut bars = Vec::new();
        unsafe {
            EnumWindows(Some(find), &mut bars as *mut _ as isize);
        }
        for w in bars {
            unsafe {
                if !self.taskbars.contains_key(&(w as isize)) {
                    if let Some(accent) = get_accent(w) {
                        self.accents.insert(w as isize, accent);
                    }
                    let mut v = 0;
                    let status = DwmGetWindowAttribute(
                        w,
                        38,
                        &mut v as *mut _ as *mut c_void,
                        mem::size_of_val(&v) as u32,
                    );
                    self.taskbars
                        .insert(w as isize, if status >= 0 { v } else { -1 });
                }
                if self.taskbars[&(w as isize)] != -1 {
                    dwm_set(w, 38, 1);
                }
                if !apply_accent(w, &taskbar_accent(s)) {
                    self.restore_taskbars();
                    break;
                }
            }
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        self.restore();
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Accent {
    state: i32,
    flags: i32,
    color: u32,
    animation: i32,
}
fn taskbar_accent(s: &Settings) -> Accent {
    let rgb = u32::from_str_radix(s.taskbar_color.trim_start_matches('#'), 16).unwrap_or(0x303044);
    // All-zero gradient is treated as an unspecified system accent on some
    // Windows 10 builds. A neutral alpha of 1 avoids the blue fallback.
    let alpha = (s.taskbar_opacity * 2.55).round().clamp(1., 255.) as u32;
    let color = if s.taskbar_style == "transparent" {
        0x01000000
    } else {
        alpha << 24 | (rgb & 255) << 16 | rgb & 0xff00 | (rgb >> 16) & 255
    };
    Accent {
        state: if s.taskbar_style == "blur" {
            if s.taskbar_blur == "acrylic" {
                4
            } else {
                3
            }
        } else {
            2
        },
        flags: (if s.taskbar_style == "blur" && s.taskbar_blur == "acrylic" {
            0
        } else {
            2
        }) | if s.taskbar_border { 0x1e0 } else { 0 },
        color,
        animation: 0,
    }
}
#[repr(C)]
struct Composition {
    attribute: i32,
    data: *mut c_void,
    size: usize,
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(w: HWND, a: u32, v: *const c_void, size: u32) -> i32;
    fn DwmGetWindowAttribute(w: HWND, a: u32, v: *mut c_void, size: u32) -> i32;
}
pub unsafe fn dwm_set(w: HWND, a: u32, v: i32) -> bool {
    DwmSetWindowAttribute(
        w,
        a,
        &v as *const _ as *const c_void,
        mem::size_of_val(&v) as u32,
    ) >= 0
}
type CompositionFn = unsafe extern "system" fn(HWND, *mut Composition) -> BOOL;
struct CompositionApi {
    set: Option<CompositionFn>,
    get: Option<CompositionFn>,
}
fn composition_api() -> &'static CompositionApi {
    static API: OnceLock<CompositionApi> = OnceLock::new();
    API.get_or_init(|| unsafe {
        // user32 is already an imported DLL, so its module and these function
        // pointers remain valid for the lifetime of the process.
        let module = GetModuleHandleW(wide("user32.dll").as_ptr());
        let load = |name: &[u8]| {
            if module.is_null() {
                None
            } else {
                GetProcAddress(module, name.as_ptr()).map(|proc| {
                    mem::transmute::<unsafe extern "system" fn() -> isize, CompositionFn>(proc)
                })
            }
        };
        CompositionApi {
            set: load(b"SetWindowCompositionAttribute\0"),
            get: load(b"GetWindowCompositionAttribute\0"),
        }
    })
}
unsafe fn get_accent(w: HWND) -> Option<Accent> {
    let get = composition_api().get?;
    let mut accent = Accent::default();
    let mut data = Composition {
        attribute: 19, // WCA_ACCENT_POLICY
        data: &mut accent as *mut _ as *mut c_void,
        size: mem::size_of::<Accent>(),
    };
    (get(w, &mut data) != 0).then_some(accent)
}
unsafe fn apply_accent(w: HWND, accent: &Accent) -> bool {
    let Some(set) = composition_api().set else {
        return false;
    };
    let mut accent = *accent;
    let mut data = Composition {
        attribute: 19, // WCA_ACCENT_POLICY
        data: &mut accent as *mut _ as *mut c_void,
        size: mem::size_of::<Accent>(),
    };
    set(w, &mut data) != 0
}
#[cfg(test)]
unsafe fn set_accent(w: HWND, state: i32, color: u32) -> bool {
    apply_accent(
        w,
        &Accent {
            state,
            color,
            ..Accent::default()
        },
    )
}
pub fn drives() -> Vec<Item> {
    let mut items = Vec::new();
    unsafe {
        let mask = GetLogicalDrives();
        for n in 0..26 {
            if mask & (1 << n) == 0 {
                continue;
            }
            let path = format!("{}:\\", (b'A' + n) as char);
            const DRIVE_REMOVABLE: u32 = 2;
            if GetDriveTypeW(wide(&path).as_ptr()) == DRIVE_REMOVABLE {
                items.push(Item {
                    id: format!("usb-{n}"),
                    name: format!("可移动磁盘 ({})", &path[..2]),
                    kind: "folder".into(),
                    target: path,
                    glyph: "files".into(),
                    ..Item::default()
                });
            }
        }
    }
    items
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_taskbar_never_inherits_user_tint() {
        let mut s = Settings::default();
        s.taskbar_style = "transparent".into();
        s.taskbar_color = "#0000ff".into();
        s.taskbar_opacity = 100.;
        let p = taskbar_accent(&s);
        assert_eq!(p.state, 2);
        assert_eq!(p.color, 0x01000000);
        s.taskbar_style = "blur".into();
        s.taskbar_color = "#123456".into();
        s.taskbar_opacity = 50.;
        let p = taskbar_accent(&s);
        assert_eq!(p.state, 3);
        assert_eq!(p.color & 0xffffff, 0x563412);
        s.taskbar_blur = "acrylic".into();
        assert_eq!(taskbar_accent(&s).state, 4);
    }
    #[test]
    fn reject_active_url_schemes() {
        assert!(valid_url("https://github.com/test"));
        assert!(!valid_url("javascript:alert(1)"));
        assert!(!valid_url("http:///"));
        assert!(!valid_url("https://"));
    }
    #[test]
    fn missing_executable_is_actionable() {
        let i = Item {
            target: "C:\\dock-box-missing-file.exe".into(),
            ..Item::default()
        };
        assert!(resolve(&i).unwrap_err().contains("右键"));
    }
    #[test]
    fn reject_truncated_shell_arguments() {
        for (arguments, working_directory) in [
            (Some("safe\0ignored".into()), None),
            (None, Some("C:\\Windows\0ignored".into())),
        ] {
            let item = Item {
                kind: "builtin".into(),
                target: "computer".into(),
                arguments,
                working_directory,
                ..Item::default()
            };
            assert!(resolve(&item).unwrap_err().contains("无效字符"));
        }
    }
    #[test]
    fn reject_empty_packaged_app_and_missing_working_directory() {
        let mut item = Item {
            target: "shell:AppsFolder\\".into(),
            ..Item::default()
        };
        assert!(resolve(&item).is_err());
        item.kind = "builtin".into();
        item.target = "computer".into();
        item.working_directory = Some("relative-directory".into());
        assert!(resolve(&item).unwrap_err().contains("工作目录"));
    }
    #[test]
    fn com_initialization_is_balanced() {
        // Run on a fresh thread so the test runner cannot own its apartment.
        std::thread::spawn(|| unsafe {
            {
                let _first = ComApartment::new().unwrap();
                let _second = ComApartment::new().unwrap();
            }
            assert_eq!(
                CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32),
                S_OK
            );
            {
                let existing = ComApartment::new().unwrap();
                assert!(!existing.0);
            }
            assert_eq!(
                CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32),
                S_FALSE
            );
            CoUninitialize();
            CoUninitialize();
        })
        .join()
        .unwrap();
    }
    #[test]
    fn shell_namespace_icons_are_loaded() {
        let _engine = crate::render::Engine::start().unwrap();
        for target in ["computer", "recycle"] {
            let item = Item {
                kind: "builtin".into(),
                target: target.into(),
                ..Item::default()
            };
            assert!(icon(&item).is_some(), "no icon for {target}");
        }
    }
    #[test]
    fn drives_only_include_removable_media() {
        for drive in drives() {
            assert_eq!(unsafe { GetDriveTypeW(wide(&drive.target).as_ptr()) }, 2);
        }
    }
    #[test]
    fn accent_and_restore_use_a_private_window() {
        unsafe {
            let window = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                ptr::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            assert!(!window.is_null(), "{}", std::io::Error::last_os_error());
            let original = get_accent(window).unwrap_or_default();
            let applied = set_accent(window, 2, 0x80443322);
            if applied {
                let mut desktop = Desktop::new();
                desktop.taskbars.insert(window as isize, -1);
                desktop.accents.insert(window as isize, original);
                desktop.restore_taskbars();
                assert!(desktop.taskbars.is_empty());
                assert!(desktop.accents.is_empty());
                if let Some(restored) = get_accent(window) {
                    assert_eq!(restored.state, original.state);
                    assert_eq!(restored.color, original.color);
                }
            }
            DestroyWindow(window);
            assert!(
                applied,
                "SetWindowCompositionAttribute failed on a private window"
            );
        }
    }
    #[test]
    fn embedded_manifest_and_icon_are_present() {
        unsafe {
            let module = GetModuleHandleW(ptr::null());
            let manifest = FindResourceW(module, 1usize as *const u16, 24usize as *const u16);
            assert!(!manifest.is_null(), "RT_MANIFEST/1 was not embedded");
            let resource = LoadResource(module, manifest);
            assert!(!resource.is_null());
            let data = LockResource(resource);
            assert!(!data.is_null());
            let bytes = std::slice::from_raw_parts(
                data as *const u8,
                SizeofResource(module, manifest) as usize,
            );
            assert_eq!(bytes, include_bytes!("app.manifest"));
            assert!(
                !FindResourceW(module, 1usize as *const u16, 14usize as *const u16).is_null(),
                "RT_GROUP_ICON/1 was not embedded"
            );
        }
    }
}

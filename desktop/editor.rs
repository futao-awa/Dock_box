use crate::{
    model::{color_valid, Item, Rect},
    platform,
    render::{wide, Canvas, Image},
};
use std::{mem, ptr};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::*,
    UI::{Controls::DRAWITEMSTRUCT, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const CLASS: &str = "DockBox.Rust.ItemEditor.v2";
const KINDS: [(&str, &str); 6] = [
    ("app", "应用 / 快捷方式"),
    ("folder", "文件夹"),
    ("url", "网址"),
    ("builtin", "系统操作"),
    ("group", "应用分类"),
    ("separator", "分隔线"),
];
struct State {
    original: Item,
    result: Option<Item>,
    fields: [HWND; 6],
    kind: HWND,
    preset: HWND,
    builtin: HWND,
    advanced: bool,
    scale: f32,
    preview: Option<Image>,
    canvas: Option<Canvas>,
    background: HBRUSH,
    field_brush: HBRUSH,
}
unsafe fn text(w: HWND) -> String {
    let n = GetWindowTextLengthW(w).max(0) as usize;
    let mut out = vec![0u16; n + 1];
    GetWindowTextW(w, out.as_mut_ptr(), out.len() as i32);
    String::from_utf16_lossy(&out[..n])
}
const GLYPHS: [(&str, &str); 8] = [
    ("box", "应用"),
    ("folder", "文件夹"),
    ("files", "文件"),
    ("globe", "网页"),
    ("code", "代码"),
    ("music", "音乐"),
    ("image", "图片"),
    ("game", "游戏"),
];
const BUILTINS: [(&str, &str); 10] = [
    ("explorer", "文件资源管理器"),
    ("terminal", "终端"),
    ("notepad", "记事本"),
    ("recycle", "回收站"),
    ("settings", "控制中心"),
    ("sound", "音量调节"),
    ("pictures", "图片文件夹"),
    ("music", "音乐文件夹"),
    ("taskmgr", "任务管理器"),
    ("windowsSettings", "Windows 设置"),
];
unsafe fn refresh_preview(w: HWND, s: &mut State) {
    let mut item = s.original.clone();
    item.target = text(s.fields[1]);
    let index = SendMessageW(s.kind, CB_GETCURSEL, 0, 0).clamp(0, 5) as usize;
    item.kind = KINDS[index].0.into();
    s.preview = platform::icon(&item);
    ShowWindow(
        s.builtin,
        if item.kind == "builtin" {
            SW_SHOW
        } else {
            SW_HIDE
        },
    );
    InvalidateRect(w, ptr::null(), 0);
}
unsafe fn save(w: HWND, s: &mut State) {
    let mut item = s.original.clone();
    item.name = text(s.fields[0]).trim().to_string();
    let index = SendMessageW(s.kind, CB_GETCURSEL, 0, 0).clamp(0, 5) as usize;
    item.kind = KINDS[index].0.into();
    item.target = text(s.fields[1]).trim().trim_matches('"').into();
    let args = text(s.fields[2]);
    let cwd = text(s.fields[3]);
    item.arguments = (!args.is_empty()).then_some(args);
    item.working_directory = (!cwd.is_empty()).then_some(cwd);
    item.color = text(s.fields[4]);
    item.glyph = text(s.fields[5]);
    let error = if item.name.is_empty() {
        Some("请输入入口名称")
    } else if item.name.chars().count() > 80 {
        Some("入口名称最多 80 个字符")
    } else if !color_valid(&item.color) {
        Some("颜色格式应为 #739DAD")
    } else if ["app", "folder", "url", "builtin"].contains(&item.kind.as_str())
        && item.target.is_empty()
    {
        Some("请选择路径或输入网址 / 系统操作")
    } else if item.kind == "url" && !platform::valid_url(&item.target) {
        Some("网址需要以 http:// 或 https:// 开头")
    } else {
        None
    };
    if let Some(e) = error {
        platform::show_error(w, e);
        return;
    }
    if item.kind == "group" {
        item.children.get_or_insert_with(Vec::new);
    } else if item.children.as_ref().is_some_and(|c| !c.is_empty()) {
        platform::show_error(w, "请先把分类中的应用移出，再更改分类类型");
        return;
    } else {
        item.children = None;
    }
    s.result = Some(item);
    DestroyWindow(w);
}
unsafe extern "system" fn proc(w: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_CLOSE => {
            DestroyWindow(w);
            return 0;
        }
        WM_COMMAND => {
            let id = a & 0xffff;
            if id == IDCANCEL as usize {
                DestroyWindow(w);
                return 0;
            }
            let state = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut State;
            if !state.is_null() {
                match id {
                    1 => save(w, &mut *state),
                    3 => {
                        if let Some(path) = platform::pick_file(w, false, false) {
                            SetWindowTextW((*state).fields[1], wide(&path).as_ptr());
                            if text((*state).fields[0]) == "新入口" {
                                let name = std::path::Path::new(&path)
                                    .file_stem()
                                    .unwrap_or_default()
                                    .to_string_lossy();
                                SetWindowTextW((*state).fields[0], wide(&name).as_ptr());
                            }
                        }
                        refresh_preview(w, &mut *state);
                    }
                    4 => {
                        (*state).original.icon = None;
                        (*state).original.icon_source = "auto".into();
                        refresh_preview(w, &mut *state);
                    }
                    5 => {
                        if let Some(path) = platform::pick_file(w, false, false) {
                            match platform::image_data(&path) {
                                Ok(icon) => {
                                    (*state).original.icon = Some(icon);
                                    (*state).original.icon_source = "custom".into();
                                    refresh_preview(w, &mut *state);
                                }
                                Err(e) => platform::show_error(w, &e),
                            }
                        }
                    }
                    6 => {
                        if let Some(color) = platform::pick_color(w, &text((*state).fields[4])) {
                            SetWindowTextW((*state).fields[4], wide(&color).as_ptr());
                            InvalidateRect(w, ptr::null(), 0);
                        }
                    }
                    7 => {
                        let s = &mut *state;
                        s.advanced = !s.advanced;
                        for field in &s.fields[2..4] {
                            ShowWindow(*field, if s.advanced { SW_SHOW } else { SW_HIDE });
                        }
                        SetWindowTextW(
                            GetDlgItem(w, 7),
                            wide(if s.advanced {
                                "收起启动选项"
                            } else {
                                "高级启动选项"
                            })
                            .as_ptr(),
                        );
                        InvalidateRect(w, ptr::null(), 0);
                    }
                    121 if a >> 16 == CBN_SELCHANGE as usize => {
                        let s = &mut *state;
                        let index = SendMessageW(s.preset, CB_GETCURSEL, 0, 0).clamp(0, 7) as usize;
                        s.original.icon = None;
                        s.original.icon_source = "glyph".into();
                        s.preview = None;
                        SetWindowTextW(s.fields[5], wide(GLYPHS[index].0).as_ptr());
                        InvalidateRect(w, ptr::null(), 0);
                    }
                    122 if a >> 16 == CBN_SELCHANGE as usize => {
                        let s = &mut *state;
                        let index =
                            SendMessageW(s.builtin, CB_GETCURSEL, 0, 0).clamp(0, 9) as usize;
                        SetWindowTextW(s.fields[1], wide(BUILTINS[index].0).as_ptr());
                        refresh_preview(w, s);
                    }
                    120 if a >> 16 == CBN_SELCHANGE as usize => refresh_preview(w, &mut *state),
                    101 if a >> 16 == 0x0200 => refresh_preview(w, &mut *state),
                    _ => {}
                }
            }
            return 0;
        }
        WM_NCHITTEST => {
            let x = (b as u16 as i16) as i32;
            let y = ((b >> 16) as u16 as i16) as i32;
            let r = platform::rect(w);
            let state = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut State;
            let scale = if state.is_null() {
                platform::scale(w)
            } else {
                (*state).scale
            };
            if y - r.top < (78. * scale) as i32 && x - r.left < (630. * scale) as i32 {
                return HTCAPTION as isize;
            }
        }
        WM_ERASEBKGND => return 1,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let state = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut State;
            if !state.is_null() {
                SetTextColor(a as HDC, 0x003b3935);
                SetBkMode(a as HDC, TRANSPARENT as i32);
                SetBkColor(
                    a as HDC,
                    if m == WM_CTLCOLORSTATIC {
                        0x00e6e9e8
                    } else {
                        0x00f0f5f4
                    },
                );
                return if m == WM_CTLCOLORSTATIC {
                    (*state).background
                } else {
                    (*state).field_brush
                } as isize;
            }
        }
        WM_DRAWITEM => {
            let draw = &*(b as *const DRAWITEMSTRUCT);
            let mut r: RECT = mem::zeroed();
            GetClientRect(draw.hwndItem, &mut r);
            let state = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut State;
            let scale = if state.is_null() {
                platform::scale(w)
            } else {
                (*state).scale
            };
            if let Ok(mut canvas) = Canvas::new(r.right.max(1), r.bottom.max(1), scale) {
                let rw = r.right as f32 / scale;
                let rh = r.bottom as f32 / scale;
                let pressed = draw.itemState & 1 != 0;
                let focused = draw.itemState & 0x10 != 0;
                let primary = draw.CtlID == 1;
                canvas.clear(0xffe8e9e6);
                canvas.round(
                    Rect::new(1., 1., rw - 2., rh - 2.),
                    10.,
                    if primary {
                        if pressed {
                            0xff9ddacc
                        } else {
                            0xffb7eee1
                        }
                    } else {
                        if pressed {
                            0xffdce2d9
                        } else {
                            0xffffffff
                        }
                    },
                );
                if focused {
                    canvas.stroke_round(Rect::new(1., 1., rw - 2., rh - 2.), 10., 1.5, 0xff4f9a8e);
                }
                canvas.text(
                    &text(draw.hwndItem),
                    Rect::new(6., (rh - 20.) / 2., rw - 12., 24.),
                    13.,
                    0xff35393b,
                    primary,
                    1,
                );
                BitBlt(draw.hDC, 0, 0, r.right, r.bottom, canvas.dc, 0, 0, SRCCOPY);
            }
            return 1;
        }
        WM_PAINT => {
            let mut ps = mem::zeroed();
            BeginPaint(w, &mut ps);
            let state = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut State;
            if !state.is_null() {
                if let Some(c) = &mut (*state).canvas {
                    c.clear(0xffe8e9e6);
                    c.round(Rect::new(16., 84., 658., 552.), 18., 0xffffffff);
                    c.text(
                        "编辑入口",
                        Rect::new(28., 24., 450., 32.),
                        23.,
                        0xff35393b,
                        true,
                        0,
                    );
                    c.text(
                        "为常用应用设置名称、路径与启动方式",
                        Rect::new(29., 59., 565., 20.),
                        12.,
                        0xff878b8c,
                        false,
                        0,
                    );
                    let advanced = (*state).advanced;
                    for (label, x, y, width) in [
                        ("入口名称", 28., 111., 618.),
                        ("入口类型", 28., 184., 618.),
                        ("路径 / 网址", 28., 257., 510.),
                    ] {
                        c.text(
                            label,
                            Rect::new(x, y - 21., width, 22.),
                            12.,
                            0xff747d75,
                            false,
                            0,
                        );
                        c.round(Rect::new(x, y, width, 39.), 9., 0xfff4f5f0);
                        c.stroke_round(Rect::new(x, y, width, 39.), 9., 1., 0xffdaded4);
                    }
                    c.text(
                        "图标外观",
                        Rect::new(28., 324., 300., 22.),
                        13.,
                        0xff35393b,
                        true,
                        0,
                    );
                    c.round(Rect::new(28., 354., 86., 86.), 18., 0xffeef1ec);
                    if let Some(image) = &(*state).preview {
                        let (iw, ih) = image.dimensions();
                        let ratio = 64. / iw.max(ih) as f32;
                        c.image(
                            image,
                            Rect::new(
                                39. + (64. - iw as f32 * ratio) / 2.,
                                365. + (64. - ih as f32 * ratio) / 2.,
                                iw as f32 * ratio,
                                ih as f32 * ratio,
                            ),
                        );
                    } else {
                        c.round(
                            Rect::new(39., 365., 64., 64.),
                            14.,
                            crate::render::argb(&text((*state).fields[4]), 255),
                        );
                        let mut item = (*state).original.clone();
                        item.glyph = text((*state).fields[5]);
                        c.glyph(
                            crate::ui::glyph(&item),
                            Rect::new(39., 380., 64., 40.),
                            32.,
                            0xffffffff,
                        );
                    }
                    c.text(
                        "预览",
                        Rect::new(28., 447., 86., 20.),
                        11.,
                        0xff878b8c,
                        false,
                        1,
                    );
                    c.text(
                        "内置图案",
                        Rect::new(134., 411., 90., 24.),
                        12.,
                        0xff747d75,
                        false,
                        0,
                    );
                    c.circle(
                        Rect::new(600., 411., 22., 22.),
                        crate::render::argb(&text((*state).fields[4]), 255),
                    );
                    c.text(
                        "应用图标会自动从所选程序提取；上传图片会替换当前图标。",
                        Rect::new(134., 447., 504., 40.),
                        11.,
                        0xff878b8c,
                        false,
                        0,
                    );
                    if advanced {
                        for (label, x, y, width) in [
                            ("启动参数（可留空）", 28., 548., 294.),
                            ("工作目录（可留空）", 352., 548., 294.),
                        ] {
                            c.text(
                                label,
                                Rect::new(x, y - 22., width, 22.),
                                12.,
                                0xff747d75,
                                false,
                                0,
                            );
                            c.round(Rect::new(x, y, width, 39.), 9., 0xfff4f5f0);
                        }
                        c.text(
                            "参数示例：--profile Default；工作目录是应用启动时所在的文件夹。",
                            Rect::new(28., 599., 618., 24.),
                            11.,
                            0xff878b8c,
                            false,
                            0,
                        );
                    }
                    c.text(
                        "保存后立即更新 Dock",
                        Rect::new(28., 661., 330., 23.),
                        12.,
                        0xff878b8c,
                        false,
                        0,
                    );
                    c.present(w, false);
                }
            }
            EndPaint(w, &ps);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(w, m, a, b)
}
unsafe fn control(
    parent: HWND,
    class: &str,
    label: &str,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    style: u32,
    font: HFONT,
    scale: f32,
) -> HWND {
    let hwnd = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(label).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        (x as f32 * scale) as i32,
        (y as f32 * scale) as i32,
        (w as f32 * scale) as i32,
        (h as f32 * scale) as i32,
        parent,
        id as HMENU,
        GetModuleHandleW(ptr::null()),
        ptr::null(),
    );
    SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    hwnd
}
pub fn edit(owner: HWND, item: &Item) -> Option<Item> {
    unsafe {
        let scale = platform::scale(owner);
        let class_name = wide(CLASS);
        let class = WNDCLASSEXW {
            cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(ptr::null()),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszClassName: class_name.as_ptr(),
            ..mem::zeroed()
        };
        RegisterClassExW(&class);
        let outer = platform::rect(owner);
        let monitor = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = mem::zeroed();
        info.cbSize = mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut info);
        let scale = scale
            .min((info.rcWork.right - info.rcWork.left) as f32 / 690.)
            .min((info.rcWork.bottom - info.rcWork.top) as f32 / 714.);
        let width = (690. * scale) as i32;
        let height = (714. * scale) as i32;
        let x = (outer.left + (outer.right - outer.left - width) / 2).clamp(
            info.rcWork.left,
            (info.rcWork.right - width).max(info.rcWork.left),
        );
        let y = (outer.top + (outer.bottom - outer.top - height) / 2).clamp(
            info.rcWork.top,
            (info.rcWork.bottom - height).max(info.rcWork.top),
        );
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
            class_name.as_ptr(),
            wide("dock_box · 编辑入口").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            owner,
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        );
        if hwnd.is_null() {
            platform::show_error(owner, "无法打开编辑窗口");
            return None;
        }
        let font = CreateFontW(
            -(14. * scale) as i32,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            DEFAULT_QUALITY as u32,
            DEFAULT_PITCH as u32,
            wide("Microsoft YaHei UI").as_ptr(),
        );
        let mut state = Box::new(State {
            original: item.clone(),
            result: None,
            fields: [ptr::null_mut(); 6],
            kind: ptr::null_mut(),
            preset: ptr::null_mut(),
            builtin: ptr::null_mut(),
            advanced: false,
            scale,
            preview: platform::icon(item),
            canvas: Canvas::new(width, height, scale).ok(),
            background: CreateSolidBrush(0x00e6e9e8),
            field_brush: CreateSolidBrush(0x00f0f5f4),
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *state as *mut _ as isize);
        let field_style = WS_TABSTOP | ES_AUTOHSCROLL as u32;
        for (i, (value, x, y, width)) in [
            (item.name.as_str(), 28, 111, 618),
            (item.target.as_str(), 28, 257, 510),
            (item.arguments.as_deref().unwrap_or(""), 28, 548, 294),
            (
                item.working_directory.as_deref().unwrap_or(""),
                352,
                548,
                294,
            ),
            (item.color.as_str(), 28, 403, 294),
            (item.glyph.as_str(), 352, 403, 294),
        ]
        .iter()
        .enumerate()
        {
            state.fields[i] = control(
                hwnd,
                "EDIT",
                value,
                100 + i,
                x + 10,
                y + 10,
                width - 20,
                23,
                field_style,
                font,
                scale,
            );
            SendMessageW(state.fields[i], 0x00c5, if i == 0 { 80 } else { 2048 }, 0);
        }
        state.kind = control(
            hwnd,
            "COMBOBOX",
            "",
            120,
            38,
            192,
            272,
            210,
            WS_TABSTOP | CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
            font,
            scale,
        );
        for (_, label) in KINDS {
            SendMessageW(state.kind, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
        }
        let selected = KINDS
            .iter()
            .position(|(kind, _)| *kind == item.kind)
            .unwrap_or(0);
        SendMessageW(state.kind, CB_SETCURSEL, selected, 0);
        control(
            hwnd,
            "BUTTON",
            "浏览…",
            3,
            552,
            257,
            94,
            39,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            font,
            scale,
        );
        control(
            hwnd,
            "BUTTON",
            "取消",
            2,
            434,
            648,
            100,
            40,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            font,
            scale,
        );
        control(
            hwnd,
            "BUTTON",
            "保存",
            1,
            546,
            648,
            100,
            40,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            font,
            scale,
        );
        control(
            hwnd,
            "BUTTON",
            "×",
            2,
            642,
            20,
            30,
            30,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            font,
            scale,
        );
        for i in 2..6 {
            ShowWindow(state.fields[i], SW_HIDE);
        }
        for (id, label, x, y, width) in [
            (4, "使用应用图标", 134, 358, 160),
            (5, "上传图片…", 306, 358, 150),
            (6, "背景颜色…", 468, 358, 166),
            (7, "高级启动选项", 28, 482, 180),
        ] {
            control(
                hwnd,
                "BUTTON",
                label,
                id,
                x,
                y,
                width,
                36,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                font,
                scale,
            );
        }
        state.preset = control(
            hwnd,
            "COMBOBOX",
            "",
            121,
            220,
            407,
            230,
            230,
            WS_TABSTOP | CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
            font,
            scale,
        );
        for (_, label) in GLYPHS {
            SendMessageW(state.preset, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
        }
        SendMessageW(
            state.preset,
            CB_SETCURSEL,
            GLYPHS.iter().position(|g| g.0 == item.glyph).unwrap_or(0),
            0,
        );
        state.builtin = control(
            hwnd,
            "COMBOBOX",
            "",
            122,
            330,
            190,
            300,
            260,
            WS_TABSTOP | CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
            font,
            scale,
        );
        for (_, label) in BUILTINS {
            SendMessageW(
                state.builtin,
                CB_ADDSTRING,
                0,
                wide(label).as_ptr() as isize,
            );
        }
        SendMessageW(
            state.builtin,
            CB_SETCURSEL,
            BUILTINS
                .iter()
                .position(|b| b.0 == item.target)
                .unwrap_or(0),
            0,
        );
        ShowWindow(
            state.builtin,
            if item.kind == "builtin" {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        EnableWindow(owner, 0);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(state.fields[0]);
        let mut msg: MSG = mem::zeroed();
        while IsWindow(hwnd) != 0 {
            let status = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
            if status <= 0 {
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
        DeleteObject(font);
        DeleteObject(state.background);
        DeleteObject(state.field_brush);
        state.result.take()
    }
}

/// Exercises the same native controls and modal loop used for real editing.
/// Called only by --smoke, with its isolated profile.
pub fn regression(owner: HWND) -> Result<(), String> {
    fn drive(owner: isize, save: bool) -> std::thread::JoinHandle<Result<(), String>> {
        std::thread::spawn(move || {
            for _ in 0..300 {
                unsafe {
                    let w = FindWindowW(wide(CLASS).as_ptr(), wide("dock_box · 编辑入口").as_ptr());
                    if !w.is_null() && GetParent(w) == owner as HWND && !GetDlgItem(w, 1).is_null()
                    {
                        if save {
                            SendMessageW(w, WM_COMMAND, 7, 0);
                            if IsWindowVisible(GetDlgItem(w, 102)) == 0 {
                                return Err("高级启动选项未展开".into());
                            }
                            SendMessageW(GetDlgItem(w, 121), CB_SETCURSEL, 3, 0);
                            SendMessageW(w, WM_COMMAND, 121 | ((CBN_SELCHANGE as usize) << 16), 0);
                            SetWindowTextW(GetDlgItem(w, 100), wide("中文入口").as_ptr());
                            SetWindowTextW(GetDlgItem(w, 102), wide("--test 中文").as_ptr());
                            PostMessageW(w, WM_COMMAND, 1, 0);
                        } else {
                            PostMessageW(w, WM_CLOSE, 0, 0);
                        }
                        return Ok(());
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err("入口编辑回归超时".into())
        })
    }
    let original = Item {
        kind: "builtin".into(),
        target: "notepad".into(),
        name: "Before".into(),
        ..Item::default()
    };
    let worker = drive(owner as isize, true);
    let edited = edit(owner, &original);
    worker.join().map_err(|_| "编辑回归线程失败")??;
    let edited = edited.ok_or("编辑保存未返回结果")?;
    if edited.name != "中文入口"
        || edited.arguments.as_deref() != Some("--test 中文")
        || edited.id != original.id
        || edited.kind != "builtin"
        || edited.icon_source != "glyph"
        || edited.glyph != "globe"
    {
        return Err("编辑保存未保留数据".into());
    }
    let worker = drive(owner as isize, false);
    let cancelled = edit(owner, &original);
    worker.join().map_err(|_| "编辑取消回归线程失败")??;
    if cancelled.is_some() {
        return Err("取消编辑仍提交了数据".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graphical_system_choices_have_working_launch_routes() {
        for (target, _) in BUILTINS {
            if target == "settings" {
                continue;
            } // App handles its own control-center route.
            let item = Item {
                kind: "builtin".into(),
                target: target.into(),
                ..Item::default()
            };
            assert!(platform::resolve(&item).is_ok(), "unsupported: {target}");
        }
    }
}

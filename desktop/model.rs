use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub target: String,
    pub glyph: String,
    pub color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(rename = "iconSource", alias = "icon_source")]
    pub icon_source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<String>,
    #[serde(rename = "workingDirectory", skip_serializing_if = "Option::is_none")]
    pub working_directory: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<Item>>,
    /// The control-center list keeps this state so users can collapse a group
    /// without changing the actual Dock contents.
    pub collapsed: bool,
}
impl Default for Item {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: "新入口".into(),
            kind: "app".into(),
            target: String::new(),
            glyph: "box".into(),
            color: "#739DAD".into(),
            icon: None,
            icon_source: "auto".into(),
            arguments: None,
            working_directory: None,
            children: None,
            collapsed: false,
        }
    }
}
pub fn new_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!(
        "native-{:x}-{:x}",
        stamp(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}
pub fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub position: String,
    pub display_id: String,
    pub icon_size: f32,
    pub zoom: f32,
    pub gap: f32,
    pub edge_margin: f32,
    pub offset: f32,
    pub magnification: f32,
    pub magnify_range: f32,
    pub hover_effect: String,
    pub click_effect: String,
    pub opacity: f32,
    pub radius: f32,
    pub theme: String,
    pub show_labels: bool,
    pub font_family: String,
    pub font_size: f32,
    pub group_font_size: f32,
    pub group_icon_size: f32,
    pub show_group_add_button: bool,
    pub show_group_indicator: bool,
    pub auto_hide: bool,
    pub hide_delay: f32,
    pub always_on_top: bool,
    pub group_layout: String,
    pub launch_on_startup: bool,
    pub show_tray: bool,
    pub hide_desktop_icons: bool,
    pub middle_click_desktop: bool,
    pub taskbar_style: String,
    pub taskbar_color: String,
    pub taskbar_opacity: f32,
    pub screen_corners: bool,
    pub corner_radius: f32,
    pub reduce_motion: bool,
    pub detect_usb: bool,
    pub system_launch: bool,
    pub block_network: bool,
    pub trigger_color: String,
    pub icon_reflection: bool,
    pub startup_animation: bool,
    pub dock_color: String,
    pub dock_border_color: String,
    pub dock_border_width: f32,
    pub dock_shadow: bool,
    pub dock_shadow_opacity: f32,
    pub wave_strength: f32,
    pub wave_range: f32,
    pub wave_lift: f32,
    pub wave_smoothing: f32,
    pub click_duration: f32,
    pub click_height: f32,
    pub label_color: String,
    pub label_text_color: String,
    pub label_opacity: f32,
    pub label_radius: f32,
    pub label_gap: f32,
    pub group_color: String,
    pub group_text_color: String,
    pub group_opacity: f32,
    pub group_radius: f32,
    pub group_border_color: String,
    pub group_border_width: f32,
    pub group_shadow: bool,
    pub group_gap: f32,
    pub grid_columns: f32,
    pub reflection_opacity: f32,
    pub reflection_length: f32,
    pub reflection_gap: f32,
    pub dock_layer: String,
    pub hover_raise: bool,
    pub hide_fullscreen: bool,
    pub trigger_length: f32,
    pub trigger_thickness: f32,
    pub taskbar_blur: String,
    pub taskbar_border: bool,
    pub dock_padding: f32,
    pub dock_inset: f32,
    pub label_max_width: f32,
    pub label_padding: f32,
    pub group_width: f32,
    pub group_duration: f32,
    pub page_duration: f32,
    pub menu_visible_rows: f32,
    pub stack_label_width: f32,
    pub stack_gap: f32,
    pub fan_curve: f32,
    pub background_mode: String,
    pub background_path: String,
    pub background_index: f32,
    pub background_opacity: f32,
    pub background_blur: f32,
    pub auto_update: bool,
    pub ignored_version: String,
    pub update_remind_after: u64,
    pub last_update_check: u64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            position: "bottom".into(),
            display_id: "primary".into(),
            icon_size: 48.,
            zoom: 100.,
            gap: 10.,
            edge_margin: 14.,
            offset: 0.,
            magnification: 1.55,
            magnify_range: 2.3,
            hover_effect: "wave".into(),
            click_effect: "bounce".into(),
            opacity: 86.,
            radius: 24.,
            theme: "cloud".into(),
            show_labels: true,
            font_family: "Microsoft YaHei UI".into(),
            font_size: 14.,
            group_font_size: 13.,
            group_icon_size: 32.,
            show_group_add_button: false,
            show_group_indicator: false,
            auto_hide: false,
            hide_delay: 650.,
            always_on_top: false,
            group_layout: "stack".into(),
            launch_on_startup: false,
            show_tray: true,
            hide_desktop_icons: false,
            middle_click_desktop: false,
            taskbar_style: "system".into(),
            taskbar_color: "#303044".into(),
            taskbar_opacity: 65.,
            screen_corners: false,
            corner_radius: 20.,
            reduce_motion: false,
            detect_usb: false,
            system_launch: true,
            block_network: false,
            trigger_color: "#739DAD".into(),
            icon_reflection: false,
            startup_animation: true,
            dock_color: "#eaf3f0".into(),
            dock_border_color: "#ffffff".into(),
            dock_border_width: 1.,
            dock_shadow: true,
            dock_shadow_opacity: 22.,
            wave_strength: 1.,
            wave_range: 2.8,
            wave_lift: 7.,
            wave_smoothing: 0.72,
            click_duration: 700.,
            click_height: 22.,
            label_color: "#ffffff".into(),
            label_text_color: "#24313c".into(),
            label_opacity: 96.,
            label_radius: 12.,
            label_gap: 12.,
            group_color: "#edf3fa".into(),
            group_text_color: "#24313c".into(),
            group_opacity: 96.,
            group_radius: 16.,
            group_border_color: "#ffffff".into(),
            group_border_width: 1.,
            group_shadow: true,
            group_gap: 4.,
            grid_columns: 4.,
            reflection_opacity: 28.,
            reflection_length: 40.,
            reflection_gap: 3.,
            dock_layer: "normal".into(),
            hover_raise: true,
            hide_fullscreen: true,
            trigger_length: 120.,
            trigger_thickness: 4.,
            taskbar_blur: "gaussian".into(),
            taskbar_border: false,
            dock_padding: 13.,
            dock_inset: 12.,
            label_max_width: 560.,
            label_padding: 12.,
            group_width: 256.,
            group_duration: 300.,
            page_duration: 220.,
            menu_visible_rows: 8.,
            stack_label_width: 132.,
            stack_gap: 6.,
            fan_curve: 72.,
            background_mode: "solid".into(),
            background_path: String::new(),
            background_index: 0.,
            background_opacity: 100.,
            background_blur: 0.,
            auto_update: true,
            ignored_version: String::new(),
            update_remind_after: 0,
            last_update_check: 0,
        }
    }
}
fn clamp(v: &mut f32, min: f32, max: f32, fallback: f32) {
    *v = if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    };
}
fn choice(v: &mut String, choices: &[&str], fallback: &str) {
    if !choices.contains(&v.as_str()) {
        *v = fallback.into();
    }
}
pub fn color_valid(v: &str) -> bool {
    v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|c| c.is_ascii_hexdigit())
}
impl Settings {
    pub fn normalize(&mut self) {
        choice(
            &mut self.position,
            &["bottom", "top", "left", "right"],
            "bottom",
        );
        choice(
            &mut self.theme,
            &["cloud", "glass", "rose", "midnight"],
            "cloud",
        );
        choice(&mut self.hover_effect, &["wave", "lift", "none"], "wave");
        choice(&mut self.click_effect, &["bounce", "pulse", "none"], "none");
        choice(&mut self.dock_layer, &["top", "normal", "bottom"], "normal");
        choice(&mut self.taskbar_blur, &["gaussian", "acrylic"], "gaussian");
        choice(
            &mut self.group_layout,
            &["grid", "list", "fan", "stack"],
            "stack",
        );
        choice(
            &mut self.taskbar_style,
            &["system", "transparent", "blur", "color"],
            "system",
        );
        clamp(&mut self.icon_size, 28., 88., 48.);
        clamp(&mut self.zoom, 70., 140., 100.);
        clamp(&mut self.gap, 0., 28., 10.);
        clamp(&mut self.edge_margin, -80., 120., 14.);
        clamp(&mut self.offset, -600., 600., 0.);
        clamp(&mut self.magnification, 1., 2.4, 1.55);
        clamp(&mut self.magnify_range, 1., 4., 2.3);
        clamp(&mut self.opacity, 0., 100., 86.);
        clamp(&mut self.radius, 0., 40., 24.);
        clamp(&mut self.font_size, 10., 24., 14.);
        clamp(&mut self.group_font_size, 10., 22., 13.);
        clamp(&mut self.group_icon_size, 20., 64., 32.);
        clamp(&mut self.hide_delay, 100., 3000., 650.);
        clamp(&mut self.corner_radius, 6., 60., 20.);
        clamp(&mut self.taskbar_opacity, 0., 100., 65.);
        clamp(&mut self.dock_border_width, 0., 4., 1.);
        clamp(&mut self.dock_shadow_opacity, 0., 60., 22.);
        clamp(&mut self.wave_strength, 0., 1.5, 1.);
        clamp(&mut self.wave_range, 1., 5., 2.8);
        clamp(&mut self.wave_lift, 0., 18., 7.);
        clamp(&mut self.wave_smoothing, 0.1, 1., 0.72);
        for (v, min, max, fallback) in [
            (&mut self.click_duration, 200., 1600., 700.),
            (&mut self.click_height, 4., 48., 22.),
            (&mut self.label_opacity, 0., 100., 96.),
            (&mut self.label_radius, 0., 30., 12.),
            (&mut self.label_gap, 0., 40., 12.),
            (&mut self.group_opacity, 0., 100., 96.),
            (&mut self.group_radius, 0., 32., 16.),
            (&mut self.group_border_width, 0., 4., 1.),
            (&mut self.group_gap, 0., 28., 10.),
            (&mut self.grid_columns, 2., 8., 4.),
            (&mut self.reflection_opacity, 0., 80., 28.),
            (&mut self.reflection_length, 10., 70., 40.),
            (&mut self.reflection_gap, 0., 12., 3.),
            (&mut self.trigger_length, 32., 600., 120.),
            (&mut self.trigger_thickness, 2., 16., 4.),
            (&mut self.dock_padding, 4., 40., 13.),
            (&mut self.dock_inset, 4., 28., 12.),
            (&mut self.label_max_width, 120., 560., 560.),
            (&mut self.label_padding, 4., 24., 12.),
            (&mut self.group_width, 200., 480., 256.),
            (&mut self.group_duration, 100., 800., 300.),
            (&mut self.page_duration, 100., 600., 220.),
        ] {
            clamp(v, min, max, fallback);
        }
        choice(
            &mut self.background_mode,
            &["solid", "builtin", "random", "custom"],
            "solid",
        );
        clamp(&mut self.menu_visible_rows, 3., 14., 8.);
        clamp(&mut self.stack_label_width, 60., 280., 132.);
        clamp(&mut self.stack_gap, 0., 24., 6.);
        clamp(&mut self.fan_curve, 20., 140., 72.);
        clamp(&mut self.background_index, 0., 3., 0.);
        clamp(&mut self.background_opacity, 0., 100., 100.);
        clamp(&mut self.background_blur, 0., 30., 0.);
        self.menu_visible_rows = self.menu_visible_rows.round();
        self.background_index = self.background_index.round();
        self.background_path = self.background_path.chars().take(2048).collect();
        self.ignored_version = self.ignored_version.chars().take(100).collect();
        self.grid_columns = self.grid_columns.round();
        if self.font_family.is_empty() || self.font_family.chars().count() > 60 {
            self.font_family = "Microsoft YaHei UI".into();
        }
        if !color_valid(&self.taskbar_color) {
            self.taskbar_color = "#303044".into();
        }
        if !color_valid(&self.trigger_color) {
            self.trigger_color = "#739DAD".into();
        }
        for (value, fallback) in [
            (&mut self.dock_color, "#eaf3f0"),
            (&mut self.dock_border_color, "#ffffff"),
            (&mut self.label_color, "#ffffff"),
            (&mut self.label_text_color, "#24313c"),
            (&mut self.group_color, "#edf3fa"),
            (&mut self.group_text_color, "#24313c"),
            (&mut self.group_border_color, "#ffffff"),
        ] {
            if !color_valid(value) {
                *value = fallback.into();
            }
        }
        self.always_on_top = false;
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    pub runtime_version: u32,
    pub settings: Settings,
    pub items: Vec<Item>,
}
impl Default for Config {
    fn default() -> Self {
        let mk = |id: &str, name: &str, kind: &str, target: &str, glyph: &str, color: &str| Item {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            target: target.into(),
            glyph: glyph.into(),
            color: color.into(),
            ..Item::default()
        };
        let mut group = mk("workspace", "工作空间", "group", "", "code", "#A1A3CF");
        group.children = Some(vec![
            mk(
                "terminal", "终端", "builtin", "terminal", "terminal", "#4A5B6C",
            ),
            mk("notepad", "记事本", "builtin", "notepad", "code", "#74AABF"),
            mk(
                "github",
                "GitHub",
                "url",
                "https://github.com",
                "globe",
                "#6A7589",
            ),
        ]);
        Self {
            version: 1,
            runtime_version: 4,
            settings: Settings::default(),
            items: vec![
                mk(
                    "files",
                    "文件资源管理器",
                    "builtin",
                    "explorer",
                    "files",
                    "#E5B455",
                ),
                mk(
                    "browser",
                    "浏览器",
                    "url",
                    "https://www.bing.com",
                    "browser",
                    "#68ABCC",
                ),
                group,
                mk("music", "音乐", "builtin", "music", "music", "#CBA0B5"),
                mk("photos", "图片", "builtin", "pictures", "image", "#8FAE9C"),
                mk("sep", "分隔线", "separator", "", "box", "#AAAAAA"),
                mk(
                    "settings",
                    "控制中心",
                    "builtin",
                    "settings",
                    "settings",
                    "#8599AD",
                ),
                mk("trash", "回收站", "builtin", "recycle", "trash", "#95AEAF"),
            ],
        }
    }
}
impl Config {
    pub fn normalize(&mut self) {
        self.version = 1;
        if self.runtime_version < 3 {
            if (self.settings.group_width - 346.).abs() < 0.01 {
                self.settings.group_width = 256.;
            }
            if (self.settings.group_gap - 10.).abs() < 0.01 {
                self.settings.group_gap = 4.;
            }
        }
        self.runtime_version = 4;
        self.settings.normalize();
        fn list(
            items: &mut Vec<Item>,
            seen: &mut HashSet<String>,
            count: &mut usize,
            nested: bool,
        ) {
            items.truncate(60);
            items.retain_mut(|i| {
                if *count >= 120
                    || i.id.is_empty()
                    || i.id.len() > 100
                    || !i
                        .id
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
                    || !seen.insert(i.id.clone())
                {
                    return false;
                }
                if !["app", "url", "folder", "group", "builtin", "separator"]
                    .contains(&i.kind.as_str())
                    || nested && i.kind == "group"
                {
                    return false;
                }
                *count += 1;
                i.name = i.name.chars().take(80).collect();
                if i.name.is_empty() {
                    i.name = "未命名".into();
                }
                i.target = i.target.chars().take(2048).collect();
                if !color_valid(&i.color) {
                    i.color = "#739DAD".into();
                }
                choice(&mut i.icon_source, &["auto", "custom", "glyph"], "auto");
                if let Some(icon) = &i.icon {
                    if icon.len() >= 400000
                        || ![
                            "data:image/png;base64,",
                            "data:image/jpeg;base64,",
                            "data:image/webp;base64,",
                        ]
                        .iter()
                        .any(|p| icon.starts_with(p))
                    {
                        i.icon = None;
                    }
                }
                if i.kind == "group" {
                    list(i.children.get_or_insert_with(Vec::new), seen, count, true);
                } else {
                    i.children = None;
                }
                true
            });
        }
        list(&mut self.items, &mut HashSet::new(), &mut 0, false);
    }
    pub fn find(&self, id: &str) -> Option<&Item> {
        self.items
            .iter()
            .flat_map(|i| std::iter::once(i).chain(i.children.iter().flatten()))
            .find(|i| i.id == id)
    }
    pub fn remove(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
        for i in &mut self.items {
            if let Some(c) = &mut i.children {
                c.retain(|c| c.id != id);
            }
        }
    }
    pub fn count(&self) -> usize {
        self.items
            .iter()
            .map(|i| 1 + i.children.as_ref().map_or(0, Vec::len))
            .sum()
    }
}
pub struct Store {
    pub config: Config,
    pub root: PathBuf,
    pub recovery: Option<String>,
}
impl Store {
    pub fn load(root: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let mut store = Self {
            config: Config::default(),
            root,
            recovery: None,
        };
        let file = store.root.join("config.json");
        if !file.exists() {
            return Ok(store);
        }
        let read = || -> Result<(Config, bool), String> {
            if fs::metadata(&file).map_err(|e| e.to_string())?.len() > 20 * 1024 * 1024 {
                return Err("配置文件超过 20 MB".into());
            }
            let bytes = fs::read(&file).map_err(|e| e.to_string())?;
            let raw: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if raw["version"] != 1 || !raw["items"].is_array() || !raw["settings"].is_object() {
                return Err("配置格式无效".into());
            }
            let legacy = raw.get("runtimeVersion").is_none();
            let migrated = raw["runtimeVersion"].as_u64().unwrap_or(0) < 4;
            let mut config: Config = serde_json::from_value(raw).map_err(|e| e.to_string())?;
            config.normalize();
            if legacy {
                config.settings.font_size = config.settings.font_size.max(14.);
                config.settings.group_font_size = 13.;
            }
            Ok((config, migrated))
        };
        match read() {
            Ok((config, migrated)) => {
                store.config = config;
                if migrated {
                    store.backup("before-native-upgrade")?;
                    store.save()?;
                }
            }
            Err(e) => {
                let backup = store.root.join(format!("config.json.corrupt-{}", stamp()));
                fs::copy(&file, &backup).map_err(|e| e.to_string())?;
                store.recovery = Some(format!("原配置已保留在 {}\n{}", backup.display(), e));
            }
        }
        Ok(store)
    }
    pub fn backup(&self, prefix: &str) -> Result<PathBuf, String> {
        let dir = self.root.join("backups");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let out = dir.join(format!("{prefix}-{}.json", stamp()));
        if self.root.join("config.json").exists() {
            fs::copy(self.root.join("config.json"), &out).map_err(|e| e.to_string())?;
        } else {
            fs::write(
                &out,
                serde_json::to_vec_pretty(&self.config).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(out)
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.config.normalize();
        let temp = self.root.join(format!("config.json.tmp-{}", stamp()));
        let mut snapshot = self.config.clone();
        snapshot.items.retain(|i| !i.id.starts_with("usb-"));
        let write = || -> Result<(), String> {
            let mut file = fs::File::create(&temp).map_err(|e| e.to_string())?;
            file.write_all(&serde_json::to_vec_pretty(&snapshot).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            atomic_replace(&temp, &self.root.join("config.json"))
        };
        let result = write();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}
fn atomic_replace(from: &Path, to: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let a: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
        let b: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe {
            MoveFileExW(
                a.as_ptr(),
                b.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        fs::rename(from, to).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}
#[derive(Default, Debug)]
pub struct Interaction {
    pub group: Option<String>,
    pub hovering: bool,
    pub context: bool,
    pub hidden: bool,
}
impl Interaction {
    pub fn toggle_group(&mut self, id: &str) {
        if self.group.as_deref() == Some(id) {
            self.group = None;
        } else {
            self.group = Some(id.into());
        }
        self.hidden = false;
    }
    pub fn outside_press(&mut self, in_dock: bool, in_group: bool) {
        if !in_dock && !in_group && !self.context {
            self.group = None;
        }
    }
    pub fn promoted(&self, settings: &Settings, desktop_revealed: bool) -> bool {
        settings.dock_layer == "top"
            || self.group.is_some()
            || self.context
            || settings.dock_layer == "normal"
                && (desktop_revealed || settings.hover_raise && self.hovering)
    }
}
/// Analytic circle coverage sampled only once when the radius or DPI changes.
pub fn corner_pixels(radius: usize, right: bool, bottom: bool) -> Vec<u32> {
    let mut out = vec![0; radius * radius];
    let r = radius as f32;
    for y in 0..radius {
        for x in 0..radius {
            let px = if right { radius - 1 - x } else { x };
            let py = if bottom { radius - 1 - y } else { y };
            let mut outside = 0;
            for sy in 0..8 {
                for sx in 0..8 {
                    let dx = px as f32 + (sx as f32 + 0.5) / 8. - r;
                    let dy = py as f32 + (sy as f32 + 0.5) / 8. - r;
                    if dx * dx + dy * dy > r * r {
                        outside += 1;
                    }
                }
            }
            out[y * radius + x] = ((outside * 255 / 64) as u32) << 24;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_edge_margin_is_preserved_by_normalization_and_serialization() {
        for margin in [-80., -1., 0., 1., 120.] {
            let mut s = Settings {
                edge_margin: margin,
                ..Settings::default()
            };
            s.normalize();
            let mut roundtrip: Settings =
                serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            roundtrip.normalize();
            assert_eq!(roundtrip.edge_margin, margin);
        }
    }
    #[test]
    fn sizes_and_migration_are_independent() {
        let mut s: Settings =
            serde_json::from_str(r#"{"fontSize":19,"alwaysOnTop":true}"#).unwrap();
        s.normalize();
        assert_eq!(s.font_size, 19.);
        assert_eq!(s.group_font_size, 13.);
        assert!(!s.always_on_top);
        assert!(!s.show_group_add_button);
    }
    #[test]
    fn appearance_defaults_and_invalid_values_are_safe() {
        let mut s: Settings = serde_json::from_str(
            r##"{"dockColor":"#zzzzzz","dockBorderWidth":99,"waveRange":-1,"waveSmoothing":5,"labelOpacity":250,"groupOpacity":-10,"groupColor":"bad","dockLayer":"invalid","clickDuration":0,"reflectionLength":999,"gridColumns":3.7}"##,
        )
        .unwrap();
        s.normalize();
        assert!(color_valid(&s.dock_color));
        assert_eq!(s.dock_border_width, 4.);
        assert_eq!(s.wave_range, 1.);
        assert_eq!(s.wave_smoothing, 1.);
        assert!(!s.show_group_indicator);
        assert_eq!(s.label_opacity, 100.);
        assert_eq!(s.group_opacity, 0.);
        assert!(color_valid(&s.group_color));
        assert_eq!(s.dock_layer, "normal");
        assert_eq!(s.click_duration, 200.);
        assert_eq!(s.reflection_length, 70.);
        assert_eq!(s.grid_columns, 4.);
        let mut c = Config::default();
        c.items[2].collapsed = true;
        let restored: Config = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert!(restored.items[2].collapsed);
        assert_eq!(restored.count(), c.count());
    }
    #[test]
    fn corner_edges_have_fractional_alpha_and_mirror() {
        for r in [6, 20, 30, 60, 90] {
            let a = corner_pixels(r, false, false);
            let b = corner_pixels(r, true, true);
            assert!(a.iter().any(|p| *p >> 24 > 0 && *p >> 24 < 255));
            assert_eq!(a[0] >> 24, 255);
            assert_eq!(a[r * r - 1], 0);
            for i in 0..a.len() {
                assert_eq!(a[i], b[a.len() - 1 - i]);
            }
        }
    }
    #[test]
    fn popup_cannot_get_stuck_after_outside_click() {
        let mut s = Interaction::default();
        for _ in 0..1000 {
            s.toggle_group("a");
            assert_eq!(s.group.as_deref(), Some("a"));
            s.outside_press(false, false);
            assert_eq!(s.group, None);
        }
        s.toggle_group("a");
        s.toggle_group("b");
        assert_eq!(s.group.as_deref(), Some("b"));
        s.toggle_group("b");
        assert_eq!(s.group, None);
    }
    #[test]
    fn promotion_is_scoped_to_interaction() {
        let mut s = Interaction::default();
        let mut settings = Settings::default();
        assert!(!s.promoted(&settings, false));
        s.hovering = true;
        assert!(s.promoted(&settings, false));
        s.hovering = false;
        assert!(!s.promoted(&settings, false));
        s.toggle_group("a");
        assert!(s.promoted(&settings, false));
        s.outside_press(false, false);
        assert!(!s.promoted(&settings, false));
        assert!(s.promoted(&settings, true));
        settings.dock_layer = "bottom".into();
        s.hovering = true;
        assert!(!s.promoted(&settings, true));
        settings.dock_layer = "top".into();
        assert!(s.promoted(&settings, false));
        settings.dock_layer = "normal".into();
        settings.hover_raise = false;
        assert!(!s.promoted(&settings, false));
    }
    #[test]
    fn storage_backups_and_restart() {
        let root = std::env::temp_dir().join(new_id());
        fs::create_dir_all(&root).unwrap();
        let old = r#"{"version":1,"settings":{"fontSize":12,"alwaysOnTop":true},"items":[]}"#;
        fs::write(root.join("config.json"), old).unwrap();
        let mut s = Store::load(root.clone()).unwrap();
        assert_eq!(fs::read_dir(root.join("backups")).unwrap().count(), 1);
        assert_eq!(s.config.settings.font_size, 14.);
        s.config.settings.group_font_size = 17.;
        s.save().unwrap();
        assert_eq!(
            Store::load(root.clone())
                .unwrap()
                .config
                .settings
                .group_font_size,
            17.
        );
        assert_eq!(fs::read_dir(root.join("backups")).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn corrupt_configuration_is_preserved() {
        let root = std::env::temp_dir().join(new_id());
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("config.json"), "{bad").unwrap();
        let s = Store::load(root.clone()).unwrap();
        assert!(s.recovery.is_some());
        let preserved = fs::read_dir(&root)
            .unwrap()
            .find(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("corrupt")
            })
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(fs::read_to_string(preserved).unwrap(), "{bad");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn native_upgrade_compacts_only_previous_defaults_and_preserves_customization() {
        let mut config = Config {
            runtime_version: 2,
            ..Config::default()
        };
        config.settings.group_width = 346.;
        config.settings.group_gap = 10.;
        config.normalize();
        assert_eq!(config.settings.group_width, 256.);
        assert_eq!(config.settings.group_gap, 4.);
        assert_eq!(config.runtime_version, 4);
        config.runtime_version = 2;
        config.settings.group_width = 310.;
        config.settings.group_gap = 7.;
        config.normalize();
        assert_eq!(config.settings.group_width, 310.);
        assert_eq!(config.settings.group_gap, 7.);
        config.items[0].icon_source = "glyph".into();
        let round: Config = serde_json::from_slice(&serde_json::to_vec(&config).unwrap()).unwrap();
        assert_eq!(round.items[0].icon_source, "glyph");
    }
    #[test]
    fn old_background_veil_is_retired_without_dimming_wallpaper() {
        let mut settings: Settings =
            serde_json::from_str(r##"{"backgroundMode":"random","backgroundVeil":78}"##).unwrap();
        settings.normalize();
        assert_eq!(settings.background_opacity, 100.);
        assert_eq!(settings.background_blur, 0.);
        settings.background_blur = f32::NAN;
        settings.background_opacity = -40.;
        settings.normalize();
        assert_eq!(settings.background_blur, 0.);
        assert_eq!(settings.background_opacity, 0.);
    }
}

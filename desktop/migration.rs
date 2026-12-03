use crate::model::{Item, Store};
use base64::Engine;
use quick_xml::{events::Event, Reader};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
pub struct Import {
    pub items: Vec<Item>,
    pub warnings: Vec<String>,
    pub source: PathBuf,
}
fn read_xml(path: &Path) -> Result<Vec<HashMap<String, String>>, String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > 4 * 1024 * 1024 {
        return Err("BitDock XML 超过 4 MB".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("BitDock XML 超过 4 MB".into());
    }
    let text = if bytes.starts_with(&[255, 254]) {
        String::from_utf16_lossy(
            &bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8(bytes).map_err(|e| e.to_string())?
    };
    if text.contains("<!DOCTYPE") || text.contains("<!ENTITY") {
        return Err("不支持带 DTD / 外部实体的 XML".into());
    }
    let mut reader = Reader::from_str(text.trim_start_matches('\u{feff}'));
    reader.config_mut().trim_text(false);
    let mut entries = Vec::new();
    let mut current = None;
    let mut key = String::new();
    let mut root = false;
    let mut depth: usize = 0;
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                depth += 1;
                if depth > 32 {
                    return Err("XML 层级过深".into());
                }
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if depth == 1 {
                    root = name == "BitDock";
                }
                if name == "List" {
                    current = Some(HashMap::new());
                } else {
                    key = name;
                }
            }
            Event::Text(e) => {
                if let Some(ref mut row) = current {
                    row.entry(key.clone())
                        .or_insert_with(String::new)
                        .push_str(&e.unescape().map_err(|e| e.to_string())?);
                }
            }
            Event::CData(e) => {
                if let Some(ref mut row) = current {
                    row.entry(key.clone())
                        .or_insert_with(String::new)
                        .push_str(&String::from_utf8_lossy(&e));
                }
            }
            Event::End(e) => {
                if e.name().as_ref() == b"List" {
                    if let Some(row) = current.take() {
                        entries.push(row);
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            Event::Empty(e) if depth == 0 && e.name().as_ref() == b"BitDock" => {
                root = true;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err("XML 内容不完整".into());
    }
    if !root {
        return Err("请选择 Data/BitDock.xml".into());
    }
    Ok(entries)
}
pub fn locate() -> Option<PathBuf> {
    let documents = PathBuf::from(std::env::var("USERPROFILE").ok()?).join("Documents");
    let mut paths = vec![documents.join("BitSoft Files/BitDock/Data/BitDock.xml")];
    if let Ok(appdata) = std::env::var("APPDATA") {
        paths.push(PathBuf::from(appdata).join("BitDock/Data/BitDock.xml"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if let Ok(ini) = fs::read_to_string(PathBuf::from(local).join("BitDock/config.ini")) {
            for line in ini.lines() {
                if let Some(v) = line.strip_prefix("AppDataLocal=") {
                    paths.insert(
                        0,
                        PathBuf::from(v.trim().trim_matches('"')).join("Data/BitDock.xml"),
                    );
                }
            }
        }
    }
    paths.into_iter().find(|p| p.is_file())
}
pub fn load(source: PathBuf) -> Result<Import, String> {
    let home = source
        .parent()
        .and_then(Path::parent)
        .ok_or("BitDock 目录不完整")?
        .to_path_buf();
    let data = source.parent().unwrap().to_path_buf();
    let mut result = Import {
        items: Vec::new(),
        warnings: Vec::new(),
        source: source.clone(),
    };
    fn parse(
        file: &Path,
        data: &Path,
        home: &Path,
        stack: &mut HashSet<PathBuf>,
        warnings: &mut Vec<String>,
        total: &mut usize,
    ) -> Result<Vec<Item>, String> {
        if stack.len() > 8 || !stack.insert(file.to_path_buf()) {
            warnings.push("循环或过深分类已跳过".into());
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for row in read_xml(file)? {
            *total += 1;
            if *total > 2000 {
                return Err("BitDock 超过 2000 项".into());
            }
            let get = |key: &str| row.get(key).cloned().unwrap_or_default();
            let class = get("Class").trim().to_uppercase();
            let mut i = Item {
                id: stable_id(
                    file,
                    &get("IconID"),
                    &format!("{}|{}|{}", class, get("Name"), get("Path")),
                ),
                name: get("Name"),
                ..Item::default()
            };
            match class.as_str() {
                "BACK" => continue,
                "UDISK" => {
                    warnings.push("动态 U 盘入口已跳过，可在设置中启用检测".into());
                    continue;
                }
                "MENU" | "GRID" | "GRIDMENU" | "LISTMENU" => {
                    let id = get("IconID");
                    if !id.starts_with("ico")
                        || id.len() > 64
                        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    {
                        warnings.push(format!("{} 的分类标识无效", i.name));
                        continue;
                    }
                    i.kind = "group".into();
                    i.glyph = "folder".into();
                    let children = match parse(
                        &data.join(format!("{id}.xml")),
                        data,
                        home,
                        stack,
                        warnings,
                        total,
                    ) {
                        Ok(v) => v,
                        Err(e) => {
                            warnings.push(format!("{}：{}", i.name, e));
                            Vec::new()
                        }
                    };
                    i.children = Some(
                        children
                            .into_iter()
                            .flat_map(|c| {
                                if c.kind == "group" {
                                    let prefix = c.name;
                                    c.children
                                        .unwrap_or_default()
                                        .into_iter()
                                        .map(|mut leaf| {
                                            leaf.name = format!("{prefix} / {}", leaf.name);
                                            leaf
                                        })
                                        .collect()
                                } else {
                                    vec![c]
                                }
                            })
                            .collect(),
                    );
                }
                "BLANK" | "SEPARATOR" => {
                    i.kind = "separator".into();
                    i.name = "分隔线".into();
                }
                "COMPUTER" | "RECYCLE" | "CMD" | "PANEL" | "SPANEL" | "SOUNDPREF" => {
                    i.kind = "builtin".into();
                    i.target = match class.as_str() {
                        "COMPUTER" => "computer",
                        "RECYCLE" => "recycle",
                        "CMD" => "terminal",
                        "PANEL" => "windowsSettings",
                        "SPANEL" => "controlpanel",
                        _ => "sound",
                    }
                    .into();
                    i.glyph = if class == "SOUNDPREF" {
                        "sound"
                    } else {
                        "settings"
                    }
                    .into();
                }
                "ICON" | "FOLDER" | "URL" | "WEB" | "LINK" => {
                    let target = get("Path").trim().trim_matches('"').to_string();
                    if target.starts_with("http://") || target.starts_with("https://") {
                        i.kind = "url".into();
                        i.target = target;
                        i.glyph = "globe".into();
                    } else {
                        let rebased = rebase(&target, home, "link");
                        if !Path::new(&rebased).is_absolute() {
                            warnings.push(format!("{} 的路径不受支持", i.name));
                            continue;
                        }
                        i.target = rebased;
                        i.kind = if class == "FOLDER" { "folder" } else { "app" }.into();
                        if !Path::new(&i.target).exists() {
                            warnings.push(format!("{} 的路径已失效，导入后可编辑", i.name));
                        }
                    }
                    i.arguments = ["Arguments", "Argument", "Args"]
                        .iter()
                        .find_map(|k| row.get(*k).filter(|v| !v.is_empty()).cloned());
                    i.working_directory = row.get("WorkingDirectory").cloned();
                }
                _ => {
                    warnings.push(format!("{} 使用 BitDock 专属功能 {class}，已跳过", i.name));
                    continue;
                }
            }
            let icon = get("Icon");
            let icon = icon.split(",Icon/").next().unwrap_or("");
            let path = PathBuf::from(rebase(icon, home, "icon"));
            if let Ok(meta) = fs::metadata(&path) {
                if meta.len() < 280000 {
                    if let Ok(bytes) = fs::read(&path) {
                        let mime = if bytes.starts_with(b"\x89PNG") {
                            "png"
                        } else if bytes.starts_with(&[255, 216]) {
                            "jpeg"
                        } else {
                            ""
                        };
                        if !mime.is_empty() {
                            i.icon = Some(format!(
                                "data:image/{mime};base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(bytes)
                            ));
                        }
                    }
                }
            }
            items.push(i);
        }
        stack.remove(file);
        Ok(items)
    }
    result.items = parse(
        &source,
        &data,
        &home,
        &mut HashSet::new(),
        &mut result.warnings,
        &mut 0,
    )?;
    Ok(result)
}
fn rebase(value: &str, home: &Path, folder: &str) -> String {
    if Path::new(value).exists() {
        return value.into();
    }
    let name = value.rsplit(['\\', '/']).next().unwrap_or("");
    let local = home.join(folder).join(name);
    if local.is_file() {
        local.to_string_lossy().into()
    } else {
        value.into()
    }
}
fn stable_id(file: &Path, icon: &str, fallback: &str) -> String {
    // Defined FNV-1a, stable across toolchains, moves of the data directory and
    // insertion/reordering of unrelated rows. IconID is BitDock's own identity.
    let key = format!(
        "{}|{}",
        file.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase(),
        if icon.is_empty() { fallback } else { icon }
    );
    let hash = key.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    format!("bitdock-{hash:016x}")
}
pub fn apply(store: &mut Store, draft: Import, replace: bool) -> Result<usize, String> {
    let mut config = store.config.clone();
    let mut existing: HashSet<String> = config
        .items
        .iter()
        .flat_map(|i| std::iter::once(i).chain(i.children.iter().flatten()))
        .map(|i| i.id.clone())
        .collect();
    if replace {
        config.items = draft.items;
    } else {
        for mut item in draft.items {
            if let Some(old) = config
                .items
                .iter_mut()
                .find(|i| i.id == item.id && i.kind == "group" && item.kind == "group")
            {
                old.children.get_or_insert_with(Vec::new).extend(
                    item.children
                        .take()
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|i| existing.insert(i.id.clone())),
                );
            } else if existing.insert(item.id.clone()) {
                if let Some(children) = &mut item.children {
                    children.retain(|i| existing.insert(i.id.clone()));
                }
                config.items.push(item);
            }
        }
    }
    let count = config.count();
    let before = count;
    config.normalize();
    if config.count() != before {
        return Err("超过主栏 / 分类 60 项或总计 120 项容量，请选择替换或精简后重试".into());
    }
    store.backup("before-bitdock")?;
    let previous = std::mem::replace(&mut store.config, config);
    if let Err(e) = store.save() {
        store.config = previous;
        return Err(e);
    }
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::new_id;
    #[test]
    fn reordered_import_keeps_ids_and_merges_new_children() {
        let root = std::env::temp_dir().join(new_id());
        let data = root.join("Data");
        fs::create_dir_all(&data).unwrap();
        let main="<BitDock><List><IconID>ico1</IconID><Name>分类</Name><Class>MENU</Class></List></BitDock>";
        let child = |id: &str| {
            format!("<List><IconID>{id}</IconID><Name>{id}</Name><Class>COMPUTER</Class></List>")
        };
        fs::write(data.join("BitDock.xml"), main).unwrap();
        fs::write(
            data.join("ico1.xml"),
            format!("<BitDock>{}</BitDock>", child("ico2")),
        )
        .unwrap();
        let mut store = Store::load(root.join("profile")).unwrap();
        apply(&mut store, load(data.join("BitDock.xml")).unwrap(), false).unwrap();
        let count = store.config.count();
        apply(&mut store, load(data.join("BitDock.xml")).unwrap(), false).unwrap();
        assert_eq!(count, store.config.count());
        fs::write(
            data.join("ico1.xml"),
            format!("<BitDock>{}{}</BitDock>", child("ico3"), child("ico2")),
        )
        .unwrap();
        apply(&mut store, load(data.join("BitDock.xml")).unwrap(), false).unwrap();
        assert_eq!(count + 1, store.config.count());
        assert_eq!(
            store
                .config
                .items
                .last()
                .unwrap()
                .children
                .as_ref()
                .unwrap()
                .len(),
            2
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn xml_rejects_entities() {
        let p = std::env::temp_dir().join(new_id());
        fs::write(&p, "<!DOCTYPE BitDock><BitDock/>").unwrap();
        assert!(read_xml(&p).is_err());
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn xml_preserves_unicode_and_cdata() {
        let p = std::env::temp_dir().join(new_id());
        fs::write(&p,"<BitDock><List><Name>中文 &amp; 空格</Name><Path><![CDATA[C:\\应用\\a.exe]]></Path></List></BitDock>").unwrap();
        let rows = read_xml(&p).unwrap();
        assert_eq!(rows[0]["Name"], "中文 & 空格");
        assert_eq!(rows[0]["Path"], "C:\\应用\\a.exe");
        fs::remove_file(p).unwrap();
    }
}

use crate::{model::Settings, render::Image};
use std::path::Path;
pub const BUILTINS: [&[u8]; 4] = [
    include_bytes!("assets/wallpaper-0.jpg"),
    include_bytes!("assets/wallpaper-1.jpg"),
    include_bytes!("assets/wallpaper-2.jpg"),
    include_bytes!("assets/wallpaper-3.jpg"),
];
pub fn load(settings: &Settings, root: &Path) -> Option<Image> {
    if settings.background_mode == "solid" {
        return None;
    }
    let path = match settings.background_mode.as_str() {
        "custom" => Some(std::path::PathBuf::from(&settings.background_path)),
        "random" => Some(root.join("wallpaper-cache.jpg")),
        _ => None,
    };
    if let Some(path) = path {
        if std::fs::metadata(&path).is_ok_and(|m| m.len() <= 16 * 1024 * 1024) {
            if let Ok(bytes) = std::fs::read(path) {
                if let Some(image) = decode(&bytes, settings) {
                    return Some(image);
                }
            }
        }
    }
    decode(BUILTINS[settings.background_index as usize % 4], settings)
}
fn decode(bytes: &[u8], settings: &Settings) -> Option<Image> {
    let mut image = Image::bytes_sized(
        bytes,
        if settings.background_blur > 0. {
            640
        } else {
            1024
        },
    )?;
    let (w, h) = image.dimensions();
    let cover_scale = (976. / w as f32).max(691. / h as f32);
    image.background_effects(
        settings.background_blur / cover_scale,
        settings.background_opacity,
    );
    Some(image)
}

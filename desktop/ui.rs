use crate::model::{Config, Item, Rect, Settings};
use crate::render::{argb, Canvas, Image};
use std::collections::HashMap;

pub const INK: u32 = 0xff35393b;
pub const MUTED: u32 = 0xff878b8c;
const PANEL_BG: u32 = 0xffe8e9e6;
const ACCENT: u32 = 0xff4f9a8e;
const MINT: u32 = 0xffb7eee1;
#[derive(Clone, Debug)]
pub enum Action {
    Page(usize),
    Close,
    Minimize,
    Quit,
    Launch(String),
    Toggle(&'static str),
    Number(&'static str, f32),
    Choice(&'static str, String),
    Add(Option<String>),
    NewGroup,
    Edit(String),
    Remove(String),
    Move(String, Option<String>),
    Reorder(String, i32),
    ImportConfig,
    ExportConfig,
    BitDock,
    Refresh,
    Restore,
    PickIcon(String),
    PickColor(&'static str),
    Collapse(String),
    Row(String),
    MoveMenu(String),
    Volume,
    Mute,
    PickBackground,
    NextBackground,
    CheckUpdate,
    OpenProject,
    OpenLicense,
    UpdateOpen,
    UpdateLater,
    UpdateIgnore,
}
#[derive(Clone)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
    pub track: Option<(f32, f32)>,
}
impl Hit {
    pub fn button(rect: Rect, action: Action) -> Self {
        Self {
            rect,
            action,
            track: None,
        }
    }
}
pub fn glyph(item: &Item) -> &'static str {
    if item.kind == "builtin" && item.target == "sound" {
        return "\u{e767}";
    }
    match item.glyph.as_str() {
        "files" | "folder" => "\u{e8b7}",
        "browser" | "globe" => "\u{e774}",
        "code" => "\u{e943}",
        "music" => "\u{e8d6}",
        "image" => "\u{e91b}",
        "terminal" => "\u{e756}",
        "settings" => "\u{e713}",
        "trash" => "\u{e74d}",
        "game" => "\u{e7fc}",
        "chat" => "\u{e8f2}",
        "sound" | "volume" => "\u{e767}",
        _ => "\u{e71d}",
    }
}
pub fn item_icon(c: &mut Canvas, item: &Item, r: Rect, images: &HashMap<String, Image>) {
    if let Some(image) = images.get(&item.id) {
        c.image(image, r);
    } else if item.kind == "group" && item.icon_source != "glyph" {
        let tint = argb(&item.color, 225);
        c.round(
            Rect::new(r.x + r.w * 0.05, r.y + r.h * 0.16, r.w * 0.48, r.h * 0.28),
            r.w * 0.09,
            tint,
        );
        c.round(
            Rect::new(r.x, r.y + r.h * 0.26, r.w, r.h * 0.72),
            r.w * 0.16,
            tint,
        );
        c.stroke_round(
            Rect::new(r.x + 0.5, r.y + r.h * 0.26, r.w - 1., r.h * 0.71),
            r.w * 0.16,
            1.,
            0x88ffffff,
        );
        let children = item.children.as_deref().unwrap_or(&[]);
        if children.is_empty() {
            c.glyph(
                "\u{e71d}",
                Rect::new(r.x, r.y + r.h * 0.40, r.w, r.h * 0.45),
                r.w * 0.4,
                0xfff5faff,
            );
        } else {
            for (n, child) in children
                .iter()
                .filter(|i| i.kind != "separator")
                .take(4)
                .enumerate()
            {
                let size = r.w * 0.28;
                item_icon(
                    c,
                    child,
                    Rect::new(
                        r.x + r.w * 0.16 + (n % 2) as f32 * r.w * 0.39,
                        r.y + r.h * 0.35 + (n / 2) as f32 * r.h * 0.31,
                        size,
                        size,
                    ),
                    images,
                );
            }
        }
    } else {
        c.round(r, (r.w * 0.24).min(14.), argb(&item.color, 255));
        c.glyph(
            glyph(item),
            Rect::new(r.x, r.y + r.h * 0.22, r.w, r.h * 0.65),
            r.w * 0.52,
            0xfffbffff,
        );
    }
}
#[derive(Default)]
pub struct DockLayout {
    pub strip: Rect,
    pub bounds: Rect,
    pub icons: Vec<(String, Rect)>,
}
/// Keep edge-facing pixels in the backing window without counting transparent
/// paint space as part of the user's visible plate margin.
pub fn dock_outset(s: &Settings) -> f32 {
    let max_icon = s.icon_size * s.zoom / 100. * (1. + (s.magnification - 1.) * s.wave_strength);
    let reflection = if s.icon_reflection {
        max_icon * s.reflection_length / 100. + s.reflection_gap + s.click_height * 0.5
            - s.dock_inset
    } else {
        0.
    };
    let shadow = if s.dock_shadow { 11. } else { 0. };
    (reflection.max(shadow).max(0.) - s.edge_margin).max(0.)
}
pub fn dock_surface_along(s: &Settings, items: &[Item], available: f32) -> f32 {
    let desired = s.icon_size * s.zoom / 100.;
    let units = items
        .iter()
        .map(|i| if i.kind == "separator" { 0.28 } else { 1. })
        .sum::<f32>()
        .max(1.);
    let reserve = desired * (s.magnification - 1.) * s.wave_strength * (s.wave_range + 1.5);
    let margin = (s.dock_padding + 5.).max(16.);
    let content = desired * units
        + s.gap * items.len().saturating_sub(1) as f32
        + reserve
        + margin * 2.
        + 34.;
    let label = if s.show_labels && matches!(s.position.as_str(), "top" | "bottom") {
        items
            .iter()
            .map(|i| {
                (i.name.chars().count() as f32 * s.font_size + s.label_padding * 2. + 16.)
                    .clamp(80., s.label_max_width)
            })
            .fold(0f32, f32::max)
            + 32.
    } else {
        0.
    };
    (content.max(label).max(s.trigger_length + 32.).max(180.) + s.offset.abs() * 2.)
        .ceil()
        .min(available)
}
#[cfg(test)]
pub fn dock_layout(
    s: &Settings,
    items: &[Item],
    w: f32,
    h: f32,
    pointer: Option<(f32, f32)>,
) -> DockLayout {
    dock_layout_motion(s, items, w, h, pointer, 1.)
}
pub fn dock_layout_motion(
    s: &Settings,
    items: &[Item],
    w: f32,
    h: f32,
    pointer: Option<(f32, f32)>,
    motion: f32,
) -> DockLayout {
    let vertical = matches!(s.position.as_str(), "left" | "right");
    let along = if vertical { h } else { w };
    let desired = s.icon_size * s.zoom / 100.;
    let units = items
        .iter()
        .map(|i| if i.kind == "separator" { 0.28 } else { 1. })
        .sum::<f32>()
        .max(1.);
    let reserve = desired * (s.magnification - 1.) * s.wave_strength * (s.wave_range + 1.5);
    let along_margin = (s.dock_padding + 5.).max(16.);
    let fit = ((along - along_margin * 2. - 32.)
        / (desired * units + s.gap * items.len().saturating_sub(1) as f32 + reserve))
        .min(1.)
        .max(0.01);
    let size = desired * fit;
    // Measure the configured margin from the visible plate, not the window's
    // transparent padding. Reflections must not silently increase this gap.
    let anchor = s.dock_inset + s.edge_margin + dock_outset(s);
    let gap = s.gap * fit;
    let bases: Vec<f32> = items
        .iter()
        .map(|i| {
            if i.kind == "separator" {
                size * 0.28
            } else {
                size
            }
        })
        .collect();
    let total_base = bases.iter().sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let mut pos = ((along - total_base) / 2. + s.offset).clamp(
        along_margin,
        (along - total_base - along_margin).max(along_margin),
    );
    let mut sizes = Vec::new();
    let mut amounts = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let distance = pointer
            .map(|p| {
                ((if vertical { p.1 } else { p.0 }) - (pos + bases[i] / 2.)).abs() / (size + gap)
            })
            .unwrap_or(100.);
        let amount = if item.kind == "separator" || s.hover_effect == "none" {
            0.
        } else if s.hover_effect == "lift" {
            (1. - distance).clamp(0., 1.)
        } else {
            let t = (distance / s.wave_range).min(1.);
            // Raised cosine has zero velocity at both ends and a broad, calm crest.
            (0.5 + 0.5 * (t * std::f32::consts::PI).cos()).powf(1.15)
        } * motion.clamp(0., 1.)
            * s.wave_strength;
        amounts.push(amount);
        sizes.push(bases[i] * (1. + (s.magnification - 1.) * amount));
        pos += bases[i] + gap;
    }
    let total = sizes.iter().sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let mut pos = ((along - total) / 2. + s.offset).clamp(
        along_margin,
        (along - total - along_margin).max(along_margin),
    );
    let start = pos;
    let mut result = DockLayout::default();
    let mut minx = w;
    let mut miny = h;
    let mut maxx = 0f32;
    let mut maxy = 0f32;
    for (i, item) in items.iter().enumerate() {
        let art = if item.kind == "separator" {
            size
        } else {
            sizes[i]
        };
        let lift = s.wave_lift * amounts[i] * fit;
        let cross = match s.position.as_str() {
            "bottom" => h - anchor - art - lift,
            "top" => anchor + lift,
            "right" => w - anchor - art - lift,
            _ => anchor + lift,
        };
        let r = if vertical {
            Rect::new(cross, pos, art, sizes[i])
        } else {
            Rect::new(pos, cross, sizes[i], art)
        };
        minx = minx.min(r.x);
        miny = miny.min(r.y);
        maxx = maxx.max(r.x + r.w);
        maxy = maxy.max(r.y + r.h);
        result.icons.push((item.id.clone(), r));
        pos += sizes[i] + gap;
    }
    result.strip = if items.is_empty() {
        match s.position.as_str() {
            "top" => Rect::new(
                w / 2. - 60.,
                anchor - s.dock_inset,
                120.,
                size + 2. * s.dock_inset,
            ),
            "left" => Rect::new(
                anchor - s.dock_inset,
                h / 2. - 60.,
                size + 2. * s.dock_inset,
                120.,
            ),
            "right" => Rect::new(
                w - size - anchor - s.dock_inset,
                h / 2. - 60.,
                size + 2. * s.dock_inset,
                120.,
            ),
            _ => Rect::new(
                w / 2. - 60.,
                h - size - anchor - s.dock_inset,
                120.,
                size + 2. * s.dock_inset,
            ),
        }
    } else {
        match s.position.as_str() {
            // Reflections never change the plate's edge distance or thickness.
            // At very small margins their outer pixels can leave the work area.
            "top" => Rect::new(
                start - s.dock_padding,
                anchor - s.dock_inset,
                total + 2. * s.dock_padding,
                size + 2. * s.dock_inset,
            ),
            "left" => Rect::new(
                anchor - s.dock_inset,
                start - s.dock_padding,
                size + 2. * s.dock_inset,
                total + 2. * s.dock_padding,
            ),
            "right" => Rect::new(
                w - size - anchor - s.dock_inset,
                start - s.dock_padding,
                size + 2. * s.dock_inset,
                total + 2. * s.dock_padding,
            ),
            _ => Rect::new(
                start - s.dock_padding,
                h - size - anchor - s.dock_inset,
                total + 2. * s.dock_padding,
                size + 2. * s.dock_inset,
            ),
        }
    };
    let r = result.strip;
    result.bounds = if items.is_empty() {
        r
    } else {
        Rect::new(
            minx.min(r.x) - 3.,
            miny.min(r.y) - 3.,
            maxx.max(r.x + r.w) - minx.min(r.x) + 6.,
            maxy.max(r.y + r.h) - miny.min(r.y) + 6.,
        )
    };
    result
}
pub fn dock(
    c: &mut Canvas,
    s: &Settings,
    items: &[Item],
    images: &HashMap<String, Image>,
    pointer: Option<(f32, f32)>,
    hidden: bool,
) -> (DockLayout, Vec<Hit>) {
    dock_animated(c, s, items, images, pointer, hidden, 1.)
}
pub fn dock_animated(
    c: &mut Canvas,
    s: &Settings,
    items: &[Item],
    images: &HashMap<String, Image>,
    pointer: Option<(f32, f32)>,
    hidden: bool,
    motion: f32,
) -> (DockLayout, Vec<Hit>) {
    dock_effects(
        c,
        s,
        items,
        images,
        pointer,
        hidden,
        motion,
        &HashMap::new(),
        None,
    )
}
pub fn click_pose(s: &Settings, progress: f32) -> (f32, f32) {
    let t = progress.clamp(0., 1.);
    if s.reduce_motion || t >= 1. {
        return (0., 1.);
    }
    match s.click_effect.as_str() {
        "bounce" => (
            s.click_height * (t * std::f32::consts::PI * 2.).sin().abs() * (1. - t),
            1.,
        ),
        "pulse" => (
            0.,
            1. + 0.22 * (t * std::f32::consts::PI * 2.).sin() * (1. - t),
        ),
        _ => (0., 1.),
    }
}
pub fn reflection_cache(
    s: &Settings,
    items: &[Item],
    images: &HashMap<String, Image>,
) -> HashMap<String, Image> {
    let mut cache = HashMap::new();
    if !s.icon_reflection {
        return cache;
    }
    if let Ok(mut c) = Canvas::new(96, 96, 1.) {
        for item in items.iter().filter(|i| i.kind != "separator") {
            c.clear(0);
            item_icon(&mut c, item, Rect::new(0., 0., 96., 96.), images);
            if let Some(image) =
                c.reflection(&s.position, s.reflection_opacity, s.reflection_length)
            {
                cache.insert(item.id.clone(), image);
            }
        }
    }
    cache
}
pub fn dock_effects(
    c: &mut Canvas,
    s: &Settings,
    items: &[Item],
    images: &HashMap<String, Image>,
    pointer: Option<(f32, f32)>,
    hidden: bool,
    motion: f32,
    reflections: &HashMap<String, Image>,
    clicked: Option<(&str, f32)>,
) -> (DockLayout, Vec<Hit>) {
    c.clear(0);
    c.set_font_family(&s.font_family);
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    let mut layout = dock_layout_motion(s, items, w, h, pointer, motion);
    let mut hits = Vec::new();
    if hidden {
        let edge = dock_outset(s) + 3.;
        let r = match s.position.as_str() {
            "top" => Rect::new(
                w / 2. - s.trigger_length / 2.,
                edge,
                s.trigger_length,
                s.trigger_thickness,
            ),
            "left" => Rect::new(
                edge,
                h / 2. - s.trigger_length / 2.,
                s.trigger_thickness,
                s.trigger_length,
            ),
            "right" => Rect::new(
                w - s.trigger_thickness - edge,
                h / 2. - s.trigger_length / 2.,
                s.trigger_thickness,
                s.trigger_length,
            ),
            _ => Rect::new(
                w / 2. - s.trigger_length / 2.,
                h - s.trigger_thickness - edge,
                s.trigger_length,
                s.trigger_thickness,
            ),
        };
        c.round(r, 2., argb(&s.trigger_color, 190));
        layout.strip = r;
        layout.bounds = r;
        layout.icons.clear();
        return (layout, hits);
    }
    let r = layout.strip;
    if s.dock_shadow {
        c.shadow(r, s.radius, s.dock_shadow_opacity);
    }
    c.round(r, s.radius, argb(&s.dock_color, (s.opacity * 2.55) as u8));
    c.stroke_round(
        r,
        s.radius,
        s.dock_border_width,
        argb(&s.dock_border_color, 150),
    );
    for (item, (_, r)) in items.iter().zip(layout.icons.iter()) {
        if item.kind == "separator" {
            if matches!(s.position.as_str(), "left" | "right") {
                c.rect(
                    Rect::new(r.x + 5., r.y + r.h / 2., r.w - 10., 1.),
                    0x4090a2a6,
                );
            } else {
                c.rect(
                    Rect::new(r.x + r.w / 2., r.y + 7., 1., r.h - 14.),
                    0x4090a2a6,
                );
            }
            continue;
        }
        let (lift, scale) = clicked
            .filter(|(id, _)| *id == item.id)
            .map_or((0., 1.), |(_, t)| click_pose(s, t));
        let mut art = Rect::new(
            r.x - r.w * (scale - 1.) / 2.,
            r.y - r.h * (scale - 1.) / 2.,
            r.w * scale,
            r.h * scale,
        );
        match s.position.as_str() {
            "top" => art.y += lift,
            "left" => art.x += lift,
            "right" => art.x -= lift,
            _ => art.y -= lift,
        }
        item_icon(c, item, art, images);
        hits.push(Hit::button(*r, Action::Launch(item.id.clone())));
        if item.kind == "group" && s.show_group_indicator {
            c.circle(
                Rect::new(r.x + r.w / 2. - 1.5, r.y + r.h + 4., 3., 3.),
                0xff738d99,
            );
        }
        if s.icon_reflection {
            if let Some(image) = reflections.get(&item.id) {
                let length = r.w * s.reflection_length / 100.;
                let gap = s.reflection_gap + lift * 0.5;
                let mirror = match s.position.as_str() {
                    "top" => Rect::new(r.x, r.y - length - gap, r.w, length),
                    "left" => Rect::new(r.x - length - gap, r.y, length, r.h),
                    "right" => Rect::new(r.x + r.w + gap, r.y, length, r.h),
                    _ => Rect::new(r.x, r.y + r.h + gap, r.w, length),
                };
                c.image(image, mirror);
            }
        }
    }
    // Labels are drawn last so neighbours can never paint over a long name.
    if s.show_labels && motion > 0.8 {
        if let Some((item, (_, r))) = items.iter().zip(layout.icons.iter()).find(|(i, (_, r))| {
            i.kind != "separator" && pointer.is_some_and(|p| r.contains(p.0, p.1))
        }) {
            let maxw = (w - 32.).min(s.label_max_width).max(40.);
            let padding = s.label_padding;
            let (tw, th) =
                c.measure_text(&item.name, s.font_size, (maxw - padding * 2. - 4.).max(20.));
            let lw = (tw + padding * 2. + 4.).clamp(64., maxw);
            let lh = th + 18.;
            let label = match s.position.as_str() {
                "top" => Rect::new(
                    (r.x + r.w / 2. - lw / 2.).clamp(8., (w - lw - 8.).max(8.)),
                    r.y + r.h + s.label_gap,
                    lw,
                    lh,
                ),
                "left" => Rect::new(
                    r.x + r.w + s.label_gap,
                    (r.y + r.h / 2. - lh / 2.).clamp(8., (h - lh - 8.).max(8.)),
                    lw,
                    lh,
                ),
                "right" => Rect::new(
                    r.x - lw - s.label_gap,
                    (r.y + r.h / 2. - lh / 2.).clamp(8., (h - lh - 8.).max(8.)),
                    lw,
                    lh,
                ),
                _ => Rect::new(
                    (r.x + r.w / 2. - lw / 2.).clamp(8., (w - lw - 8.).max(8.)),
                    r.y - lh - s.label_gap,
                    lw,
                    lh,
                ),
            };
            if s.label_opacity > 0. {
                c.shadow(label, s.label_radius, 12.);
                c.round(
                    label,
                    s.label_radius,
                    argb(&s.label_color, (s.label_opacity * 2.55) as u8),
                );
            }
            c.wrapped_text(
                &item.name,
                Rect::new(
                    label.x + padding,
                    label.y + 8.,
                    label.w - padding * 2.,
                    label.h - 12.,
                ),
                s.font_size,
                argb(&s.label_text_color, 255),
                1,
            );
        }
    }
    if items.is_empty() {
        button(
            c,
            &mut hits,
            layout.strip,
            "添加应用",
            Action::Add(None),
            true,
        );
    }
    (layout, hits)
}
pub fn group_row(s: &Settings) -> f32 {
    s.group_icon_size.max(s.group_font_size + 10.)
        + if matches!(s.group_layout.as_str(), "stack" | "fan") {
            s.stack_gap
        } else {
            s.group_gap + 4.
        }
}
pub fn group_content_height(s: &Settings, count: usize) -> f32 {
    if s.group_layout == "grid" {
        count.div_ceil(s.grid_columns as usize) as f32
            * (s.group_icon_size + s.group_font_size + s.group_gap + 24.)
            + 84.
    } else {
        count as f32 * group_row(s) + if s.group_layout == "list" { 84. } else { 54. }
    }
}
pub fn group_anchor_x(s: &Settings, w: f32) -> f32 {
    if matches!(s.group_layout.as_str(), "stack" | "fan") {
        w - s.group_icon_size / 2. - 14.
    } else {
        w / 2.
    }
}
pub fn group_size(s: &Settings, count: usize, work_h: f32) -> (f32, f32) {
    let grid = s.group_layout == "grid";
    let cap = if grid {
        (s.menu_visible_rows / 2.).ceil()
            * (s.group_icon_size + s.group_font_size + s.group_gap + 24.)
            + 84.
    } else {
        s.menu_visible_rows * group_row(s) + if s.group_layout == "list" { 84. } else { 54. }
    };
    let w = match s.group_layout.as_str() {
        "grid" => (s.grid_columns * (s.group_icon_size + 60.) + 44.).max(280.),
        "stack" => s.stack_label_width + s.group_icon_size + 42.,
        "fan" => s.stack_label_width + s.group_icon_size + s.fan_curve + 42.,
        _ => s.group_width,
    };
    (
        w,
        group_content_height(s, count)
            .max(112.)
            .min(cap)
            .min((work_h - 32.).max(112.)),
    )
}
pub fn group(
    c: &mut Canvas,
    s: &Settings,
    item: &Item,
    images: &HashMap<String, Image>,
    scroll: f32,
) -> Vec<Hit> {
    group_animated(c, s, item, images, scroll, 1., None)
}
pub fn group_animated(
    c: &mut Canvas,
    s: &Settings,
    item: &Item,
    images: &HashMap<String, Image>,
    scroll: f32,
    progress: f32,
    hover: Option<(f32, f32)>,
) -> Vec<Hit> {
    c.clear(0);
    c.set_font_family(&s.font_family);
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    let mut hits = Vec::new();
    let t = progress.clamp(0., 1.);
    let ease = 1. - (1. - t).powi(3);
    let bounce = 1. + 0.035 * (t * std::f32::consts::PI).sin() * (1. - t);
    let state = c.save_transform();
    let anchor = match s.position.as_str() {
        "top" => (group_anchor_x(s, w), 10.),
        "left" => (10., h / 2.),
        "right" => (w - 10., h / 2.),
        _ => (group_anchor_x(s, w), h - 10.),
    };
    c.scale_about(anchor.0, anchor.1, (0.82 + 0.18 * ease) * bounce);
    if matches!(s.group_layout.as_str(), "stack" | "fan") {
        let hits = stack_group(c, s, item, images, scroll, t, hover);
        c.restore_transform(state);
        return hits;
    }
    let r = Rect::new(10., 10., w - 20., h - 20.);
    if s.group_shadow {
        c.shadow(r, s.group_radius, s.dock_shadow_opacity);
    }
    c.round(
        r,
        s.group_radius,
        argb(&s.group_color, (s.group_opacity * 2.55) as u8),
    );
    c.stroke_round(
        r,
        s.group_radius,
        s.group_border_width,
        argb(&s.group_border_color, 155),
    );
    let rgb = argb(&s.group_color, 255);
    let dark = ((rgb >> 16) & 255) * 299 + ((rgb >> 8) & 255) * 587 + (rgb & 255) * 114 < 130000;
    let ink = argb(&s.group_text_color, 255);
    c.text(
        &item.name,
        Rect::new(28., 26., w - 94., 26.),
        16.,
        ink,
        true,
        0,
    );
    let close = Rect::new(w - 53., 22., 28., 28.);
    c.round(close, 10., if dark { 0x18ffffff } else { 0x160e2338 });
    c.glyph(
        "\u{e70d}",
        Rect::new(close.x, close.y + 8., 28., 18.),
        12.,
        ink,
    );
    hits.push(Hit::button(close, Action::Close));
    let children = item.children.as_deref().unwrap_or(&[]);
    let grid = s.group_layout == "grid";
    let row = group_row(s);
    let clip = c.save_transform();
    c.clip(Rect::new(20., 62., w - 40., h - 78.));
    for (i, child) in children.iter().enumerate() {
        let delay = (i.min(8) as f32 * 0.025).min(0.2);
        let local = ((t - delay) / (1. - delay)).clamp(0., 1.);
        let shift = (1. - local).powi(3) * 22.;
        let r = if grid {
            let columns = s.grid_columns as usize;
            let cell = (w - 44.) / s.grid_columns;
            Rect::new(
                22. + (i % columns) as f32 * cell,
                68. + (i / columns) as f32
                    * (s.group_icon_size + s.group_font_size + s.group_gap + 24.)
                    - scroll
                    + shift,
                cell,
                s.group_icon_size + s.group_font_size + 28.,
            )
        } else {
            let fan = if s.group_layout == "fan" {
                let v = i as f32 / (children.len().max(2) - 1) as f32;
                (v * std::f32::consts::PI).sin() * 22.
            } else {
                0.
            };
            Rect::new(
                22. + fan,
                65. + i as f32 * row - scroll + shift,
                w - 44. - fan,
                row - 6.,
            )
        };
        if r.y + r.h < 62. || r.y > h - 18. {
            continue;
        }
        if child.kind == "separator" {
            c.rect(Rect::new(34., r.y + r.h / 2., w - 68., 1.), 0x2595afb1);
            continue;
        }
        let over = hover.is_some_and(|p| r.contains(p.0, p.1));
        if over {
            c.round(r, 12., if dark { 0x24ffffff } else { 0x507eabb1 });
        } else if s.group_layout == "stack" {
            c.round(r, 12., if dark { 0x0affffff } else { 0x24ffffff });
        }
        if grid {
            let ir = Rect::new(
                r.x + (r.w - s.group_icon_size) / 2.,
                r.y + 5.,
                s.group_icon_size,
                s.group_icon_size,
            );
            item_icon(c, child, ir, images);
            c.text(
                &child.name,
                Rect::new(
                    r.x + 3.,
                    ir.y + ir.h + 9.,
                    r.w - 6.,
                    s.group_font_size + 12.,
                ),
                s.group_font_size,
                ink,
                false,
                1,
            );
        } else {
            let icon = Rect::new(
                r.x + 10.,
                r.y + (r.h - s.group_icon_size) / 2.,
                s.group_icon_size,
                s.group_icon_size,
            );
            item_icon(c, child, icon, images);
            c.text(
                &child.name,
                Rect::new(
                    icon.x + icon.w + 14.,
                    r.y + (r.h - s.group_font_size - 8.) / 2.,
                    r.w - icon.w - 38.,
                    s.group_font_size + 14.,
                ),
                s.group_font_size,
                ink,
                false,
                0,
            );
        }
        let hit = Rect::new(
            r.x,
            r.y.max(62.),
            r.w,
            (r.y + r.h).min(h - 18.) - r.y.max(62.),
        );
        if local > 0.15 {
            hits.push(Hit::button(hit, Action::Launch(child.id.clone())));
        }
    }
    c.restore_transform(clip);
    if children.is_empty() {
        c.text(
            "把应用拖入这个分类",
            Rect::new(30., 84., w - 60., 28.),
            13.,
            ink,
            false,
            1,
        );
    }
    if s.show_group_add_button {
        button(
            c,
            &mut hits,
            Rect::new(24., h - 43., 26., 24.),
            "+",
            Action::Add(Some(item.id.clone())),
            false,
        );
    }
    c.restore_transform(state);
    hits
}
fn stack_group(
    c: &mut Canvas,
    s: &Settings,
    item: &Item,
    images: &HashMap<String, Image>,
    scroll: f32,
    progress: f32,
    hover: Option<(f32, f32)>,
) -> Vec<Hit> {
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    let mut hits = Vec::new();
    let icon_base = w - s.group_icon_size - 14.;
    let icon_x = icon_base;
    let back = Rect::new(icon_x - 50., 10., s.group_icon_size + 50., 28.);
    c.round(
        back,
        s.group_radius.min(16.),
        argb(&s.group_color, (s.group_opacity * 2.55) as u8),
    );
    c.text(
        "返回",
        Rect::new(back.x + 8., 15., 38., 20.),
        s.group_font_size,
        argb(&s.group_text_color, 255),
        false,
        1,
    );
    c.circle(
        Rect::new(icon_x + (s.group_icon_size - 28.) / 2., 10., 28., 28.),
        0xff56616a,
    );
    c.glyph(
        "\u{e72b}",
        Rect::new(icon_x, 16., s.group_icon_size, 20.),
        16.,
        0xffffffff,
    );
    hits.push(Hit::button(back, Action::Close));
    let row = group_row(s);
    let clip = c.save_transform();
    c.clip(Rect::new(8., 44., w - 16., h - 54.));
    let children = item.children.as_deref().unwrap_or(&[]);
    for (i, child) in children.iter().enumerate() {
        let y =
            46. + i as f32 * row - scroll + (1. - progress).powi(3) * (18. + i.min(8) as f32 * 3.);
        if y + row < 44. || y > h - 10. {
            continue;
        }
        if child.kind == "separator" {
            continue;
        }
        let visible = (i as f32 - scroll / row).max(0.);
        let visible_count = (children.len() as f32).min(s.menu_visible_rows).max(2.);
        let curve = if s.group_layout == "fan" {
            ((1. - visible / (visible_count - 1.)).clamp(0., 1.) * std::f32::consts::FRAC_PI_2)
                .sin()
                * s.fan_curve
        } else {
            0.
        };
        let icon_x = icon_base - curve;
        let max_width = s.stack_label_width.min(icon_x - 16.).max(40.);
        let (tw, _) = c.measure_text(&child.name, s.group_font_size, 2000.);
        let width = (tw + 18.).min(max_width);
        let height = (s.group_font_size + 12.).min(row - 2.);
        let pill = Rect::new(
            icon_x - 8. - width,
            y + (s.group_icon_size - height) / 2.,
            width,
            height,
        );
        let icon = Rect::new(icon_x, y, s.group_icon_size, s.group_icon_size);
        let over = hover
            .is_some_and(|p| Rect::new(pill.x, y, w - 20. - pill.x, row - 4.).contains(p.0, p.1));
        if s.group_shadow {
            c.shadow(pill, s.group_radius, 10.);
        }
        c.round(
            pill,
            s.group_radius,
            argb(&s.group_color, (s.group_opacity * 2.55) as u8),
        );
        c.stroke_round(
            pill,
            s.group_radius,
            s.group_border_width,
            argb(&s.group_border_color, 155),
        );
        if over {
            c.stroke_round(pill, s.group_radius, 1.5, 0xff8aafdf);
        }
        c.text(
            &child.name,
            Rect::new(pill.x + 8., pill.y + 4., pill.w - 16., pill.h - 4.),
            s.group_font_size,
            argb(&s.group_text_color, 255),
            false,
            1,
        );
        item_icon(c, child, icon, images);
        let hit = Rect::new(
            pill.x,
            y.max(44.),
            w - 20. - pill.x,
            ((y + row - 2.).min(h - 10.) - y.max(44.)).max(0.),
        );
        hits.push(Hit::button(hit, Action::Launch(child.id.clone())));
    }
    c.restore_transform(clip);
    if children.is_empty() {
        c.round(
            Rect::new(24., 72., w - 48., 42.),
            s.group_radius,
            argb(&s.group_color, (s.group_opacity * 2.55) as u8),
        );
        c.text(
            "把应用拖入这个分类",
            Rect::new(30., 84., w - 60., 24.),
            13.,
            argb(&s.group_text_color, 255),
            false,
            1,
        );
    }
    if s.show_group_add_button {
        button(
            c,
            &mut hits,
            Rect::new(24., h - 43., 26., 24.),
            "+",
            Action::Add(Some(item.id.clone())),
            false,
        );
    }
    hits
}
pub fn context_menu(
    c: &mut Canvas,
    title: &str,
    actions: &[(String, Action)],
    hover: Option<usize>,
) -> Vec<Hit> {
    c.clear(0);
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    let panel = Rect::new(8., 8., w - 16., h - 16.);
    c.shadow(panel, 16., 18.);
    c.round(panel, 16., 0xfcf7f9f7);
    c.stroke_round(panel, 16., 1., 0xb0ffffff);
    c.text(
        title,
        Rect::new(24., 21., w - 48., 24.),
        12.,
        MUTED,
        true,
        0,
    );
    let mut hits = Vec::new();
    for (i, (label, action)) in actions.iter().enumerate() {
        let row = ((h - 68.) / actions.len().max(1) as f32).min(34.);
        let r = Rect::new(16., 54. + i as f32 * row, w - 32., row - 2.);
        if hover == Some(i) {
            c.round(r, 9., MINT);
        }
        c.text(
            label,
            Rect::new(r.x + 12., r.y + (row - 21.) / 2., r.w - 24., 23.),
            13.,
            if matches!(action, Action::Remove(_) | Action::Quit) {
                0xffad5358
            } else {
                INK
            },
            false,
            0,
        );
        hits.push(Hit::button(r, action.clone()));
    }
    hits
}
pub fn update_dialog(c: &mut Canvas, release: &crate::network::Release, scroll: f32) -> Vec<Hit> {
    c.clear(0);
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    c.shadow(Rect::new(10., 10., w - 20., h - 20.), 22., 22.);
    c.round(Rect::new(10., 10., w - 20., h - 20.), 22., 0xffeef1ec);
    c.round(Rect::new(32., 32., 44., 44.), 14., MINT);
    c.glyph("\u{e895}", Rect::new(32., 42., 44., 30.), 22., INK);
    c.text(
        "发现新版本",
        Rect::new(92., 32., w - 124., 32.),
        23.,
        INK,
        true,
        0,
    );
    c.text(
        &format!(
            "当前 {}    →    最新 {}",
            env!("CARGO_PKG_VERSION"),
            release.tag_name
        ),
        Rect::new(92., 69., w - 124., 25.),
        12.,
        MUTED,
        false,
        0,
    );
    let notes = Rect::new(32., 116., w - 64., h - 218.);
    c.round(notes, 14., 0xfffcfdfa);
    let state = c.save_transform();
    c.clip(notes);
    let (_, height) = c.measure_text(&release.body, 13., notes.w - 36.);
    c.wrapped_text(
        &release.body,
        Rect::new(
            notes.x + 18.,
            notes.y + 16. - scroll,
            notes.w - 36.,
            height + 30.,
        ),
        13.,
        INK,
        0,
    );
    c.restore_transform(state);
    let mut hits = vec![];
    for (i, (label, action)) in [
        ("忽略此版本", Action::UpdateIgnore),
        ("稍后提醒", Action::UpdateLater),
        ("前往更新", Action::UpdateOpen),
    ]
    .into_iter()
    .enumerate()
    {
        button(
            c,
            &mut hits,
            Rect::new(
                32. + i as f32 * (w - 52.) / 3.,
                h - 78.,
                (w - 82.) / 3.,
                40.,
            ),
            label,
            action,
            i == 2,
        );
    }
    hits
}
pub fn volume(c: &mut Canvas, level: f32, muted: bool, available: bool) -> Vec<Hit> {
    c.clear(0);
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    let r = Rect::new(8., 8., w - 16., h - 16.);
    c.shadow(r, 22., 9.);
    c.round(r, 22., 0xfffdfefd);
    c.stroke_round(r, 22., 0.8, 0xffe2e8e4);
    let track = Rect::new(w / 2. - 5., 52., 10., h - 110.);
    c.round(track, 5., 0xffe9eeeb);
    let state = c.save_transform();
    // Clip the fill using the same pill, preserving round corners at 100%.
    let filled = track.h * level.clamp(0., 100.) / 100.;
    c.clip(Rect::new(
        track.x,
        track.y + track.h - filled,
        track.w,
        filled,
    ));
    c.round(track, 5., if muted { 0xffc6ceca } else { ACCENT });
    c.restore_transform(state);
    let thumb = Rect::new(w / 2. - 8., track.y + track.h - filled - 8., 16., 16.);
    c.circle(thumb, 0xffffffff);
    c.stroke_round(thumb, 8., 1.2, if muted { 0xffc6ceca } else { ACCENT });
    let caption = if available {
        format!("{level:.0}%")
    } else {
        "无设备".into()
    };
    c.text(
        &caption,
        Rect::new(10., 22., w - 20., 22.),
        12.,
        INK,
        true,
        1,
    );
    let mute = Rect::new(w / 2. - 16., h - 48., 32., 32.);
    c.circle(mute, if muted { 0xffd9f2e8 } else { 0xfff0f3f0 });
    c.glyph(
        if muted { "\u{e74f}" } else { "\u{e767}" },
        Rect::new(mute.x, mute.y + 8., mute.w, 22.),
        16.,
        if muted { ACCENT } else { INK },
    );
    if !available {
        return Vec::new();
    }
    vec![
        Hit {
            rect: Rect::new(w / 2. - 18., track.y, 36., track.h),
            action: Action::Number("volume", level),
            track: Some((0., 100.)),
        },
        Hit::button(mute, Action::Mute),
    ]
}
fn button(
    c: &mut Canvas,
    hits: &mut Vec<Hit>,
    r: Rect,
    label: &str,
    action: Action,
    primary: bool,
) {
    c.round(r, 11., if primary { MINT } else { 0xffeeefec });
    c.stroke_round(r, 11., 0.7, if primary { 0xff9ddacc } else { 0xffe4e6e1 });
    c.text(
        label,
        Rect::new(r.x + 8., r.y + (r.h - 18.) / 2., r.w - 16., 22.),
        12.,
        INK,
        primary,
        1,
    );
    hits.push(Hit::button(r, action));
}
fn card(c: &mut Canvas, r: Rect, title: &str, caption: &str) {
    c.round(r, 22., 0xfffcfdfa);
    c.stroke_round(r, 22., 0.8, 0xffdcded8);
    c.text(
        title,
        Rect::new(r.x + 24., r.y + 22., r.w - 48., 27.),
        16.,
        INK,
        true,
        0,
    );
    if !caption.is_empty() {
        c.text(
            caption,
            Rect::new(r.x + 24., r.y + 52., r.w - 48., 22.),
            11.,
            MUTED,
            false,
            0,
        );
    }
}
fn toggle(
    c: &mut Canvas,
    hits: &mut Vec<Hit>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    desc: &str,
    key: &'static str,
    on: bool,
) {
    c.text(label, Rect::new(x, y, w - 80., 24.), 13., INK, true, 0);
    c.text(
        desc,
        Rect::new(x, y + 27., w - 80., 20.),
        11.,
        MUTED,
        false,
        0,
    );
    let r = Rect::new(x + w - 54., y + 9., 48., 28.);
    c.round(r, 14., if on { 0xff666f6a } else { 0xffe1e3de });
    c.stroke_round(r, 14., 0.7, if on { 0xff59635e } else { 0xffd6d9d2 });
    let knob = Rect::new(r.x + if on { 23. } else { 3. }, r.y + 3., 22., 22.);
    c.circle(knob, 0xfffcfdf9);
    c.stroke_round(knob, 11., 0.7, 0xffd2d7ce);
    if on {
        c.circle(Rect::new(knob.x + 7., knob.y + 7., 8., 8.), 0xffc3eadc);
    }
    hits.push(Hit::button(Rect::new(x, y, w, 52.), Action::Toggle(key)));
}
fn slider(
    c: &mut Canvas,
    hits: &mut Vec<Hit>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    key: &'static str,
    value: f32,
    min: f32,
    max: f32,
    unit: &str,
) {
    c.text(label, Rect::new(x, y, w - 80., 23.), 13., INK, false, 0);
    c.text(
        &if matches!(key, "dockBorderWidth" | "waveRange") {
            format!("{value:.1} {unit}")
        } else {
            format!("{value:.0} {unit}")
        },
        Rect::new(x + w - 90., y, 90., 23.),
        12.,
        0xff62958e,
        true,
        2,
    );
    let r = Rect::new(x, y + 34., w, 20.);
    let progress = ((value - min) / (max - min)).clamp(0., 1.);
    let track = Rect::new(r.x, r.y + 3., r.w, 14.);
    c.round(track, 7., 0xffe7e9e3);
    let fill = (r.w * progress).max(14.);
    c.round(Rect::new(track.x, track.y, fill, track.h), 7., 0xff7e9990);
    c.circle(
        Rect::new(track.x + fill - 11., track.y + 3., 8., 8.),
        0xffeffaf4,
    );
    hits.push(Hit {
        rect: r,
        action: Action::Number(key, value),
        track: Some((min, max)),
    });
}
fn choices(
    c: &mut Canvas,
    hits: &mut Vec<Hit>,
    r: Rect,
    key: &'static str,
    value: &str,
    options: &[(&str, &str)],
) {
    let gap = 6.;
    let width = (r.w - gap * (options.len() - 1) as f32) / options.len() as f32;
    for (i, (id, label)) in options.iter().enumerate() {
        let b = Rect::new(r.x + i as f32 * (width + gap), r.y, width, r.h);
        button(
            c,
            hits,
            b,
            label,
            Action::Choice(key, (*id).into()),
            value == *id,
        );
    }
}
fn palette(c: &mut Canvas, hits: &mut Vec<Hit>, r: Rect, key: &'static str, value: &str) {
    let colors = [
        "#edf3fa", "#eaf3f0", "#d6e5f9", "#d8d5ee", "#f3dbe3", "#f6e5d0", "#a6b8cc", "#293849",
        "#ffffff", "#8eafaa", "#b1a4c9", "#111820",
    ];
    let step = (r.w / 6.).min(48.);
    for (i, color) in colors.iter().enumerate() {
        let sw = Rect::new(
            r.x + (i % 6) as f32 * step,
            r.y + (i / 6) as f32 * 34.,
            25.,
            25.,
        );
        c.circle(sw, argb(color, 255));
        if value.eq_ignore_ascii_case(color) {
            c.stroke_round(Rect::new(sw.x - 3., sw.y - 3., 31., 31.), 16., 2., ACCENT);
        } else {
            c.stroke_round(sw, 13., 1., 0xffd0d5cc);
        }
        hits.push(Hit::button(sw, Action::Choice(key, (*color).into())));
    }
    button(
        c,
        hits,
        Rect::new(r.x, r.y + 72., r.w, 30.),
        &format!("自定义颜色  {}", value.to_uppercase()),
        Action::PickColor(key),
        false,
    );
}
pub fn panel_rows(config: &Config) -> Vec<(&Item, bool)> {
    let mut rows = Vec::new();
    for item in &config.items {
        rows.push((item, false));
        if !item.collapsed {
            for child in item.children.iter().flatten() {
                rows.push((child, true));
            }
        }
    }
    rows
}
pub fn panel_scroll_max(config: &Config, page: usize) -> f32 {
    match page {
        1 => 1460.,
        2 => 1780.,
        4 => 180.,
        5 => 984.,
        3 => (panel_rows(config).len() as f32 * 58. - 360.).max(0.),
        _ => 0.,
    }
}
pub const PAGES: [(&str, &str); 7] = [
    ("工作台", "\u{e80f}"),
    ("Dock 外观", "\u{e790}"),
    ("动效与交互", "\u{e7c1}"),
    ("应用与分类", "\u{e71d}"),
    ("桌面美化", "\u{e7f4}"),
    ("通用设置", "\u{e713}"),
    ("开源介绍", "\u{e946}"),
];
fn color_row(
    c: &mut Canvas,
    hits: &mut Vec<Hit>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    key: &'static str,
    color: &str,
) {
    c.circle(Rect::new(x, y + 6., 22., 22.), argb(color, 255));
    c.stroke_round(Rect::new(x, y + 6., 22., 22.), 11., 0.8, 0xffcbd6e4);
    c.text(
        label,
        Rect::new(x + 32., y + 8., w - 110., 24.),
        12.,
        INK,
        false,
        0,
    );
    button(
        c,
        hits,
        Rect::new(x + w - 72., y, 72., 34.),
        "调色",
        Action::PickColor(key),
        false,
    );
}
fn extra_settings(
    c: &mut Canvas,
    hits: &mut Vec<Hit>,
    config: &Config,
    page: usize,
    left: f32,
    top: f32,
    main: f32,
    right: f32,
    side: f32,
) {
    let s = &config.settings;
    let lx = left + 24.;
    let rx = right + 24.;
    let lw = main - 48.;
    let rw = side - 48.;
    if page == 1 {
        let y = top + 730.;
        card(
            c,
            Rect::new(left, y, main, 550.),
            "名称标签",
            "背景、文字和距离分别设置，0% 为透明背景",
        );
        let preset = if s.label_opacity == 0. {
            "clear"
        } else if s.label_color == "#293849" {
            "dark"
        } else {
            "light"
        };
        choices(
            c,
            hits,
            Rect::new(lx, y + 82., lw, 34.),
            "labelPreset",
            preset,
            &[
                ("light", "白底黑字"),
                ("dark", "深底白字"),
                ("clear", "透明背景"),
            ],
        );
        color_row(
            c,
            hits,
            lx,
            y + 130.,
            lw,
            "背景颜色",
            "labelColor",
            &s.label_color,
        );
        color_row(
            c,
            hits,
            lx,
            y + 176.,
            lw,
            "文字颜色",
            "labelTextColor",
            &s.label_text_color,
        );
        for (i, (label, key, value, min, max, unit)) in [
            (
                "背景不透明度",
                "labelOpacity",
                s.label_opacity,
                0.,
                100.,
                "%",
            ),
            ("名称字号", "fontSize", s.font_size, 10., 24., "px"),
            ("标签圆角", "labelRadius", s.label_radius, 0., 30., "px"),
            ("与图标的距离", "labelGap", s.label_gap, 0., 40., "px"),
        ]
        .into_iter()
        .enumerate()
        {
            slider(
                c,
                hits,
                lx,
                y + 240. + i as f32 * 80.,
                lw,
                label,
                key,
                value,
                min,
                max,
                unit,
            );
        }
        card(
            c,
            Rect::new(right, y, side, 550.),
            "图标倒影",
            "镜像、渐隐和间距",
        );
        toggle(
            c,
            hits,
            rx,
            y + 82.,
            rw,
            "显示倒影",
            "四个停靠方向均支持",
            "iconReflection",
            s.icon_reflection,
        );
        for (i, (label, key, value, min, max, unit)) in [
            (
                "倒影不透明度",
                "reflectionOpacity",
                s.reflection_opacity,
                0.,
                80.,
                "%",
            ),
            (
                "倒影长度",
                "reflectionLength",
                s.reflection_length,
                10.,
                70.,
                "%",
            ),
            ("倒影间距", "reflectionGap", s.reflection_gap, 0., 12., "px"),
        ]
        .into_iter()
        .enumerate()
        {
            slider(
                c,
                hits,
                rx,
                y + 164. + i as f32 * 91.,
                rw,
                label,
                key,
                value,
                min,
                max,
                unit,
            );
        }
        let y = top + 1300.;
        card(
            c,
            Rect::new(left, y, main, 300.),
            "布局微调",
            "位置与整体缩放",
        );
        slider(
            c,
            hits,
            lx,
            y + 82.,
            lw,
            "沿屏幕偏移",
            "offset",
            s.offset,
            -600.,
            600.,
            "px",
        );
        slider(
            c,
            hits,
            lx,
            y + 171.,
            lw,
            "整体缩放",
            "zoom",
            s.zoom,
            70.,
            140.,
            "%",
        );
        card(
            c,
            Rect::new(right, y, side, 300.),
            "显示器",
            "选择 Dock 所在屏幕",
        );
        choices(
            c,
            hits,
            Rect::new(rx, y + 82., rw, 34.),
            "displayId",
            &s.display_id,
            &[("primary", "主屏幕")],
        );
        let monitors = crate::platform::monitors();
        for i in 0..monitors.len().min(4) {
            button(
                c,
                hits,
                Rect::new(
                    rx + (i % 2) as f32 * (rw + 8.) / 2.,
                    y + 134. + (i / 2) as f32 * 45.,
                    (rw - 8.) / 2.,
                    34.,
                ),
                &format!("屏幕 {}", i + 1),
                Action::Choice("displayId", i.to_string()),
                s.display_id == i.to_string(),
            );
        }

        let y = top + 1618.;
        card(
            c,
            Rect::new(left, y, main, 310.),
            "底板留白",
            "调整图标与底板边缘的距离",
        );
        slider(
            c,
            hits,
            lx,
            y + 82.,
            lw,
            "首尾留白",
            "dockPadding",
            s.dock_padding,
            4.,
            40.,
            "px",
        );
        slider(
            c,
            hits,
            lx,
            y + 168.,
            lw,
            "两侧留白",
            "dockInset",
            s.dock_inset,
            4.,
            28.,
            "px",
        );
        card(
            c,
            Rect::new(right, y, side, 310.),
            "标签尺寸",
            "控制长名称的换行和文字留白",
        );
        slider(
            c,
            hits,
            rx,
            y + 82.,
            rw,
            "标签最大宽度",
            "labelMaxWidth",
            s.label_max_width,
            120.,
            560.,
            "px",
        );
        slider(
            c,
            hits,
            rx,
            y + 168.,
            rw,
            "标签水平留白",
            "labelPadding",
            s.label_padding,
            4.,
            24.,
            "px",
        );
    } else if page == 2 {
        let y = top + 766.;
        card(
            c,
            Rect::new(left, y, main, 330.),
            "点击动效",
            "点击入口时播放，结束后停止绘制",
        );
        choices(
            c,
            hits,
            Rect::new(lx, y + 80., lw, 34.),
            "clickEffect",
            &s.click_effect,
            &[("bounce", "弹跳"), ("pulse", "脉冲"), ("none", "关闭")],
        );
        slider(
            c,
            hits,
            lx,
            y + 135.,
            lw,
            "动效时长",
            "clickDuration",
            s.click_duration,
            200.,
            1600.,
            "ms",
        );
        slider(
            c,
            hits,
            lx,
            y + 216.,
            lw,
            "弹跳高度",
            "clickHeight",
            s.click_height,
            4.,
            48.,
            "px",
        );
        card(
            c,
            Rect::new(right, y, side, 330.),
            "显示层级",
            "正常模式保留窗口遮挡关系",
        );
        choices(
            c,
            hits,
            Rect::new(rx, y + 80., rw, 34.),
            "dockLayer",
            &s.dock_layer,
            &[("top", "顶层"), ("normal", "正常"), ("bottom", "底层")],
        );
        toggle(
            c,
            hits,
            rx,
            y + 137.,
            rw,
            "悬停临时置顶",
            "仅在 Dock 未被遮挡时",
            "hoverRaise",
            s.hover_raise,
        );
        toggle(
            c,
            hits,
            rx,
            y + 222.,
            rw,
            "全屏时避让",
            "全屏应用不触发 Dock",
            "hideFullscreen",
            s.hide_fullscreen,
        );
        let y = top + 1114.;
        card(
            c,
            Rect::new(left, y, main, 500.),
            "分类菜单表面",
            "堆叠为独立文字标签；其他布局为整块面板",
        );
        color_row(
            c,
            hits,
            lx,
            y + 80.,
            lw,
            "菜单背景",
            "groupColor",
            &s.group_color,
        );
        color_row(
            c,
            hits,
            lx,
            y + 126.,
            lw,
            "菜单文字",
            "groupTextColor",
            &s.group_text_color,
        );
        color_row(
            c,
            hits,
            lx,
            y + 172.,
            lw,
            "菜单描边",
            "groupBorderColor",
            &s.group_border_color,
        );
        for (i, (label, key, value, min, max, unit)) in [
            (
                "菜单不透明度",
                "groupOpacity",
                s.group_opacity,
                0.,
                100.,
                "%",
            ),
            ("菜单圆角", "groupRadius", s.group_radius, 0., 32., "px"),
            (
                "菜单描边宽度",
                "groupBorderWidth",
                s.group_border_width,
                0.,
                4.,
                "px",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            slider(
                c,
                hits,
                lx,
                y + 230. + i as f32 * 80.,
                lw,
                label,
                key,
                value,
                min,
                max,
                unit,
            );
        }
        card(
            c,
            Rect::new(right, y, side, 500.),
            "菜单与触发条",
            "独立菜单间距和网格列数",
        );
        toggle(
            c,
            hits,
            rx,
            y + 80.,
            rw,
            "菜单阴影",
            "独立控制分类投影",
            "groupShadow",
            s.group_shadow,
        );
        for (i, (label, key, value, min, max, unit)) in [
            ("列表行间距", "groupGap", s.group_gap, 0., 28., "px"),
            ("网格列数", "gridColumns", s.grid_columns, 2., 8., "列"),
            (
                "触发条长度",
                "triggerLength",
                s.trigger_length,
                32.,
                600.,
                "px",
            ),
            (
                "触发条厚度",
                "triggerThickness",
                s.trigger_thickness,
                2.,
                16.,
                "px",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            slider(
                c,
                hits,
                rx,
                y + 150. + i as f32 * 80.,
                rw,
                label,
                key,
                value,
                min,
                max,
                unit,
            );
        }
        color_row(
            c,
            hits,
            rx,
            y + 450.,
            rw,
            "触发条颜色",
            "triggerColor",
            &s.trigger_color,
        );
        let y = top + 1632.;
        card(
            c,
            Rect::new(left, y, main, 330.),
            "菜单与过渡",
            "独立调整菜单宽度和展开速度",
        );
        slider(
            c,
            hits,
            lx,
            y + 82.,
            lw,
            "列表面板宽度",
            "groupWidth",
            s.group_width,
            200.,
            480.,
            "px",
        );
        slider(
            c,
            hits,
            lx,
            y + 168.,
            lw,
            "菜单展开时长",
            "groupDuration",
            s.group_duration,
            100.,
            800.,
            "ms",
        );
        card(
            c,
            Rect::new(right, y, side, 330.),
            "动画细节",
            "根据手感调整，减少动态效果优先",
        );
        slider(
            c,
            hits,
            rx,
            y + 82.,
            rw,
            "波浪强度",
            "waveStrength",
            s.wave_strength * 100.,
            0.,
            150.,
            "%",
        );
        slider(
            c,
            hits,
            rx,
            y + 168.,
            rw,
            "页面切换时长",
            "pageDuration",
            s.page_duration,
            100.,
            600.,
            "ms",
        );
    }
}
fn extended_pages(
    c: &mut Canvas,
    hits: &mut Vec<Hit>,
    config: &Config,
    page: usize,
    x: f32,
    top: f32,
    w: f32,
) {
    let s = &config.settings;
    if page == 2 {
        let y = top + 1980.;
        card(
            c,
            Rect::new(x, y, w, 268.),
            "紧凑菜单",
            "控制展开高度、堆叠标签与扇形弧度",
        );
        let half = (w - 66.) / 2.;
        for (i, (label, key, value, min, max, unit)) in [
            (
                "最多显示行数",
                "menuVisibleRows",
                s.menu_visible_rows,
                3.,
                14.,
                "行",
            ),
            (
                "堆叠标签最大宽度",
                "stackLabelWidth",
                s.stack_label_width,
                60.,
                280.,
                "px",
            ),
            ("堆叠 / 扇形行间距", "stackGap", s.stack_gap, 0., 24., "px"),
            ("扇形弯曲幅度", "fanCurve", s.fan_curve, 20., 140., "px"),
        ]
        .into_iter()
        .enumerate()
        {
            slider(
                c,
                hits,
                x + 24. + (i % 2) as f32 * (half + 18.),
                y + 84. + (i / 2) as f32 * 84.,
                half,
                label,
                key,
                value,
                min,
                max,
                unit,
            );
        }
    }
    if page == 5 {
        let y = top + 638.;
        card(
            c,
            Rect::new(x, y, w, 434.),
            "主题背景",
            "图片保存在本机，离线时自动使用内置壁纸",
        );
        choices(
            c,
            hits,
            Rect::new(x + 24., y + 80., w - 48., 36.),
            "backgroundMode",
            &s.background_mode,
            &[
                ("solid", "浅灰色"),
                ("builtin", "内置壁纸"),
                ("random", "随机壁纸"),
                ("custom", "我的图片"),
            ],
        );
        button(
            c,
            hits,
            Rect::new(x + 24., y + 136., 164., 38.),
            "上传背景图片…",
            Action::PickBackground,
            true,
        );
        button(
            c,
            hits,
            Rect::new(x + 200., y + 136., 164., 38.),
            "换一张壁纸",
            Action::NextBackground,
            false,
        );
        c.text(
            match s.background_mode.as_str() {
                "custom" => "已使用自选图片；原文件不会被移动。",
                "random" => "来源 api.elaina.cat；断网时保留缓存并回退内置图片。",
                "builtin" => "内置 4 张壁纸，可离线切换。",
                _ => "浅灰色背景",
            },
            Rect::new(x + 24., y + 195., w - 48., 26.),
            12.,
            MUTED,
            false,
            0,
        );
        for (row, (title, key, value, max, unit)) in [
            (
                "图片不透明度",
                "backgroundOpacity",
                s.background_opacity,
                100.,
                "%",
            ),
            ("高斯模糊", "backgroundBlur", s.background_blur, 30., "px"),
        ]
        .into_iter()
        .enumerate()
        {
            slider(
                c,
                hits,
                x + 24.,
                y + 258. + row as f32 * 80.,
                w - 48.,
                title,
                key,
                value,
                0.,
                max,
                unit,
            );
        }
        let y = y + 452.;
        card(
            c,
            Rect::new(x, y, w, 350.),
            "网络与更新",
            "从 GitHub Releases 检查正式版本",
        );
        toggle(
            c,
            hits,
            x + 24.,
            y + 82.,
            w - 48.,
            "禁止联网",
            "开启后将无法收到版本更新等消息提醒，也无法获取随机壁纸。",
            "blockNetwork",
            s.block_network,
        );
        toggle(
            c,
            hits,
            x + 24.,
            y + 168.,
            w - 48.,
            "自动检查更新",
            "每天检查一次；更新前展示版本与更新说明。",
            "autoUpdate",
            s.auto_update,
        );
        button(
            c,
            hits,
            Rect::new(x + 24., y + 264., 164., 38.),
            "立即检查更新",
            Action::CheckUpdate,
            true,
        );
        c.text(
            &format!("当前版本 {}", env!("CARGO_PKG_VERSION")),
            Rect::new(x + 210., y + 274., w - 250., 24.),
            12.,
            MUTED,
            false,
            0,
        );
    }
    if page == 6 {
        card(
            c,
            Rect::new(x, top, w, 180.),
            "dock_box",
            "简洁美观的现代化 Dock 任务栏桌面美化工具",
        );
        c.text(
            &format!("v{}  ·  Rust 原生桌面版", env!("CARGO_PKG_VERSION")),
            Rect::new(x + 24., top + 84., w - 48., 28.),
            16.,
            INK,
            true,
            0,
        );
        c.text(
            "以极低的后台占用，让桌面更整洁，让常用应用触手可及。",
            Rect::new(x + 24., top + 128., w - 48., 26.),
            13.,
            MUTED,
            false,
            0,
        );
        let y = top + 198.;
        let half = (w - 18.) / 2.;
        card(
            c,
            Rect::new(x, y, half, 234.),
            "项目与许可",
            "futao-awa / Dock_box",
        );
        c.text(
            "MIT 开源许可 · 欢迎反馈和参与",
            Rect::new(x + 24., y + 82., half - 48., 28.),
            13.,
            INK,
            false,
            0,
        );
        button(
            c,
            hits,
            Rect::new(x + 24., y + 128., half - 48., 36.),
            "查看 GitHub 源码",
            Action::OpenProject,
            true,
        );
        button(
            c,
            hits,
            Rect::new(x + 24., y + 176., half - 48., 36.),
            "阅读 MIT 许可证",
            Action::OpenLicense,
            false,
        );
        card(
            c,
            Rect::new(x + half + 18., y, half, 234.),
            "运行方式",
            "极低后台占用",
        );
        for (i, text) in [
            "Rust + Win32 / GDI+",
            "单个应用进程，无浏览器运行时",
            "配置本地保存，联网可关闭",
            "更新由你选择前往安装",
        ]
        .iter()
        .enumerate()
        {
            c.text(
                text,
                Rect::new(x + half + 42., y + 82. + i as f32 * 34., half - 48., 26.),
                13.,
                INK,
                false,
                0,
            );
        }
        c.text(
            "内置壁纸支持离线使用；在线随机壁纸由 Elaina API 提供。",
            Rect::new(x + 4., y + 260., w - 8., 26.),
            12.,
            MUTED,
            false,
            0,
        );
    }
}
pub fn panel(
    c: &mut Canvas,
    config: &Config,
    page: usize,
    images: &HashMap<String, Image>,
    scroll: f32,
    status: &str,
) -> Vec<Hit> {
    panel_animated(c, config, page, images, scroll, status, 1., 1.)
}
pub fn panel_animated(
    c: &mut Canvas,
    config: &Config,
    page: usize,
    images: &HashMap<String, Image>,
    scroll: f32,
    status: &str,
    progress: f32,
    direction: f32,
) -> Vec<Hit> {
    let mut hits = panel_chrome(c, config, page, images, status);
    let h = c.h as f32 / c.scale;
    let content = panel_content(
        c, config, page, images, scroll, h, false, progress, direction,
    );
    hits.extend(panel_content_hits(
        &content, page, scroll, h, progress, direction,
    ));
    panel_overlay(c, config, page, scroll, progress);
    hits
}
pub fn panel_viewport(w: f32, h: f32, page: usize) -> Rect {
    let top = if page == 3 { 295. } else { 200. };
    Rect::new(110., top, w - 128., h - 57. - top)
}
pub fn panel_ease(progress: f32) -> f32 {
    1. - (1. - progress.clamp(0., 1.)).powi(3)
}
pub fn panel_content_hits(
    content: &[Hit],
    page: usize,
    scroll: f32,
    h: f32,
    progress: f32,
    direction: f32,
) -> Vec<Hit> {
    let ease = panel_ease(progress);
    content
        .iter()
        .filter_map(|hit| {
            let mut hit = hit.clone();
            hit.rect.x += direction * (1. - ease) * 28.;
            hit.rect.y += -scroll + (1. - ease) * 7.;
            (progress >= 0.9
                && hit.rect.y >= if page == 3 { 295. } else { 200. }
                && hit.rect.y + hit.rect.h <= h - 57.)
                .then_some(hit)
        })
        .collect()
}
pub fn panel_tile(
    c: &mut Canvas,
    config: &Config,
    page: usize,
    images: &HashMap<String, Image>,
    tile_start: f32,
    viewport_h: f32,
) -> Vec<Hit> {
    panel_content(
        c,
        config,
        page,
        images,
        tile_start + 200.,
        viewport_h,
        true,
        1.,
        1.,
    )
}
fn panel_content(
    c: &mut Canvas,
    config: &Config,
    page: usize,
    images: &HashMap<String, Image>,
    scroll: f32,
    viewport_h: f32,
    tile: bool,
    progress: f32,
    direction: f32,
) -> Vec<Hit> {
    let s = &config.settings;
    let w = c.w as f32 / c.scale;
    let h = viewport_h;
    let left = 128.;
    let top = 205.;
    let gap = 18.;
    let full = w - left - 34.;
    let main = (full * 0.63).floor();
    let side = full - main - gap;
    let right = left + main + gap;
    let mut hits = Vec::new();
    c.set_font_family("Microsoft YaHei UI");
    if tile {
        c.clear(0);
    }
    let content_state = c.save_transform();
    c.clip(if tile {
        Rect::new(110., 0., w - 128., c.h as f32 / c.scale)
    } else {
        panel_viewport(w, h, page)
    });
    let ease = panel_ease(progress);
    c.translate(direction * (1. - ease) * 28., -scroll + (1. - ease) * 7.);
    if page == 0 {
        card(
            c,
            Rect::new(left, top, main, 262.),
            "我的 Dock",
            "点击入口直接打开，点击分类展开菜单",
        );
        let items: Vec<&Item> = config
            .items
            .iter()
            .filter(|i| i.kind != "separator")
            .take(10)
            .collect();
        let count = items.len().max(1) as f32;
        let sz = ((main - 82.) / count - 10.).clamp(22., 48.);
        let step = sz + 10.;
        let dw = count * step + 18.;
        let strip = Rect::new(left + (main - dw) / 2., top + 105., dw, sz + 24.);
        if s.dock_shadow {
            c.shadow(strip, s.radius.min(22.), s.dock_shadow_opacity);
        }
        c.round(
            strip,
            s.radius.min(22.),
            argb(&s.dock_color, (s.opacity * 2.55) as u8),
        );
        c.stroke_round(
            strip,
            s.radius.min(22.),
            s.dock_border_width,
            argb(&s.dock_border_color, 160),
        );
        for (n, item) in items.iter().enumerate() {
            let r = Rect::new(strip.x + 14. + n as f32 * step, strip.y + 12., sz, sz);
            item_icon(c, item, r, images);
            hits.push(Hit::button(r, Action::Launch(item.id.clone())));
        }
        if items.is_empty() {
            button(
                c,
                &mut hits,
                Rect::new(left + 24., top + 110., main - 48., 38.),
                "添加第一个应用",
                Action::Add(None),
                true,
            );
        }
        choices(
            c,
            &mut hits,
            Rect::new(left + 24., top + 204., main - 48., 34.),
            "position",
            &s.position,
            &[
                ("bottom", "底部"),
                ("top", "顶部"),
                ("left", "左侧"),
                ("right", "右侧"),
            ],
        );
        card(c, Rect::new(right, top, side, 262.), "常用开关", "");
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 65.,
            side - 48.,
            "自动隐藏",
            "离开后收起",
            "autoHide",
            s.auto_hide,
        );
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 126.,
            side - 48.,
            "名称标签",
            "悬停时显示",
            "showLabels",
            s.show_labels,
        );
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 187.,
            side - 48.,
            "图标倒影",
            "镜像渐隐",
            "iconReflection",
            s.icon_reflection,
        );
        let y = top + 280.;
        card(c, Rect::new(left, y, main, 180.), "常用调整", "");
        slider(
            c,
            &mut hits,
            left + 24.,
            y + 66.,
            main - 48.,
            "图标大小",
            "iconSize",
            s.icon_size,
            28.,
            88.,
            "px",
        );
        button(
            c,
            &mut hits,
            Rect::new(left + 24., y + 130., (main - 58.) / 2., 32.),
            "外观与倒影",
            Action::Page(1),
            false,
        );
        button(
            c,
            &mut hits,
            Rect::new(
                left + 34. + (main - 58.) / 2.,
                y + 130.,
                (main - 58.) / 2.,
                32.,
            ),
            "动效与层级",
            Action::Page(2),
            false,
        );
        card(c, Rect::new(right, y, side, 180.), "应用管理", "");
        c.text(
            &format!(
                "{} 个入口 · {} 个分类",
                config.count(),
                config.items.iter().filter(|i| i.kind == "group").count()
            ),
            Rect::new(right + 24., y + 62., side - 48., 22.),
            12.,
            MUTED,
            false,
            0,
        );
        button(
            c,
            &mut hits,
            Rect::new(right + 24., y + 94., side - 48., 32.),
            "整理应用与分类",
            Action::Page(3),
            true,
        );
        button(
            c,
            &mut hits,
            Rect::new(right + 24., y + 136., side - 48., 28.),
            "新建分类",
            Action::NewGroup,
            false,
        );
    } else if page == 1 {
        card(
            c,
            Rect::new(left, top, main, 440.),
            "尺寸与位置",
            "图标名称与分类文字分别设置",
        );
        let x = left + 24.;
        let width = main - 48.;
        choices(
            c,
            &mut hits,
            Rect::new(x, top + 85., width, 34.),
            "position",
            &s.position,
            &[
                ("bottom", "底部"),
                ("top", "顶部"),
                ("left", "左侧"),
                ("right", "右侧"),
            ],
        );
        slider(
            c,
            &mut hits,
            x,
            top + 140.,
            width,
            "Dock 图标大小",
            "iconSize",
            s.icon_size,
            28.,
            88.,
            "px",
        );
        slider(
            c,
            &mut hits,
            x,
            top + 213.,
            width,
            "图标名称字号",
            "fontSize",
            s.font_size,
            10.,
            24.,
            "px",
        );
        slider(
            c,
            &mut hits,
            x,
            top + 286.,
            width,
            "图标间距",
            "gap",
            s.gap,
            0.,
            28.,
            "px",
        );
        slider(
            c,
            &mut hits,
            x,
            top + 359.,
            width,
            "屏幕边距",
            "edgeMargin",
            s.edge_margin,
            -80.,
            120.,
            "px",
        );
        c.text(
            "0 贴合工作区边缘，负值继续向外移动",
            Rect::new(x, top + 417., width, 18.),
            10.,
            MUTED,
            false,
            0,
        );
        card(
            c,
            Rect::new(right, top, side, 440.),
            "表面与色彩",
            "分类和名称标签可独立设置",
        );
        palette(
            c,
            &mut hits,
            Rect::new(right + 24., top + 82., side - 48., 112.),
            "dockColor",
            &s.dock_color,
        );
        slider(
            c,
            &mut hits,
            right + 24.,
            top + 206.,
            side - 48.,
            "不透明度",
            "opacity",
            s.opacity,
            0.,
            100.,
            "%",
        );
        slider(
            c,
            &mut hits,
            right + 24.,
            top + 279.,
            side - 48.,
            "Dock 圆角",
            "radius",
            s.radius,
            0.,
            40.,
            "px",
        );
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 358.,
            side - 48.,
            "显示图标名称",
            "悬停时显示名称",
            "showLabels",
            s.show_labels,
        );
        card(
            c,
            Rect::new(left, top + 458., main, 252.),
            "边缘与投影",
            "滚轮可继续浏览，效果即时生效",
        );
        palette(
            c,
            &mut hits,
            Rect::new(left + 24., top + 538., main - 48., 94.),
            "dockBorderColor",
            &s.dock_border_color,
        );
        slider(
            c,
            &mut hits,
            left + 24.,
            top + 640.,
            main - 48.,
            "描边宽度",
            "dockBorderWidth",
            s.dock_border_width,
            0.,
            4.,
            "px",
        );
        card(c, Rect::new(right, top + 458., side, 252.), "柔和投影", "");
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 528.,
            side - 48.,
            "显示投影",
            "Dock 与分类统一",
            "dockShadow",
            s.dock_shadow,
        );
        slider(
            c,
            &mut hits,
            right + 24.,
            top + 608.,
            side - 48.,
            "投影强度",
            "dockShadowOpacity",
            s.dock_shadow_opacity,
            0.,
            60.,
            "%",
        );
    } else if page == 2 {
        card(
            c,
            Rect::new(left, top, main, 440.),
            "交互模块",
            "被其他窗口遮挡时不响应悬停",
        );
        toggle(
            c,
            &mut hits,
            left + 24.,
            top + 85.,
            main - 48.,
            "自动隐藏 Dock",
            "离开后按设定延迟收起",
            "autoHide",
            s.auto_hide,
        );
        slider(
            c,
            &mut hits,
            left + 24.,
            top + 164.,
            main - 48.,
            "收起延迟",
            "hideDelay",
            s.hide_delay,
            100.,
            3000.,
            "ms",
        );
        choices(
            c,
            &mut hits,
            Rect::new(left + 24., top + 250., main - 48., 36.),
            "hoverEffect",
            &s.hover_effect,
            &[("wave", "波浪放大"), ("lift", "悬停放大"), ("none", "关闭")],
        );
        slider(
            c,
            &mut hits,
            left + 24.,
            top + 318.,
            main - 48.,
            "放大倍率",
            "magnification",
            s.magnification * 100.,
            100.,
            240.,
            "%",
        );
        toggle(
            c,
            &mut hits,
            left + 24.,
            top + 387.,
            main - 48.,
            "减少动态效果",
            "以静态显示为主",
            "reduceMotion",
            s.reduce_motion,
        );
        card(
            c,
            Rect::new(right, top, side, 440.),
            "列表模块",
            "点击空白或按 Esc 收起",
        );
        choices(
            c,
            &mut hits,
            Rect::new(right + 22., top + 85., side - 44., 36.),
            "groupLayout",
            &s.group_layout,
            &[("stack", "堆叠"), ("list", "列表")],
        );
        choices(
            c,
            &mut hits,
            Rect::new(right + 22., top + 133., side - 44., 36.),
            "groupLayout",
            &s.group_layout,
            &[("grid", "网格"), ("fan", "扇形")],
        );
        slider(
            c,
            &mut hits,
            right + 24.,
            top + 205.,
            side - 48.,
            "列表文字字号",
            "groupFontSize",
            s.group_font_size,
            10.,
            22.,
            "px",
        );
        slider(
            c,
            &mut hits,
            right + 24.,
            top + 278.,
            side - 48.,
            "列表图标大小",
            "groupIconSize",
            s.group_icon_size,
            20.,
            64.,
            "px",
        );
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 358.,
            side - 48.,
            "显示添加按钮",
            "默认隐藏列表中的加号",
            "showGroupAddButton",
            s.show_group_add_button,
        );
        card(
            c,
            Rect::new(left, top + 458., main, 290.),
            "波浪手感",
            "平滑过渡只在鼠标交互期间运行",
        );
        slider(
            c,
            &mut hits,
            left + 24.,
            top + 538.,
            main - 48.,
            "波浪范围",
            "waveRange",
            s.wave_range,
            1.,
            5.,
            "格",
        );
        slider(
            c,
            &mut hits,
            left + 24.,
            top + 608.,
            main - 48.,
            "图标抬升",
            "waveLift",
            s.wave_lift,
            0.,
            18.,
            "px",
        );
        slider(
            c,
            &mut hits,
            left + 24.,
            top + 678.,
            main - 48.,
            "平滑程度",
            "waveSmoothing",
            s.wave_smoothing * 100.,
            10.,
            100.,
            "%",
        );
        card(c, Rect::new(right, top + 458., side, 210.), "分类标记", "");
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 530.,
            side - 48.,
            "显示底部小点",
            "默认关闭",
            "showGroupIndicator",
            s.show_group_indicator,
        );
    } else if page == 3 {
        let rows = panel_rows(config);
        for (i, (item, nested)) in rows.iter().enumerate() {
            let y = top + 90. + i as f32 * 58.;
            if y + 54. - scroll < if tile { 0. } else { top + 90. }
                || y - scroll > if tile { c.h as f32 / c.scale } else { h - 64. }
            {
                continue;
            }
            let x = left + 24. + if *nested { 26. } else { 0. };
            let r = Rect::new(x, y, full - (x - left) - 24., 50.);
            c.round(r, 12., if *nested { 0xfff4f5f0 } else { 0xffe8eee8 });
            hits.push(Hit::button(r, Action::Row(item.id.clone())));
            c.glyph(
                "\u{e700}",
                Rect::new(x + 3., y + 18., 20., 20.),
                12.,
                0xffa5b1c3,
            );
            item_icon(c, item, Rect::new(x + 29., y + 9., 32., 32.), images);
            if item.kind == "group" {
                c.glyph(
                    if item.collapsed {
                        "\u{e76c}"
                    } else {
                        "\u{e70d}"
                    },
                    Rect::new(x + 68., y + 17., 22., 20.),
                    11.,
                    MUTED,
                );
                hits.push(Hit::button(
                    Rect::new(x + 64., y, 29., 50.),
                    Action::Collapse(item.id.clone()),
                ));
            }
            let tx = x + if item.kind == "group" { 96. } else { 76. };
            c.text(
                &item.name,
                Rect::new(tx, y + 7., r.w - (tx - x) - 250., 24.),
                13.,
                INK,
                true,
                0,
            );
            let caption = if item.kind == "group" {
                format!(
                    "{} 个入口 · 点击折叠 / 展开",
                    item.children.as_ref().map_or(0, Vec::len)
                )
            } else {
                item.target.clone()
            };
            c.text(
                &caption,
                Rect::new(tx, y + 29., r.w - (tx - x) - 250., 18.),
                10.,
                MUTED,
                false,
                0,
            );
            button(
                c,
                &mut hits,
                Rect::new(left + full - 252., y + 9., 62., 32.),
                "编辑",
                Action::Edit(item.id.clone()),
                false,
            );
            button(
                c,
                &mut hits,
                Rect::new(left + full - 180., y + 9., 62., 32.),
                "移动",
                Action::MoveMenu(item.id.clone()),
                false,
            );
            button(
                c,
                &mut hits,
                Rect::new(left + full - 108., y + 9., 62., 32.),
                if item.kind == "group" {
                    "添加"
                } else {
                    "移除"
                },
                if item.kind == "group" {
                    Action::Add(Some(item.id.clone()))
                } else {
                    Action::Remove(item.id.clone())
                },
                false,
            );
        }
    } else if page == 4 {
        card(
            c,
            Rect::new(left, top, main, 650.),
            "任务栏",
            "材质、颜色和边缘统一设置",
        );
        let x = left + 24.;
        let width = main - 48.;
        c.text(
            "外观模式",
            Rect::new(x, top + 84., width, 22.),
            12.,
            MUTED,
            false,
            0,
        );
        choices(
            c,
            &mut hits,
            Rect::new(x, top + 116., width, 36.),
            "taskbarStyle",
            &s.taskbar_style,
            &[
                ("system", "系统"),
                ("transparent", "透明"),
                ("blur", "磨砂"),
                ("color", "色彩"),
            ],
        );
        c.text(
            "任务栏色彩",
            Rect::new(x, top + 178., width, 22.),
            12.,
            MUTED,
            false,
            0,
        );
        palette(
            c,
            &mut hits,
            Rect::new(x, top + 212., width, 110.),
            "taskbarColor",
            &s.taskbar_color,
        );
        slider(
            c,
            &mut hits,
            x,
            top + 340.,
            width,
            "不透明度",
            "taskbarOpacity",
            s.taskbar_opacity,
            0.,
            100.,
            "%",
        );
        c.text(
            "磨砂算法",
            Rect::new(x, top + 416., width, 22.),
            12.,
            MUTED,
            false,
            0,
        );
        choices(
            c,
            &mut hits,
            Rect::new(x, top + 449., width, 36.),
            "taskbarBlur",
            &s.taskbar_blur,
            &[("gaussian", "高斯磨砂"), ("acrylic", "亚克力")],
        );
        toggle(
            c,
            &mut hits,
            x,
            top + 508.,
            width,
            "任务栏边框",
            "调整系统材质的边缘",
            "taskbarBorder",
            s.taskbar_border,
        );
        button(
            c,
            &mut hits,
            Rect::new(x, top + 588., width, 36.),
            "恢复系统任务栏",
            Action::Choice("taskbarStyle", "system".into()),
            false,
        );
        card(
            c,
            Rect::new(right, top, side, 260.),
            "屏幕圆角",
            "圆角遮罩可穿透鼠标",
        );
        toggle(
            c,
            &mut hits,
            right + 24.,
            top + 86.,
            side - 48.,
            "启用圆角",
            "按显示器 DPI 绘制",
            "screenCorners",
            s.screen_corners,
        );
        slider(
            c,
            &mut hits,
            right + 24.,
            top + 166.,
            side - 48.,
            "圆角半径",
            "cornerRadius",
            s.corner_radius,
            6.,
            60.,
            "px",
        );
        let y = top + 278.;
        card(
            c,
            Rect::new(right, y, side, 260.),
            "桌面图标",
            "退出时恢复原有状态",
        );
        toggle(
            c,
            &mut hits,
            right + 24.,
            y + 86.,
            side - 48.,
            "隐藏桌面图标",
            "只隐藏桌面快捷方式",
            "hideDesktopIcons",
            s.hide_desktop_icons,
        );
        toggle(
            c,
            &mut hits,
            right + 24.,
            y + 166.,
            side - 48.,
            "中键切换",
            "在桌面空白处点击",
            "middleClickDesktop",
            s.middle_click_desktop,
        );
        card(c, Rect::new(right, top + 556., side, 94.), "", "");
        button(
            c,
            &mut hits,
            Rect::new(right + 24., top + 584., side - 48., 38.),
            "恢复桌面外观",
            Action::Restore,
            false,
        );
    } else if page == 5 {
        card(
            c,
            Rect::new(left, top, main, 440.),
            "常驻与设备",
            "关闭面板后 Dock 继续运行",
        );
        toggle(
            c,
            &mut hits,
            left + 24.,
            top + 86.,
            main - 48.,
            "开机启动",
            "使用当前程序路径",
            "launchOnStartup",
            s.launch_on_startup,
        );
        toggle(
            c,
            &mut hits,
            left + 24.,
            top + 164.,
            main - 48.,
            "显示托盘图标",
            "双击托盘打开控制中心",
            "showTray",
            s.show_tray,
        );
        toggle(
            c,
            &mut hits,
            left + 24.,
            top + 242.,
            main - 48.,
            "检测 U 盘",
            "仅开启后查询可移动磁盘",
            "detectUsb",
            s.detect_usb,
        );
        toggle(
            c,
            &mut hits,
            left + 24.,
            top + 320.,
            main - 48.,
            "启动动画",
            "打开 Dock 时轻柔显现",
            "startupAnimation",
            s.startup_animation,
        );
        card(
            c,
            Rect::new(right, top, side, 440.),
            "配置管理",
            "导入前自动保留备份",
        );
        for (i, (label, action)) in [
            ("导出配置", Action::ExportConfig),
            ("导入配置", Action::ImportConfig),
            ("刷新 Dock", Action::Refresh),
            ("退出 dock_box", Action::Quit),
        ]
        .iter()
        .enumerate()
        {
            button(
                c,
                &mut hits,
                Rect::new(right + 24., top + 90. + i as f32 * 62., side - 48., 40.),
                label,
                action.clone(),
                i == 0,
            );
        }
    }
    if page == 5 {
        let y = top + 458.;
        card(
            c,
            Rect::new(left, y, full, 160.),
            "Dock 与菜单字体",
            "名称标签和分类菜单使用此字体，字号可分别设置",
        );
        choices(
            c,
            &mut hits,
            Rect::new(left + 24., y + 86., full - 48., 38.),
            "fontFamily",
            &s.font_family,
            &[
                ("Microsoft YaHei UI", "微软雅黑"),
                ("DengXian", "等线"),
                ("SimSun", "宋体"),
                ("Segoe UI", "Segoe UI"),
            ],
        );
    }
    extended_pages(c, &mut hits, config, page, left, top, full);
    extra_settings(c, &mut hits, config, page, left, top, main, right, side);
    c.restore_transform(content_state);
    hits
}
pub fn panel_background(c: &mut Canvas, images: &HashMap<String, Image>) {
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    const OUTER_INSET: f32 = 14.;
    const OUTER_RADIUS: f32 = 30.;
    const BORDER: f32 = 8.;
    c.clear(0);
    c.round(
        Rect::new(
            OUTER_INSET,
            OUTER_INSET,
            w - 2. * OUTER_INSET,
            h - 2. * OUTER_INSET,
        ),
        OUTER_RADIUS,
        PANEL_BG,
    );
    if let Some(bg) = images.get("__background") {
        let inset = OUTER_INSET + BORDER;
        c.image_cover_round(
            bg,
            Rect::new(inset, inset, w - 2. * inset, h - 2. * inset),
            OUTER_RADIUS - BORDER,
        );
    }
}
pub fn panel_chrome(
    c: &mut Canvas,
    _config: &Config,
    page: usize,
    images: &HashMap<String, Image>,
    status: &str,
) -> Vec<Hit> {
    panel_background(c, images);
    panel_chrome_content(c, page, status)
}
pub fn panel_chrome_content(c: &mut Canvas, page: usize, status: &str) -> Vec<Hit> {
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    let mut hits = Vec::new();
    c.set_font_family("Microsoft YaHei UI");
    c.round(Rect::new(28., 28., 72., h - 56.), 27., 0xfffafbf8);
    c.round(Rect::new(43., 44., 42., 42.), 15., MINT);
    c.glyph("\u{e71d}", Rect::new(43., 54., 42., 32.), 22., INK);
    for (i, (_, icon)) in PAGES.iter().enumerate() {
        let r = Rect::new(34., 105. + i as f32 * 68., 60., 60.);
        if i == page {
            c.round(r, 19., 0xffd9f2e8);
        }
        c.glyph(
            icon,
            Rect::new(r.x, r.y + 10., r.w, 28.),
            21.,
            if i == page { ACCENT } else { 0xff707875 },
        );
        c.text(
            PAGES[i].0,
            Rect::new(r.x - 2., r.y + 42., r.w + 4., 18.),
            9.,
            if i == page { INK } else { MUTED },
            false,
            1,
        );
        hits.push(Hit::button(r, Action::Page(i)));
    }
    c.circle(Rect::new(60., h - 76., 7., 7.), ACCENT);
    c.text(
        "运行中",
        Rect::new(34., h - 58., 60., 18.),
        9.,
        MUTED,
        false,
        1,
    );
    c.text(
        "dock_box",
        Rect::new(126., 39., 210., 28.),
        21.,
        INK,
        true,
        0,
    );
    c.text(
        "控制中心",
        Rect::new(127., 71., 220., 20.),
        11.,
        MUTED,
        false,
        0,
    );
    button(
        c,
        &mut hits,
        Rect::new(w - 320., 42., 94., 34.),
        "添加应用",
        Action::Add(None),
        true,
    );
    button(
        c,
        &mut hits,
        Rect::new(w - 216., 42., 94., 34.),
        "音量",
        Action::Volume,
        false,
    );
    c.text("−", Rect::new(w - 91., 44., 30., 25.), 19., MUTED, false, 1);
    hits.push(Hit::button(
        Rect::new(w - 92., 39., 32., 36.),
        Action::Minimize,
    ));
    c.glyph("\u{e711}", Rect::new(w - 53., 53., 24., 20.), 11., MUTED);
    hits.push(Hit::button(
        Rect::new(w - 58., 39., 32., 36.),
        Action::Close,
    ));
    c.text(
        PAGES[page.min(6)].0,
        Rect::new(128., 116., 500., 36.),
        27.,
        INK,
        true,
        0,
    );
    c.text(
        match page {
            0 => "启动应用、调整停靠位置，常用操作集中在这里。",
            1 => "尺寸、底板、名称标签和倒影。",
            2 => "悬停、点击、菜单和窗口层级。",
            3 => "管理入口，按用途整理分类。",
            4 => "统一调整任务栏材质、屏幕圆角和桌面图标。",
            6 => "项目、源代码与许可。",
            _ => "配置与启动，都在本机管理。",
        },
        Rect::new(130., 160., 650., 24.),
        12.,
        MUTED,
        false,
        0,
    );
    let left = 128.;
    let top = 205.;
    let full = w - left - 34.;
    if page == 3 {
        card(
            c,
            Rect::new(left, top, full, h - top - 55.),
            "应用与分类",
            "点击分类折叠 · 拖动手柄排序 · 使用移动按钮调整分类",
        );
        button(
            c,
            &mut hits,
            Rect::new(w - 390., top + 24., 100., 34.),
            "添加应用",
            Action::Add(None),
            true,
        );
        button(
            c,
            &mut hits,
            Rect::new(w - 278., top + 24., 100., 34.),
            "新建分类",
            Action::NewGroup,
            false,
        );
        button(
            c,
            &mut hits,
            Rect::new(w - 166., top + 24., 110., 34.),
            "导入 BitDock",
            Action::BitDock,
            false,
        );
    }
    c.text(
        status,
        Rect::new(131., h - 39., w - 255., 19.),
        10.,
        0xff77908c,
        false,
        0,
    );
    c.text(
        &format!("v{} · Rust", env!("CARGO_PKG_VERSION")),
        Rect::new(w - 153., h - 39., 116., 19.),
        10.,
        MUTED,
        false,
        2,
    );
    hits
}
pub fn panel_overlay(c: &mut Canvas, config: &Config, page: usize, scroll: f32, progress: f32) {
    let w = c.w as f32 / c.scale;
    let h = c.h as f32 / c.scale;
    let ease = panel_ease(progress);
    if progress < 1. {
        c.round(
            Rect::new(110., 200., w - 128., h - 257.),
            16.,
            (((1. - ease) * 170.) as u32) << 24 | 0x00e8e9e6,
        );
    }
    let maximum = panel_scroll_max(config, page);
    if maximum > 0. {
        let track = Rect::new(w - 25., 214., 3., h - 289.);
        let height = (track.h * track.h / (track.h + maximum)).max(38.);
        c.round(track, 2., 0xffd6d9d2);
        c.round(
            Rect::new(
                track.x,
                track.y + (track.h - height) * scroll / maximum,
                3.,
                height,
            ),
            2.,
            0xffa8b5ab,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edge_margin_measures_the_plate_on_all_edges_even_with_reflections() {
        let config = Config::default();
        for position in ["top", "bottom", "left", "right"] {
            for margin in [-80., -1., 0., 1., 14., 120.] {
                for inset in [4., 12., 28.] {
                    for reflection in [false, true] {
                        let s = Settings {
                            position: position.into(),
                            edge_margin: margin,
                            dock_inset: inset,
                            icon_reflection: reflection,
                            ..Settings::default()
                        };
                        for items in [&config.items[..], &[][..]] {
                            let strip = dock_layout(&s, items, 1000., 1000., None).strip;
                            let distance = match position {
                                "top" => strip.y,
                                "left" => strip.x,
                                "right" => 1000. - strip.x - strip.w,
                                _ => 1000. - strip.y - strip.h,
                            };
                            assert!(
                                (distance - dock_outset(&s) - margin).abs() < 0.001,
                                "{position}: {distance} != {margin}"
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn reflections_never_increase_background_size_or_icon_hit_size() {
        let config = Config::default();
        for position in ["top", "bottom", "left", "right"] {
            for pointer in [None, Some((500., 500.))] {
                for inset in [4., 12., 28.] {
                    let mut s = Settings {
                        position: position.into(),
                        dock_inset: inset,
                        ..Settings::default()
                    };
                    let before = dock_layout(&s, &config.items, 1000., 1000., pointer);
                    s.icon_reflection = true;
                    s.reflection_length = 70.;
                    let after = dock_layout(&s, &config.items, 1000., 1000., pointer);
                    assert_eq!(before.strip.w, after.strip.w, "{position}");
                    assert_eq!(before.strip.h, after.strip.h, "{position}");
                    assert!(after.strip.x >= 0. && after.strip.y >= 0.);
                    for ((_, a), (_, b)) in before.icons.iter().zip(&after.icons) {
                        assert_eq!((a.w, a.h), (b.w, b.h));
                        assert!((a.x - before.strip.x - (b.x - after.strip.x)).abs() < 0.01);
                        assert!((a.y - before.strip.y - (b.y - after.strip.y)).abs() < 0.01);
                    }
                }
            }
        }
    }
    #[test]
    fn long_app_list_keeps_fixed_surface_and_toolbar_when_scrolled() {
        let _engine = crate::render::Engine::start().unwrap();
        let mut config = Config::default();
        config.items = (0..50)
            .map(|n| Item {
                id: format!("long-{n}"),
                name: format!("应用 {n}"),
                ..Item::default()
            })
            .collect();
        let mut c = Canvas::new(1020, 735, 1.).unwrap();
        let start = panel(&mut c, &config, 3, &HashMap::new(), 0., "");
        let toolbar = start
            .iter()
            .find(|h| matches!(h.action, Action::NewGroup))
            .unwrap()
            .rect;
        for scroll in [360., 900., panel_scroll_max(&config, 3)] {
            let hits = panel(&mut c, &config, 3, &HashMap::new(), scroll, "");
            assert_eq!(
                c.pixel(140, 650),
                0xfffcfdfa,
                "background ended at scroll={scroll}"
            );
            let actual = hits
                .iter()
                .find(|h| matches!(h.action, Action::NewGroup))
                .unwrap()
                .rect;
            assert_eq!((actual.x, actual.y), (toolbar.x, toolbar.y));
            assert!(hits.iter().any(|h| matches!(h.action, Action::Row(_))));
            assert!(hits
                .iter()
                .filter(|h| matches!(h.action, Action::Row(_)))
                .all(|h| h.rect.y >= 295. && h.rect.y + h.rect.h <= 678.));
        }
    }
    #[test]
    fn click_animation_returns_to_rest_and_respects_reduced_motion() {
        let mut s = Settings::default();
        assert_eq!(click_pose(&s, 0.), (0., 1.));
        assert!(click_pose(&s, 0.2).0 > 8.);
        assert_eq!(click_pose(&s, 1.), (0., 1.));
        s.click_effect = "pulse".into();
        assert!(click_pose(&s, 0.2).1 > 1.);
        s.reduce_motion = true;
        assert_eq!(click_pose(&s, 0.2), (0., 1.));
    }
    #[test]
    fn stack_has_right_aligned_icons_and_no_full_panel_hit_target() {
        let _engine = crate::render::Engine::start().unwrap();
        let config = Config::default();
        let folder = &config.items[2];
        let mut c = Canvas::new(346, 245, 1.).unwrap();
        let hits = group(&mut c, &config.settings, folder, &HashMap::new(), 0.);
        let entries: Vec<_> = hits
            .iter()
            .filter(|h| matches!(h.action, Action::Launch(_)))
            .collect();
        assert_eq!(entries.len(), 3);
        assert!(entries
            .iter()
            .all(|h| h.rect.x > 30. && h.rect.x + h.rect.w >= 320.));
        assert!(!hits.iter().any(|h| h.rect.contains(15., 120.)));
    }
    #[test]
    fn collapsing_only_changes_visible_rows() {
        let mut config = Config::default();
        let count = config.count();
        let visible = panel_rows(&config).len();
        config.items[2].collapsed = true;
        assert_eq!(panel_rows(&config).len(), visible - 3);
        assert_eq!(config.count(), count);
    }
    #[test]
    fn scrolling_keeps_sidebar_navigation_and_settings_interactive() {
        let _engine = crate::render::Engine::start().unwrap();
        let config = Config::default();
        let mut c = Canvas::new(1020, 735, 1.).unwrap();
        for page in [1, 2, 3, 4] {
            let hits = panel(
                &mut c,
                &config,
                page,
                &HashMap::new(),
                panel_scroll_max(&config, page),
                "",
            );
            assert_eq!(
                hits.iter()
                    .filter(|h| matches!(h.action, Action::Page(_)))
                    .count(),
                7
            );
            assert!(hits
                .iter()
                .all(|h| h.rect.x < 110. || h.rect.y < 200. || h.rect.y + h.rect.h <= 678.));
            if page == 1 {
                assert!(hits
                    .iter()
                    .any(|h| matches!(h.action, Action::Number("dockPadding", _))));
            }
            if page == 2 {
                assert!(hits
                    .iter()
                    .any(|h| matches!(h.action, Action::Number("fanCurve", _))));
            }
            if page == 4 {
                assert!(hits
                    .iter()
                    .any(|h| matches!(h.action, Action::PickColor("taskbarColor"))));
            }
        }
    }
    #[test]
    fn tooltip_measurement_wraps_and_uses_full_width() {
        let _engine = crate::render::Engine::start().unwrap();
        let mut c = Canvas::new(1020, 300, 1.).unwrap();
        let (w, h) = c.measure_text("文件资源管理器 Microsoft Windows", 18., 500.);
        assert!(w > 220. && h >= 18.);
        let (_, wrapped) = c.measure_text("文件资源管理器 Microsoft Windows", 18., 120.);
        assert!(wrapped > h);
    }
    #[test]
    fn maximum_density_stays_inside_all_four_edges() {
        let items: Vec<Item> = (0..60)
            .map(|n| Item {
                id: format!("item-{n}"),
                kind: if n % 7 == 0 { "separator" } else { "app" }.into(),
                ..Item::default()
            })
            .collect();
        for position in ["top", "bottom", "left", "right"] {
            let mut s = Settings {
                position: position.into(),
                icon_size: 88.,
                zoom: 140.,
                gap: 28.,
                magnification: 2.4,
                magnify_range: 4.,
                offset: 600.,
                dock_padding: 40.,
                dock_inset: 28.,
                ..Settings::default()
            };
            s.normalize();
            let (w, h) = if position == "left" || position == "right" {
                (600., 600.)
            } else {
                (600., 480.)
            };
            for pointer in [
                None,
                Some((30., 30.)),
                Some((300., 300.)),
                Some((590., 590.)),
            ] {
                let layout = dock_layout(&s, &items, w, h, pointer);
                assert!(
                    layout.strip.x >= 0.
                        && layout.strip.y >= 0.
                        && layout.strip.x + layout.strip.w <= w
                        && layout.strip.y + layout.strip.h <= h,
                    "{position}: {:?}",
                    layout.strip
                );
                for (_, r) in layout.icons {
                    assert!(
                        r.x >= 0. && r.y >= 0. && r.x + r.w <= w && r.y + r.h <= h,
                        "{position}: {r:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn group_add_button_is_opt_in() {
        let _engine = crate::render::Engine::start().unwrap();
        let config = Config::default();
        let item = config.items.iter().find(|i| i.kind == "group").unwrap();
        let mut canvas = Canvas::new(340, 240, 1.).unwrap();
        let mut s = Settings::default();
        let hits = group(&mut canvas, &s, item, &HashMap::new(), 0.);
        assert!(!hits.iter().any(|h| matches!(h.action, Action::Add(_))));
        s.show_group_add_button = true;
        let hits = group(&mut canvas, &s, item, &HashMap::new(), 0.);
        assert!(hits.iter().any(|h| matches!(h.action, Action::Add(_))));
    }
    #[test]
    fn compact_menus_cap_height_and_fan_bends_independently() {
        let _engine = crate::render::Engine::start().unwrap();
        let mut s = Settings::default();
        let mut group = Config::default().items[2].clone();
        group.children = Some(
            (0..30)
                .map(|i| Item {
                    id: format!("entry-{i}"),
                    name: format!("Application {i}"),
                    ..Item::default()
                })
                .collect(),
        );
        for layout in ["list", "stack", "fan"] {
            s.group_layout = layout.into();
            let (w, h) = group_size(&s, 30, 900.);
            assert!(h < 440. && w < 350.);
            let mut canvas = Canvas::new(w as i32, h as i32, 1.).unwrap();
            let hits = super::group(&mut canvas, &s, &group, &HashMap::new(), 0.);
            let entries: Vec<_> = hits
                .iter()
                .filter(|h| matches!(h.action, Action::Launch(_)))
                .collect();
            assert!(entries.len() >= 7 && entries.len() < 12);
            assert!(entries
                .iter()
                .all(|hit| hit.rect.y >= 44. && hit.rect.y + hit.rect.h <= h - 10. + 0.1));
            if layout == "stack" {
                assert!((group_anchor_x(&s, w) - (w - s.group_icon_size / 2. - 14.)).abs() < 0.01);
            }
            if layout == "fan" {
                assert!((entries[0].rect.x - entries[5].rect.x).abs() > 24.);
            }
        }
    }
    #[test]
    fn new_controls_remain_reachable_by_scrolling() {
        let _engine = crate::render::Engine::start().unwrap();
        let config = Config::default();
        let mut c = Canvas::new(1020, 735, 1.).unwrap();
        let mut controls = std::collections::HashSet::new();
        for page in [1, 2, 5, 6] {
            for scroll in (0..=panel_scroll_max(&config, page) as usize).step_by(40) {
                for hit in panel(&mut c, &config, page, &HashMap::new(), scroll as f32, "") {
                    match hit.action {
                        Action::Number(k, _) | Action::Toggle(k) | Action::Choice(k, _) => {
                            controls.insert(k);
                        }
                        Action::CheckUpdate => {
                            controls.insert("checkUpdate");
                        }
                        Action::OpenProject => {
                            controls.insert("openProject");
                        }
                        _ => {}
                    }
                }
            }
        }
        for expected in [
            "fontSize",
            "menuVisibleRows",
            "stackLabelWidth",
            "stackGap",
            "fanCurve",
            "backgroundMode",
            "backgroundOpacity",
            "backgroundBlur",
            "blockNetwork",
            "autoUpdate",
            "checkUpdate",
            "openProject",
        ] {
            assert!(controls.contains(expected), "unreachable: {expected}");
        }
    }
    #[test]
    fn wallpaper_keeps_source_color_and_respects_opacity() {
        let _engine = crate::render::Engine::start().unwrap();
        let config = Config::default();
        let mut images = HashMap::new();
        images.insert(
            "__background".into(),
            Image::pixels(64, 64, vec![0xffff4020; 64 * 64]).unwrap(),
        );
        let mut canvas = Canvas::new(1020, 735, 1.).unwrap();
        panel(&mut canvas, &config, 5, &images, 0., "");
        assert_eq!(canvas.pixel(950, 160), 0xffff4020);
        images
            .get_mut("__background")
            .unwrap()
            .background_effects(0., 50.);
        panel(&mut canvas, &config, 5, &images, 0., "");
        let blended = canvas.pixel(950, 160);
        assert_eq!(blended >> 24, 255);
        for shift in [0, 8, 16] {
            let actual = (blended >> shift) & 255;
            let expected = (0xfff49483u32 >> shift) & 255;
            assert!(actual.abs_diff(expected) <= 1, "50% blend: {blended:#x}");
        }
    }
    #[test]
    fn square_wallpaper_covers_panel_without_overflowing_rounded_corners() {
        let _engine = crate::render::Engine::start().unwrap();
        let color = 0xffff4020;
        let mut pixels = vec![color; 64 * 64];
        // A centered cover crop removes both stripes, unlike a stretched image.
        pixels[..64 * 6].fill(0xff20ff40);
        pixels[64 * 58..].fill(0xff4020ff);
        let images = HashMap::from([(
            "__background".into(),
            Image::pixels(64, 64, pixels).unwrap(),
        )]);
        for scale in [1., 1.25, 1.5, 2.] {
            let (w, h) = ((1020. * scale) as usize, (735. * scale) as usize);
            let mut canvas = Canvas::new(w as i32, h as i32, scale).unwrap();
            panel_background(&mut canvas, &images);
            let corner = (24. * scale) as usize;
            let outside = (18. * scale) as usize;
            for (inset, expected) in [(corner, PANEL_BG), (outside, 0)] {
                for x in [inset, w - 1 - inset] {
                    for y in [inset, h - 1 - inset] {
                        assert_eq!(
                            canvas.pixel(x, y),
                            expected,
                            "corner at {x},{y}, scale={scale}"
                        );
                    }
                }
            }
            for (x, y) in [
                (w / 2, corner),
                (w / 2, h - 1 - corner),
                (corner, h / 2),
                (w - 1 - corner, h / 2),
            ] {
                assert_eq!(canvas.pixel(x, y), color, "edge at {x},{y}, scale={scale}");
            }
            let arc = corner..(44. * scale) as usize;
            assert!(
                arc.clone().any(|y| arc.clone().any(|x| {
                    let p = canvas.pixel(x, y);
                    p >> 24 == 255 && p != PANEL_BG && p != color
                })),
                "corner edge should be antialiased at scale={scale}"
            );
        }
    }
    #[test]
    fn compact_dock_surface_preserves_global_geometry_for_wave_and_offsets() {
        let config = Config::default();
        for position in ["top", "bottom", "left", "right"] {
            for offset in [-180., 0., 180.] {
                let s = Settings {
                    position: position.into(),
                    offset,
                    ..Settings::default()
                };
                let along = dock_surface_along(&s, &config.items, 1920.);
                assert!(along < 1920.);
                let shift = (1920. - along) / 2.;
                let vertical = matches!(position, "left" | "right");
                for pointer in [None, Some(860.), Some(1040.)] {
                    let original = if vertical {
                        dock_layout_motion(
                            &s,
                            &config.items,
                            260.,
                            1920.,
                            pointer.map(|p| (220., p)),
                            1.,
                        )
                    } else {
                        dock_layout_motion(
                            &s,
                            &config.items,
                            1920.,
                            260.,
                            pointer.map(|p| (p, 220.)),
                            1.,
                        )
                    };
                    let compact = if vertical {
                        dock_layout_motion(
                            &s,
                            &config.items,
                            260.,
                            along,
                            pointer.map(|p| (220., p - shift)),
                            1.,
                        )
                    } else {
                        dock_layout_motion(
                            &s,
                            &config.items,
                            along,
                            260.,
                            pointer.map(|p| (p - shift, 220.)),
                            1.,
                        )
                    };
                    for ((_, a), (_, b)) in original.icons.iter().zip(&compact.icons) {
                        assert!((a.w - b.w).abs() < 0.01 && (a.h - b.h).abs() < 0.01);
                        let (dx, dy) = if vertical { (0., shift) } else { (shift, 0.) };
                        assert!((a.x - b.x - dx).abs() < 0.01 && (a.y - b.y - dy).abs() < 0.01);
                    }
                }
            }
        }
    }
}

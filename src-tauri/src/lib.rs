mod ai;
mod apifox;
mod audit;
mod capture;
mod codex;
mod codex_video;
mod content;
mod database;
mod diagnostics;
mod email;
mod git;
mod inbox;
mod jenkins;
mod knowledge;
mod maintenance;
mod notifications;
mod parity;
mod parity_catalog;
mod project_identity;
mod project_workspace;
mod reports;
mod suggestions;
mod system_performance;
mod tapd;
mod testing;
mod toolchain;
mod videos;
mod vip;
mod wellbeing;
#[cfg(windows)]
mod windows_shell;
mod worktime;

use chrono::{Duration, Timelike};
use database::{ensure_parent, DatabaseState};
use rusqlite::OptionalExtension;
use std::{path::PathBuf, sync::OnceLock};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};

const TRAY_ICON_STYLE_KEY: &str = "tray_icon_style";
const TRAY_ICON_SIZE: usize = 64;
static TRAY_FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TrayIconStyle {
    A,
    #[default]
    B,
    C,
    D,
    E,
    F,
    G,
    H,
}

impl TrayIconStyle {
    fn from_saved(value: Option<&str>) -> Self {
        match value {
            Some("A") => Self::A,
            Some("C") => Self::C,
            Some("D") => Self::D,
            Some("E") => Self::E,
            Some("F") => Self::F,
            Some("G") => Self::G,
            Some("H") => Self::H,
            _ => Self::B,
        }
    }

    fn from_input(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_uppercase().as_str() {
            "A" => Ok(Self::A),
            "B" => Ok(Self::B),
            "C" => Ok(Self::C),
            "D" => Ok(Self::D),
            "E" => Ok(Self::E),
            "F" => Ok(Self::F),
            "G" => Ok(Self::G),
            "H" => Ok(Self::H),
            _ => Err("不支持的托盘风格。".into()),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::H => "H",
        }
    }
}

fn tray_icon_style_for_state(state: &DatabaseState) -> Result<TrayIconStyle, String> {
    let value = state
        .connect()?
        .query_row(
            "SELECT value FROM app_meta WHERE key=?1",
            [TRAY_ICON_STYLE_KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(TrayIconStyle::from_saved(value.as_deref()))
}

#[tauri::command]
fn tray_icon_style(state: tauri::State<'_, DatabaseState>) -> Result<String, String> {
    Ok(tray_icon_style_for_state(&state)?.as_str().to_string())
}

#[tauri::command(rename_all = "camelCase")]
fn set_tray_icon_style(
    app: tauri::AppHandle,
    state: tauri::State<'_, DatabaseState>,
    style: String,
) -> Result<String, String> {
    let style = TrayIconStyle::from_input(&style)?;
    state
        .connect()?
        .execute(
            "INSERT INTO app_meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [TRAY_ICON_STYLE_KEY, style.as_str()],
        )
        .map_err(|error| error.to_string())?;
    if let Some(tray) = app.tray_by_id("workbench-tray") {
        let quota = codex::latest_tray_quota();
        tray.set_icon(Some(quota_tray_icon(
            quota.as_ref().map(|value| value.remaining_percent),
            style,
        )))
        .map_err(|error| error.to_string())?;
        tray.set_tooltip(Some(quota_tray_tooltip(quota.as_ref())))
            .map_err(|error| error.to_string())?;
    }
    Ok(style.as_str().to_string())
}

#[tauri::command]
fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn glyph(value: char) -> [u8; 7] {
    match value {
        '0' => [0b1111, 0b1001, 0b1001, 0b1001, 0b1001, 0b1001, 0b1111],
        '1' => [0b0010, 0b0110, 0b0010, 0b0010, 0b0010, 0b0010, 0b0111],
        '2' => [0b1111, 0b0001, 0b0001, 0b1111, 0b1000, 0b1000, 0b1111],
        '3' => [0b1111, 0b0001, 0b0001, 0b0111, 0b0001, 0b0001, 0b1111],
        '4' => [0b1001, 0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b0001],
        '5' => [0b1111, 0b1000, 0b1000, 0b1111, 0b0001, 0b0001, 0b1111],
        '6' => [0b1111, 0b1000, 0b1000, 0b1111, 0b1001, 0b1001, 0b1111],
        '7' => [0b1111, 0b0001, 0b0010, 0b0100, 0b1000, 0b1000, 0b1000],
        '8' => [0b1111, 0b1001, 0b1001, 0b1111, 0b1001, 0b1001, 0b1111],
        '9' => [0b1111, 0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b1111],
        '-' => [0, 0, 0, 0b1111, 0, 0, 0],
        _ => [0; 7],
    }
}

fn tray_text_metrics(length: usize) -> (i32, i32, i32) {
    match length {
        0 | 1 => (6, 7, 0),
        2 => (4, 6, 8),
        _ => (3, 5, 4),
    }
}

fn tray_font() -> Option<&'static fontdue::Font> {
    TRAY_FONT
        .get_or_init(|| {
            let windows_dir = std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            let fonts_dir = windows_dir.join("Fonts");
            // Windows 11 的任务栏优先使用 Segoe UI Variable；旧系统依次回退到
            // Segoe UI Semibold 和 Segoe UI，避免字体缺失导致托盘图标消失。
            ["SegUIVar.ttf", "seguisb.ttf", "segoeui.ttf"]
                .into_iter()
                .find_map(|file_name| {
                    let bytes = std::fs::read(fonts_dir.join(file_name)).ok()?;
                    fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
                })
        })
        .as_ref()
}

fn tray_font_size(length: usize) -> f32 {
    match length {
        0 | 1 => 56.0,
        2 => 50.0,
        _ => 35.0,
    }
}

fn system_font_text_mask(text: &str, large: bool) -> Option<Vec<u8>> {
    let font = tray_font()?;
    let mut font_size = tray_font_size(text.chars().count()) * if large { 1.4 } else { 1.0 };
    let letter_spacing = if text.chars().count() == 2 { 3 } else { 1 };
    // 纯数字利用透明画布放大；按实际字形测量收缩，保证 100 和 -- 也不裁切。
    let glyphs = loop {
        let glyphs = text
            .chars()
            .map(|character| font.rasterize(character, font_size))
            .collect::<Vec<_>>();
        let width = glyphs
            .iter()
            .map(|(metrics, _)| metrics.width)
            .max()
            .unwrap_or(0)
            * glyphs.len()
            + glyphs.len().saturating_sub(1) * letter_spacing;
        let height = glyphs
            .iter()
            .map(|(metrics, _)| metrics.height)
            .max()
            .unwrap_or(0);
        if !large || (width <= 60 && height <= 58) {
            break glyphs;
        }
        font_size -= 1.0;
    };
    let cell_width = glyphs
        .iter()
        .map(|(metrics, _)| metrics.width)
        .max()
        .unwrap_or(0);
    let max_height = glyphs
        .iter()
        .map(|(metrics, _)| metrics.height)
        .max()
        .unwrap_or(0);
    if cell_width == 0 || max_height == 0 {
        return None;
    }

    let text_width = glyphs.len() * cell_width + glyphs.len().saturating_sub(1) * letter_spacing;
    if text_width > TRAY_ICON_SIZE || max_height > TRAY_ICON_SIZE {
        return None;
    }

    let start_x = (TRAY_ICON_SIZE - text_width) / 2;
    let start_y = (TRAY_ICON_SIZE - max_height) / 2;
    let mut mask = vec![0_u8; TRAY_ICON_SIZE * TRAY_ICON_SIZE];
    for (index, (metrics, bitmap)) in glyphs.into_iter().enumerate() {
        let glyph_x =
            start_x + index * (cell_width + letter_spacing) + (cell_width - metrics.width) / 2;
        let glyph_y = start_y + (max_height - metrics.height) / 2;
        for y in 0..metrics.height {
            for x in 0..metrics.width {
                let alpha = bitmap[y * metrics.width + x];
                let offset = (glyph_y + y) * TRAY_ICON_SIZE + glyph_x + x;
                mask[offset] = mask[offset].max(alpha);
            }
        }
    }
    Some(mask)
}

fn bitmap_text_mask(text: &str, large: bool) -> Vec<u8> {
    let (scale_x, scale_y, gap) = if large {
        match text.len() {
            0 | 1 => (7, 8, 0),
            2 => (6, 8, 8),
            _ => (4, 8, 4),
        }
    } else {
        tray_text_metrics(text.len())
    };
    const GLYPH_WIDTH: i32 = 4;
    let text_width =
        text.len() as i32 * GLYPH_WIDTH * scale_x + (text.len().saturating_sub(1) as i32 * gap);
    let start_x = (TRAY_ICON_SIZE as i32 - text_width) / 2;
    let start_y = (TRAY_ICON_SIZE as i32 - 7 * scale_y) / 2;
    let mut mask = vec![0_u8; TRAY_ICON_SIZE * TRAY_ICON_SIZE];
    for (index, character) in text.chars().enumerate() {
        let rows = glyph(character);
        let glyph_x = start_x + index as i32 * (GLYPH_WIDTH * scale_x + gap);
        for (row, bits) in rows.iter().enumerate() {
            for column in 0_i32..GLYPH_WIDTH {
                if bits & (1 << (GLYPH_WIDTH - 1 - column)) == 0 {
                    continue;
                }
                for offset_y in 0..scale_y {
                    for offset_x in 0..scale_x {
                        let x = glyph_x + column * scale_x + offset_x;
                        let y = start_y + row as i32 * scale_y + offset_y;
                        if x >= 0
                            && y >= 0
                            && x < TRAY_ICON_SIZE as i32
                            && y < TRAY_ICON_SIZE as i32
                        {
                            mask[y as usize * TRAY_ICON_SIZE + x as usize] = 255;
                        }
                    }
                }
            }
        }
    }
    mask
}

fn tray_text_mask(text: &str) -> Vec<u8> {
    system_font_text_mask(text, false).unwrap_or_else(|| bitmap_text_mask(text, false))
}

fn tray_palette(percent: Option<u8>) -> ([u8; 3], [u8; 3], [u8; 3]) {
    match percent {
        Some(value) if value <= 10 => ([244, 111, 120], [199, 62, 79], [255, 156, 160]),
        Some(value) if value <= 25 => ([230, 159, 73], [191, 104, 45], [247, 191, 112]),
        Some(_) => ([116, 91, 255], [68, 47, 184], [174, 160, 255]),
        None => ([91, 99, 121], [57, 63, 80], [130, 139, 164]),
    }
}

fn inside_rounded_square(x: i32, y: i32, inset: i32, radius: i32) -> bool {
    let min = inset;
    let max = 63 - inset;
    if x < min || y < min || x > max || y > max {
        return false;
    }
    let center_x = x.clamp(min + radius, max - radius);
    let center_y = y.clamp(min + radius, max - radius);
    let dx = x - center_x;
    let dy = y - center_y;
    dx * dx + dy * dy <= radius * radius
}

fn quota_tray_icon(percent: Option<u8>, style: TrayIconStyle) -> Image<'static> {
    let mut rgba = vec![0_u8; TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4];
    let (top, bottom, _border) = tray_palette(percent);
    for y in 0..TRAY_ICON_SIZE {
        for x in 0..TRAY_ICON_SIZE {
            let x = x as i32;
            let y = y as i32;
            let offset = (y as usize * TRAY_ICON_SIZE + x as usize) * 4;
            let color = match style {
                TrayIconStyle::A => {
                    if !inside_rounded_square(x, y, 0, 11) {
                        continue;
                    }
                    let ratio = y as u16;
                    [
                        ((top[0] as u16 * (63 - ratio) + bottom[0] as u16 * ratio) / 63) as u8,
                        ((top[1] as u16 * (63 - ratio) + bottom[1] as u16 * ratio) / 63) as u8,
                        ((top[2] as u16 * (63 - ratio) + bottom[2] as u16 * ratio) / 63) as u8,
                    ]
                }
                TrayIconStyle::B => {
                    if !inside_rounded_square(x, y, 0, 11) {
                        continue;
                    }
                    let ratio = y as u16;
                    let light_top = [255_u8, 255, 255];
                    let light_bottom = [232_u8, 231, 242];
                    [
                        ((light_top[0] as u16 * (63 - ratio) + light_bottom[0] as u16 * ratio) / 63)
                            as u8,
                        ((light_top[1] as u16 * (63 - ratio) + light_bottom[1] as u16 * ratio) / 63)
                            as u8,
                        ((light_top[2] as u16 * (63 - ratio) + light_bottom[2] as u16 * ratio) / 63)
                            as u8,
                    ]
                }
                TrayIconStyle::C => {
                    let dx = x as f64 - 31.5;
                    let dy = y as f64 - 31.5;
                    let distance = (dx * dx + dy * dy).sqrt();
                    // C 方案在系统托盘中只保留高对比度圆环；透明圆心避免数字和底色
                    // 挤占有限像素，约 12px 的原始环宽缩放后仍接近 3px。
                    if !(18.0..=30.5).contains(&distance) {
                        continue;
                    }
                    let angle = (dx.atan2(-dy) + std::f64::consts::TAU) % std::f64::consts::TAU;
                    let progress = percent.unwrap_or(0).min(100) as f64 / 100.0;
                    if angle / std::f64::consts::TAU < progress {
                        [238, 233, 255]
                    } else {
                        [70, 74, 92]
                    }
                }
                TrayIconStyle::D => {
                    // 横向电量条：外框与端点固定，内部从左向右按剩余额度填充。
                    let terminal = (57..=61).contains(&x) && (25..=38).contains(&y);
                    let outline = (2..=55).contains(&x)
                        && (13..=50).contains(&y)
                        && (x < 6 || x > 51 || y < 17 || y > 46);
                    if terminal || outline {
                        [238, 233, 255]
                    } else if (11..=46).contains(&x) && (22..=41).contains(&y) {
                        if ((x - 11) as f64) < 36.0 * percent.unwrap_or(0).min(100) as f64 / 100.0 {
                            match percent {
                                Some(value) if value <= 25 => top,
                                _ => [101, 255, 202],
                            }
                        } else {
                            [58, 62, 80]
                        }
                    } else {
                        continue;
                    }
                }
                TrayIconStyle::E => {
                    // 四根递增柱逐段填充，最后一段保留比例，低额度也可见。
                    let column = x / 16;
                    let height = 14 + column * 12;
                    if !(3..=12).contains(&(x % 16)) || y < 56 - height || y >= 56 {
                        continue;
                    }
                    let fill = (percent.unwrap_or(0).min(100) as f64 / 25.0 - column as f64)
                        .clamp(0.0, 1.0);
                    if ((55 - y) as f64) < height as f64 * fill {
                        match percent {
                            Some(value) if value <= 25 => top,
                            _ => [238, 233, 255],
                        }
                    } else {
                        [58, 62, 80]
                    }
                }
                TrayIconStyle::G | TrayIconStyle::H => continue,
                TrayIconStyle::F => {
                    if !inside_rounded_square(x, y, 0, 11) {
                        continue;
                    }
                    let ratio = y as u16;
                    let dark_top = [21_u8, 29, 42];
                    let dark_bottom = [7_u8, 12, 21];
                    [
                        ((dark_top[0] as u16 * (63 - ratio) + dark_bottom[0] as u16 * ratio) / 63)
                            as u8,
                        ((dark_top[1] as u16 * (63 - ratio) + dark_bottom[1] as u16 * ratio) / 63)
                            as u8,
                        ((dark_top[2] as u16 * (63 - ratio) + dark_bottom[2] as u16 * ratio) / 63)
                            as u8,
                    ]
                }
            };
            rgba[offset..offset + 4].copy_from_slice(&[color[0], color[1], color[2], 255]);
        }
    }

    if matches!(
        style,
        TrayIconStyle::C | TrayIconStyle::D | TrayIconStyle::E
    ) {
        return Image::new_owned(rgba, TRAY_ICON_SIZE as u32, TRAY_ICON_SIZE as u32);
    }

    let text = percent
        .map(|value| value.min(100).to_string())
        .unwrap_or_else(|| "--".to_string());
    let text_mask = if matches!(style, TrayIconStyle::G | TrayIconStyle::H) {
        system_font_text_mask(&text, true).unwrap_or_else(|| bitmap_text_mask(&text, true))
    } else {
        tray_text_mask(&text)
    };

    let digit_color = match style {
        TrayIconStyle::A | TrayIconStyle::C | TrayIconStyle::D | TrayIconStyle::E => {
            [255, 255, 255, 255]
        }
        TrayIconStyle::B => [bottom[0], bottom[1], bottom[2], 255],
        TrayIconStyle::G => [top[0], top[1], top[2], 255],
        TrayIconStyle::H => match percent {
            Some(value) if value <= 10 => [255, 156, 160, 255],
            Some(value) if value <= 25 => [247, 191, 112, 255],
            Some(_) => [238, 233, 255, 255],
            None => [154, 164, 181, 255],
        },
        TrayIconStyle::F => match percent {
            Some(value) if value <= 10 => [255, 112, 126, 255],
            Some(value) if value <= 25 => [255, 184, 92, 255],
            Some(_) => [101, 255, 202, 255],
            None => [154, 164, 181, 255],
        },
    };
    for y in 0..TRAY_ICON_SIZE as i32 {
        for x in 0..TRAY_ICON_SIZE as i32 {
            let mask_offset = y as usize * TRAY_ICON_SIZE + x as usize;
            let alpha = text_mask[mask_offset] as u16;
            if alpha > 0 {
                let offset = mask_offset * 4;
                if matches!(style, TrayIconStyle::G | TrayIconStyle::H) {
                    // 透明图标使用字形本身的透明度，避免抗锯齿边缘出现黑底。
                    rgba[offset..offset + 3].copy_from_slice(&digit_color[..3]);
                    rgba[offset + 3] = alpha as u8;
                    continue;
                }
                for channel in 0..3 {
                    rgba[offset + channel] = ((rgba[offset + channel] as u16 * (255 - alpha)
                        + digit_color[channel] as u16 * alpha)
                        / 255) as u8;
                }
                rgba[offset + 3] = 255;
            }
        }
    }
    Image::new_owned(rgba, TRAY_ICON_SIZE as u32, TRAY_ICON_SIZE as u32)
}

fn quota_tray_tooltip(quota: Option<&codex::TrayQuota>) -> String {
    match quota {
        Some(value) => {
            let reset = chrono::DateTime::from_timestamp(value.resets_at, 0)
                .map(|time| {
                    time.with_timezone(&chrono::Local)
                        .format("%m月%d日 %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|| "未知时间".to_string());
            format!(
                "Codex 剩余用量 {}% · {} 重置",
                value.remaining_percent, reset
            )
        }
        None => "Codex 剩余用量暂无快照".to_string(),
    }
}

pub(crate) fn isolated_audit() -> bool {
    cfg!(debug_assertions)
        && std::env::var_os("ASTRION_AUDIT_MODE").as_deref() == Some(std::ffi::OsStr::new("1"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // 只有调试版可启用隔离审查。窗口创建前即隔离标识，避免与已安装的工作台争抢单实例和焦点。
    let audit_mode = isolated_audit();
    #[cfg(debug_assertions)]
    let context = if audit_mode {
        let mut context = context;
        let config = context.config_mut();
        config.identifier = format!("com.local.astrion-audit-{}", std::process::id());
        if std::env::var_os("ASTRION_AUDIT_HIDDEN").as_deref() == Some(std::ffi::OsStr::new("1")) {
            for window in &mut config.app.windows {
                window.visible = false;
                window.focus = false;
                window.focusable = false;
                window.skip_taskbar = true;
            }
        }
        context
    } else {
        context
    };
    #[cfg(windows)]
    if let Err(error) = windows_shell::set_app_identity(&context.config().identifier) {
        eprintln!("{error}");
    }
    let builder = tauri::Builder::default();
    let builder = if audit_mode {
        builder.plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("isolated-audit")
                .js_init_script("window.__ASTRION_ISOLATED__=true;")
                .build(),
        )
    } else {
        // 单实例插件必须最先注册，避免开机启动项或快捷方式重复拉起工作台。
        builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
    };
    let app=builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(git::ProjectProcessState::default())
        .manage(system_performance::SystemPerformanceState::default())
        .manage(testing::TestProcessState::default())
        .manage(testing::TestCaseGenerationState::default())
        .setup(move |app| {
            #[cfg(windows)]
            if let Some(window) = app.get_webview_window("main") {
                match windows_shell::install_window_icons(&window) {
                    Ok(icons) => {
                        app.manage(icons);
                    }
                    Err(error) => eprintln!("设置任务栏图标失败：{error}"),
                }
            }
            app.handle().plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))?;
            #[cfg(not(debug_assertions))]
            {
                use tauri_plugin_autostart::ManagerExt;
                if !app.autolaunch().is_enabled().unwrap_or(false) {
                    let _ = app.autolaunch().enable();
                }
            }

            // 开发审查模式必须显式指定隔离目录，避免桌面样式验收写入用户正在使用的数据库。
            let path = if audit_mode {
                let directory = std::env::var_os("ASTRION_AUDIT_DATA_DIR")
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| std::io::Error::other("审查模式缺少 ASTRION_AUDIT_DATA_DIR"))?;
                PathBuf::from(directory).join("workbench.sqlite3")
            } else {
                app.path().app_data_dir()?.join("workbench.sqlite3")
            };
            ensure_parent(&path).map_err(std::io::Error::other)?;
            if let Some(directory) = path.parent() { diagnostics::initialize(directory.join("diagnostics")); }
            let state = DatabaseState::new(path).map_err(std::io::Error::other)?;
            state.connect().map_err(std::io::Error::other)?.execute(
                "UPDATE api_sources SET sync_status=CASE WHEN last_synced_at IS NULL THEN 'error' ELSE 'stale' END,last_error='上次同步未正常完成，已保留现有缓存。' WHERE sync_status='syncing'",[]
            )?;
            testing::recover_incomplete_test_runs(&state).map_err(std::io::Error::other)?;
            app.manage(state.clone());
            // 审查副本不创建托盘，不启动消息发送、定时扫描或任务恢复。
            if audit_mode {
                return Ok(());
            }

            let show_item = MenuItem::with_id(app, "show", "打开工作台", true, None::<&str>)?;
            let email_item = CheckMenuItem::with_id(
                app,
                "codex-email-toggle",
                "Codex完成邮件（未配置）",
                true,
                false,
                None::<&str>,
            )?;
            app.manage(email::EmailTrayMenuItem(email_item.clone()));
            let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &email_item, &quit_item])?;
            // 启动窗口不等待网络或历史文件扫描，托盘额度由后台异步填充。
            let initial_quota: Option<codex::TrayQuota> = None;
            let initial_tray_style = tray_icon_style_for_state(&state).unwrap_or_default();
            let initial_icon = quota_tray_icon(
                initial_quota
                    .as_ref()
                    .map(|value| value.remaining_percent),
                initial_tray_style,
            );
            let tray_builder = TrayIconBuilder::with_id("workbench-tray")
                .tooltip(quota_tray_tooltip(initial_quota.as_ref()))
                .icon(initial_icon)
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "codex-email-toggle" => {
                        let state = app.state::<DatabaseState>();
                        let current = email::status_for_state(&state);
                        if email::set_enabled_for_state(&state, !current.enabled).is_err() {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.unminimize();
                                let _ = window.set_focus();
                                let _ = window.eval("window.location.hash='#/settings'");
                            }
                        }
                        email::sync_tray_menu(app, &state);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(window) = tray.app_handle().get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                });
            tray_builder.build(app)?;

            let quota_app = app.handle().clone();
            let quota_state = state.clone();
            std::thread::spawn(move || {
                let mut previous = initial_quota;
                loop {
                    let current = codex::latest_tray_quota();
                    if current == previous {
                        std::thread::sleep(std::time::Duration::from_secs(30));
                        continue;
                    }
                    if let Some(tray) = quota_app.tray_by_id("workbench-tray") {
                        let style = tray_icon_style_for_state(&quota_state).unwrap_or_default();
                        let icon = quota_tray_icon(
                            current.as_ref().map(|value| value.remaining_percent),
                            style,
                        );
                        let _ = tray.set_icon(Some(icon));
                        let _ = tray.set_tooltip(Some(quota_tray_tooltip(current.as_ref())));
                    }
                    previous = current;
                    std::thread::sleep(std::time::Duration::from_secs(30));
                }
            });

            app.manage(apifox::start_api_export_server(state.clone()));
            jenkins::resume_active_publishes(app.handle().clone(), &state)
                .map_err(std::io::Error::other)?;
            email::initialize_for_state(&state).map_err(std::io::Error::other)?;
            email::sync_tray_menu(app.handle(), &state);
            let history_state = state.clone();
            let history_app = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(error) = diagnostics::run_task("daily-backup", "每日数据备份", || maintenance::ensure_daily_backup_for_state(&history_state)) {
                    eprintln!("启动时创建每日数据库备份失败：{error}");
                }
                if let Err(error) = diagnostics::run_task("parity","PC 与 APP 对照",||parity::sync_feature_parity_for_state(&history_state)) {
                    eprintln!("启动时同步 PC/APP 对照矩阵失败：{error}");
                }
                if let Err(error) = diagnostics::run_task("videos","视频流水线",||videos::sync_video_pipeline_for_state(&history_state)) {
                    eprintln!("启动时同步视频生产流水线失败：{error}");
                }
                match diagnostics::run_task("history-sync", "历史记录同步", || reports::sync_history_if_sources_changed(&history_state)) {
                    Ok(_) => { let _ = history_app.emit("codex-data-updated", ()); }
                    Err(error) => eprintln!("启动时同步 Codex 历史失败：{error}"),
                }
                if let Err(error) = knowledge::sync_knowledge_for_state(&history_state) {
                    eprintln!("启动时自动整理知识失败：{error}");
                }
                if let Err(error)=diagnostics::run_task("suggestions","任务建议",||suggestions::sync_task_suggestions_for_state(&history_state)) {
                    eprintln!("启动时提取任务建议失败：{error}");
                }
                if let Err(error) = notifications::sync_codex_notifications_for_state(&history_state) {
                    eprintln!("启动时同步 Codex 完成提醒失败：{error}");
                }
                email::sync_tray_menu(&history_app, &history_state);
            });
            let token_refresh_state = state.clone();
            let token_refresh_app = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(30));
                loop {
                    match codex::scan_codex_sessions_for_state(&token_refresh_state) {
                        Ok(_) => { let _ = token_refresh_app.emit("codex-data-updated", ()); }
                        Err(error) => eprintln!("自动刷新 Codex Token 失败：{error}"),
                    }
                    std::thread::sleep(std::time::Duration::from_secs(10 * 60));
                }
            });
            let notification_state = state.clone();
            std::thread::spawn(move || loop {
                if let Err(error) = diagnostics::run_task("notifications", "完成消息同步", || notifications::sync_codex_notifications_for_state(&notification_state)) {
                    eprintln!("同步 Codex 完成提醒失败：{error}");
                }
                std::thread::sleep(std::time::Duration::from_secs(15));
            });
            let email_state = state.clone();
            let email_app = app.handle().clone();
            std::thread::spawn(move || loop {
                let task_state = email_state.clone();
                match tauri::async_runtime::block_on(tauri::async_runtime::spawn_blocking(
                    move || email::process_due_deliveries_for_state(&task_state),
                )) {
                    Ok(Ok(_)) => {}
                    Ok(Err(error)) => {
                        email::record_worker_error_for_state(&email_state, &error);
                        eprintln!("处理 Codex 完成邮件失败：{error}");
                    }
                    Err(error) => {
                        email::record_worker_error_for_state(&email_state, &error.to_string());
                        eprintln!("邮件后台任务异常结束：{error}");
                    }
                }
                email::sync_tray_menu(&email_app, &email_state);
                std::thread::sleep(std::time::Duration::from_secs(15));
            });
            let maintenance_state = state.clone();
            std::thread::spawn(move || loop {
                let now = chrono::Local::now();
                let maintenance_date = now.format("%Y-%m-%d").to_string();
                if let Err(error) = diagnostics::run_task("weekly-audit", "自动周检", || audit::ensure_weekly_audit_for_state(&maintenance_state)) {
                    eprintln!("自动周检或漏跑补偿失败：{error}");
                }
                if let Err(error) = tauri::async_runtime::block_on(
                    content::ensure_content_for_date(maintenance_state.clone(), now.date_naive()),
                ) {
                    eprintln!("自动补齐当天内容失败：{error}");
                }
                let last_maintenance = maintenance_state.connect().ok().and_then(|connection| {
                    connection.query_row("SELECT value FROM app_meta WHERE key='last_daily_maintenance_date'", [], |row| row.get::<_, String>(0)).ok()
                });
                if now.hour() >= 22 && last_maintenance.as_deref() != Some(&maintenance_date) {
                    let mut failed = false;
                    for result in [
                        codex::scan_codex_sessions_for_state(&maintenance_state).map(|_| ()),
                        git::scan_git_repositories_for_state(&maintenance_state).map(|_| ()),
                        diagnostics::run_task("reports","定时报告",||reports::ensure_scheduled_reports(&maintenance_state)).map(|_| ()) ,
                        knowledge::sync_knowledge_for_state(&maintenance_state).map(|_| ()),
                        diagnostics::run_task("suggestions","任务建议",||suggestions::sync_task_suggestions_for_state(&maintenance_state)).map(|_| ()) ,
                    ] {
                        if let Err(error) = result { failed = true; eprintln!("每日维护失败：{error}"); }
                    }
                    if !failed {
                        if let Ok(connection) = maintenance_state.connect() {
                            let _ = connection.execute("INSERT INTO app_meta(key,value) VALUES('last_daily_maintenance_date',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [&maintenance_date]);
                        }
                    }
                    let tomorrow = now.date_naive() + Duration::days(1);
                    if let Err(error) = tauri::async_runtime::block_on(
                        content::ensure_content_for_date(maintenance_state.clone(), tomorrow),
                    ) {
                        eprintln!("生成第二天内容标题失败：{error}");
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(60));
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_version,
            diagnostics::list_background_task_status,
            diagnostics::sync::list_sync_status,
            tray_icon_style,
            set_tray_icon_style,
            database::database_health,
            capture::list_quick_captures,
            capture::save_quick_capture,
            capture::archive_quick_capture,
            capture::delete_quick_capture,
            wellbeing::get_daily_checkin,
            wellbeing::save_daily_checkin,
            maintenance::backup_status,
            maintenance::create_database_backup,
            maintenance::export_database_backup,
            maintenance::restore_database_backup,
            maintenance::check_for_updates,
            maintenance::updater_proxy,
            database::list_tasks,
            database::save_task,
            database::delete_task,
            suggestions::sync_task_suggestions,
            system_performance::system_performance_snapshot,
            system_performance::optimize_system_memory,
            tapd::tapd_status,
            tapd::list_tapd_projects,
            tapd::save_tapd_project,
            tapd::remove_tapd_project,
            tapd::save_tapd_project_automation,
            tapd::preview_tapd_project_automation,
            tapd::set_tapd_automation_paused,
            tapd::save_tapd_auto_fix_settings,
            tapd::save_tapd_credentials,
            tapd::clear_tapd_credentials,
            tapd::test_tapd_connection,
            tapd::sync_tapd_items,
            tapd::list_tapd_items,
            tapd::list_tapd_codex_jobs,
            tapd::execute_tapd_codex_job,
            tapd::read_tapd_process_report,
            tapd::start_tapd_codex_job,
            tapd::continue_tapd_codex_job,
            tapd::run_tapd_codex_job_tests,
            tapd::review_tapd_codex_job,
            tapd::review::retry_tapd_review_steps,
            database::token_summary,
            database::token_analysis,
            database::list_conversation_metrics,
            database::set_conversation_project,
            database::token_trend,
            database::project_token_metrics,
            database::model_token_metrics,
            database::search_workspace,
            apifox::apifox_credential_status,
            apifox::save_apifox_token,
            apifox::clear_apifox_token,
            apifox::list_api_sources,
            apifox::catalog::api_sync_check,
            apifox::catalog::api_change_log,
            apifox::catalog::api_project_link,
            apifox::catalog::set_api_favorite,
            apifox::save_api_source,
            apifox::remove_api_source,
            apifox::sync_api_source,
            apifox::sync_all_api_sources,
            apifox::list_api_endpoints,
            apifox::get_api_endpoint,
            apifox::get_api_tag_export,
            apifox::get_api_test_config,
            apifox::save_api_test_config,
            apifox::clear_api_test_token,
            apifox::preview_api_endpoint_test,
            apifox::execute_api_endpoint_test,
            apifox::get_api_code_template,
            apifox::save_api_code_template,
            apifox::render_api_endpoint_markdown,
            apifox::render_api_endpoint_request_code,
            content::list_content_ideas,
            content::generate_daily_content,
            content::update_content_status,
            codex::scan_codex_sessions,
            codex::recalculate_token_usage,
            codex::codex_quota,
            codex_video::codex_cli_status,
            codex_video::content_video_job,
            codex_video::start_content_video_job,
            notifications::sync_codex_notifications,
            notifications::list_notifications,
            notifications::mark_notification_read,
            notifications::mark_all_notifications_read,
            notifications::review_notification,
            inbox::list_inbox_items,
            inbox::update_inbox_status,
            inbox::create_task_from_inbox,
            jenkins::jenkins_connection_status,
            jenkins::test_jenkins_connection,
            jenkins::save_jenkins_connection,
            jenkins::list_jenkins_jobs,
            jenkins::list_jenkins_job_branches,
            jenkins::set_jenkins_job_favorite,
            jenkins::set_jenkins_job_display_name,
            jenkins::trigger_jenkins_publish,
            jenkins::list_jenkins_publish_records,
            jenkins::get_jenkins_publish_status,
            jenkins::open_jenkins_url,
            email::email_notification_status,
            email::save_qq_email_config,
            email::delete_qq_email_config,
            email::test_qq_email,
            email::set_codex_email_enabled,
            email::retry_failed_emails,
            git::scan_git_repositories,
            git::git_scan_configuration,
            git::git_scan_status,
            git::save_git_scan_configuration,
            git::list_repository_assets,
            project_identity::list_project_profiles,
            project_identity::save_project_profile,
            project_identity::preview_project_profile,
            git::repository_asset_details,
            project_workspace::project_overview,
            project_workspace::work_record_context,
            git::save_repository_asset,
            git::generate_commit_plan,
            git::set_repository_pinned,
            git::set_repository_hidden,
            git::set_repository_category,
            git::start_repository_project,
            git::stop_repository_project,
            git::list_running_repository_projects,
            git::open_repository_runtime_url,
            git::open_repository_in_editor,
            git::git_credential_status,
            git::save_git_default_credential,
            git::clear_git_default_credential,
            git::git_repository_status,
            git::git_fetch_repository,
            git::git_pull_repository,
            git::git_resolve_pull_conflicts,
            git::git_stage_repository_changes,
            git::git_repository_file_diff,
            git::git_repository_commit_files,
            git::git_repository_commit_file_diff,
            git::git_discard_repository_changes,
            git::git_smart_sync_repository,
            git::git_unstage_repository_changes,
            git::git_abort_repository_merge,
            git::git_stash_repository_changes,
            git::git_restore_repository_stash,
            git::git_push_repository,
            git::git_switch_repository_branch,
            git::git_merge_repository_branch,
            git::git_revert_repository_commit,
            git::execute_commit_plan_group,
            reports::list_reports,
            reports::report_sources,
            reports::generate_report,
            reports::backfill_historical_reports,
            reports::daily_activity,
            reports::history_coverage,
            reports::save_report,
            reports::editor::report_editor_data,
            reports::editor::save_report_draft,
            reports::set_report_locked,
            knowledge::list_knowledge,
            knowledge::sync_knowledge,
            knowledge::save_knowledge,
            knowledge::delete_knowledge,
            knowledge::list_knowledge_versions,
            knowledge::list_knowledge_codex_jobs,
            knowledge::start_knowledge_codex_job,
            ai::ai_status,
                ai::models::save_ai_models,
            ai::save_deepseek_key,
            ai::clear_deepseek_key,
            ai::test_deepseek,
            ai::gomoku_deepseek_move,
            ai::translate_text,
            ai::translate_error,
            ai::refine_report_with_ai,
            ai::ask_knowledge,
            testing::list_test_menus,
            testing::sync_dynamic_test_menus,
            testing::list_test_projects,
            testing::get_test_project,
            testing::list_test_scenarios,
            testing::list_test_suites,
            testing::start_test_case_generation,
            testing::get_test_case_generation,
            testing::list_test_case_generations,
            testing::recommend_tests_from_git,
            testing::list_test_runs,
            testing::read_test_report,
            testing::read_test_artifact,
            testing::preflight_test,
            testing::start_test_run,
            testing::get_test_run,
            testing::cancel_test_run,
            testing::export_test_report_pdf,
            testing::export_test_report_markdown,
            testing::get_existing_test_report_pdf,
            testing::open_test_report_pdf,
            parity::sync_feature_parity,
            parity::list_feature_parity,
            parity::save_feature_parity_review,
            videos::list_local_videos,
            videos::read_video_cover,
            videos::open_local_video,
            videos::reveal_local_video,
            videos::video_project_details,
            videos::reveal_local_file,
            videos::sync_video_pipeline,
            videos::list_video_jobs,
            videos::save_video_job_type,
            videos::list_video_publish_records,
            videos::save_video_publish_record,
            vip::vip_status,
            vip::activate_vip,
            vip::deactivate_vip,
            toolchain::scan_toolchains,
            toolchain::list_toolchains,
            audit::run_weekly_audit,
            audit::ensure_weekly_audit,
            audit::list_weekly_audits,
            worktime::list_work_sessions,
            worktime::work_summary,
            worktime::save_work_session,
            worktime::delete_work_session,
            worktime::work_time_settings,
            worktime::save_work_time_settings,
        ])
        .build(context)
        .expect("failed to build ASTRION");
    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            let state = app_handle.state::<git::ProjectProcessState>();
            let database = app_handle.state::<database::DatabaseState>();
            git::stop_all_repository_projects(&state, &database);
        }
    });
}

#[cfg(test)]
mod tray_tests {
    use super::*;

    #[test]
    fn renders_remaining_percentage_as_tray_icon() {
        let icon = quota_tray_icon(Some(53), TrayIconStyle::B);
        assert_eq!(icon.width(), 64);
        assert_eq!(icon.height(), 64);
        assert_eq!(icon.rgba().len(), 64 * 64 * 4);
        assert!(icon
            .rgba()
            .chunks_exact(4)
            .any(|pixel| pixel[0] > 235 && pixel[1] > 235 && pixel[2] > 235));
        let opaque_pixels = icon
            .rgba()
            .chunks_exact(4)
            .filter(|pixel| pixel[3] == 255)
            .count();
        assert!(opaque_pixels > 3_850, "托盘背景应接近填满 64px 画布");
    }

    #[test]
    fn tray_icon_uses_clear_low_quota_warning_without_changing_digits() {
        let low = quota_tray_icon(Some(5), TrayIconStyle::B);
        let normal = quota_tray_icon(Some(55), TrayIconStyle::B);
        assert_ne!(low.rgba(), normal.rgba(), "低额度应使用更醒目的暖色数字");
    }

    #[test]
    fn three_digit_quota_remains_tall_and_readable() {
        let mask = tray_text_mask("100");
        let visible_pixels = mask.iter().filter(|alpha| **alpha >= 32).count();
        let rows = (0..TRAY_ICON_SIZE)
            .filter(|y| {
                mask[y * TRAY_ICON_SIZE..(y + 1) * TRAY_ICON_SIZE]
                    .iter()
                    .any(|alpha| *alpha >= 32)
            })
            .collect::<Vec<_>>();
        let height = rows.last().unwrap() - rows.first().unwrap() + 1;
        assert!(visible_pixels > 250, "三位数必须保留足够的可见笔画");
        assert!(height >= 24, "三位数不能缩成难以识别的小字");
    }

    #[test]
    fn two_digit_quota_has_visible_spacing_at_tray_scale() {
        let mask = tray_text_mask("11");
        let active_columns = (0..TRAY_ICON_SIZE)
            .map(|x| (0..TRAY_ICON_SIZE).any(|y| mask[y * TRAY_ICON_SIZE + x] >= 32))
            .collect::<Vec<_>>();
        let first = active_columns.iter().position(|active| *active).unwrap();
        let last = active_columns.iter().rposition(|active| *active).unwrap();
        let widest_internal_gap = active_columns[first..=last]
            .split(|active| *active)
            .map(|gap| gap.len())
            .max()
            .unwrap_or(0);
        assert!(widest_internal_gap >= 3, "两位数字之间应保留清晰间距");
    }

    #[cfg(windows)]
    #[test]
    fn loads_windows_system_font_for_tray_digits() {
        assert!(
            tray_font().is_some(),
            "Windows 应优先使用 Segoe UI 系统字体"
        );
        let mask = tray_text_mask("53");
        assert!(
            mask.iter().any(|alpha| (1..255).contains(alpha)),
            "系统字体应包含抗锯齿灰度边缘"
        );
    }

    #[test]
    fn circular_style_keeps_progress_ring_visible() {
        let icon = quota_tray_icon(Some(54), TrayIconStyle::C);
        let pixel = |x: usize, y: usize| {
            let offset = (y * 64 + x) * 4;
            &icon.rgba()[offset..offset + 4]
        };
        assert_ne!(pixel(32, 3), pixel(3, 32), "环形进度与剩余轨道应可区分");
        assert!(
            pixel(32, 3)[0..3].iter().all(|channel| *channel >= 230),
            "C 方案进度段应使用明显的偏白高亮色"
        );
        assert!(
            pixel(3, 32)[0..3].iter().all(|channel| *channel <= 96),
            "C 方案已用部分调浅后仍应明显弱于剩余额度"
        );
        assert_eq!(pixel(32, 3)[3], 255);
        assert_eq!(pixel(3, 32)[3], 255);
        assert_eq!(pixel(32, 32)[3], 0, "C 方案圆心应透明且不显示数字");
        for y in 0..TRAY_ICON_SIZE {
            for x in 0..TRAY_ICON_SIZE {
                let dx = x as f64 - 31.5;
                let dy = y as f64 - 31.5;
                if (dx * dx + dy * dy).sqrt() < 18.0 {
                    assert_eq!(pixel(x, y)[3], 0, "C 方案圆环内部不能出现数字或底色");
                }
            }
        }
    }

    #[test]
    fn supported_tray_styles_render_distinct_icons_and_default_to_b() {
        let styles = [
            TrayIconStyle::A,
            TrayIconStyle::B,
            TrayIconStyle::C,
            TrayIconStyle::D,
            TrayIconStyle::E,
            TrayIconStyle::F,
            TrayIconStyle::G,
            TrayIconStyle::H,
        ];
        let icons = styles.map(|style| quota_tray_icon(Some(57), style));
        for index in 0..icons.len() {
            for other in index + 1..icons.len() {
                assert_ne!(icons[index].rgba(), icons[other].rgba());
            }
        }
        assert_eq!(TrayIconStyle::from_saved(None), TrayIconStyle::B);
        assert_eq!(TrayIconStyle::from_saved(Some("unknown")), TrayIconStyle::B);
        for style in styles {
            assert_eq!(TrayIconStyle::from_saved(Some(style.as_str())), style);
            assert_eq!(TrayIconStyle::from_input(style.as_str()).unwrap(), style);
        }
        assert_eq!(TrayIconStyle::from_input(" g ").unwrap(), TrayIconStyle::G);
        assert!(TrayIconStyle::from_input("unknown").is_err());
    }

    #[test]
    fn transparent_digits_are_larger_and_keep_background_clear() {
        for text in ["0", "5", "11", "57", "99", "100", "--"] {
            let normal = tray_text_mask(text);
            let large =
                system_font_text_mask(text, true).unwrap_or_else(|| bitmap_text_mask(text, true));
            let height = |mask: &[u8]| {
                (0..TRAY_ICON_SIZE)
                    .filter(|y| {
                        mask[y * TRAY_ICON_SIZE..(y + 1) * TRAY_ICON_SIZE]
                            .iter()
                            .any(|alpha| *alpha >= 32)
                    })
                    .count()
            };
            assert!(
                height(&large) > height(&normal),
                "{text} 应比带底色样式更大"
            );
            for mask in [&large, &bitmap_text_mask(text, true)] {
                for edge in 0..TRAY_ICON_SIZE {
                    assert_eq!(mask[edge], 0);
                    assert_eq!(mask[63 * 64 + edge], 0);
                    assert_eq!(mask[edge * 64], 0);
                    assert_eq!(mask[edge * 64 + 63], 0);
                }
            }
            let percent = text.parse::<u8>().ok();
            let icon = quota_tray_icon(percent, TrayIconStyle::G);
            for (pixel, alpha) in icon.rgba().chunks_exact(4).zip(&large) {
                assert_eq!(pixel[3], *alpha, "只能绘制字形，不能添加底色");
                if *alpha > 0 {
                    assert_eq!(&pixel[..3], &tray_palette(percent).0);
                }
            }
            let light_icon = quota_tray_icon(percent, TrayIconStyle::H);
            for (pixel, alpha) in light_icon.rgba().chunks_exact(4).zip(&large) {
                assert_eq!(pixel[3], *alpha, "浅色数字应沿用大字形和透明背景");
                if *alpha > 0 && percent.is_some_and(|value| value > 25) {
                    assert!(pixel[..3].iter().all(|channel| *channel >= 230));
                }
            }
        }
    }

    #[test]
    fn progress_styles_fill_monotonically_and_handle_missing_quota() {
        for style in [TrayIconStyle::C, TrayIconStyle::D, TrayIconStyle::E] {
            let empty = quota_tray_icon(Some(0), style);
            let full = quota_tray_icon(Some(100), style);
            let mut previous = 0;
            for percent in [0, 1, 10, 25, 57, 99, 100] {
                let icon = quota_tray_icon(Some(percent), style);
                let filled = icon
                    .rgba()
                    .chunks_exact(4)
                    .zip(empty.rgba().chunks_exact(4))
                    .filter(|(pixel, empty_pixel)| pixel != empty_pixel)
                    .count();
                assert!(filled >= previous, "{style:?} 进度不能倒退");
                if percent > 0 {
                    assert!(filled > 0, "非零额度应显示进度");
                }
                previous = filled;
                // 背景轮廓固定；更新额度时不能叠加数字或多余背景。
                assert!(icon
                    .rgba()
                    .chunks_exact(4)
                    .zip(empty.rgba().chunks_exact(4))
                    .all(|(pixel, empty_pixel)| pixel[3] == empty_pixel[3]));
            }
            assert_ne!(empty.rgba(), full.rgba());
            assert_eq!(quota_tray_icon(None, style).rgba(), empty.rgba());
            assert_eq!(quota_tray_icon(Some(255), style).rgba(), full.rgba());
        }
    }

    #[test]
    fn tooltip_explains_remaining_quota() {
        let value = codex::TrayQuota {
            remaining_percent: 53,
            resets_at: 1_786_233_736,
        };
        let tooltip = quota_tray_tooltip(Some(&value));
        assert!(tooltip.contains("53%"));
        assert!(tooltip.contains("重置"));
    }
}

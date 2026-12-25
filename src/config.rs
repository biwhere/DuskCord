use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP_NAME: &str = "DuskCord";
pub const TITLEBAR_HEIGHT: f32 = 38.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseChannel {
    #[default]
    Stable,
    Ptb,
    Canary,
}

impl ReleaseChannel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Ptb => "PTB",
            Self::Canary => "Canary",
        }
    }

    pub fn app_url(self) -> &'static str {
        match self {
            Self::Stable => "https://discord.com/app",
            Self::Ptb => "https://ptb.discord.com/app",
            Self::Canary => "https://canary.discord.com/app",
        }
    }

    pub fn home_url(self) -> &'static str {
        match self {
            Self::Stable => "https://discord.com/channels/@me",
            Self::Ptb => "https://ptb.discord.com/channels/@me",
            Self::Canary => "https://canary.discord.com/channels/@me",
        }
    }

    pub fn origin_host(self) -> &'static str {
        match self {
            Self::Stable => "discord.com",
            Self::Ptb => "ptb.discord.com",
            Self::Canary => "canary.discord.com",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Warm obsidian + olive-umber & terracotta ambient glow (matches Biw's Aeri screenshot)
    #[default]
    Ember,
    /// Deep frosted midnight blue/indigo ambient glow
    Midnight,
    /// Warm espresso + muted rose-burgundy ambient glow
    Rose,
    /// Clean neutral dark minimalist glass (classic Discord feel)
    Classic,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ember => "Dusk Ember",
            Self::Midnight => "Dusk Midnight",
            Self::Rose => "Dusk Rose",
            Self::Classic => "Dusk Classic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VoiceGateMode {
    #[default]
    Ptt,
    Ptm,
}

impl VoiceGateMode {
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Ptt => "PTT",
            Self::Ptm => "PTM",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ptt => "Push to Talk",
            Self::Ptm => "Push to Mute",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub channel: ReleaseChannel,
    pub theme: ThemeMode,
    pub ambient_glow: bool,
    pub close_to_tray: bool,
    pub start_with_windows: bool,
    pub flash_taskbar_on_mention: bool,
    pub hardware_acceleration: bool,
    pub always_on_top: bool,
    pub global_voice_hotkeys: bool,
    pub auto_trim_ram: bool,
    pub ptt_enabled: bool,
    pub ptt_mode: VoiceGateMode,
    pub ptt_vk: u32,
    pub ptt_release_ms: u32,
    pub zoom_factor: f64,
    pub win_x: Option<i32>,
    pub win_y: Option<i32>,
    pub win_w: i32,
    pub win_h: i32,
    pub maximized: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            channel: ReleaseChannel::Stable,
            theme: ThemeMode::Ember,
            ambient_glow: true,
            close_to_tray: false,
            start_with_windows: false,
            flash_taskbar_on_mention: true,
            hardware_acceleration: true,
            always_on_top: false,
            global_voice_hotkeys: false,
            auto_trim_ram: true,
            ptt_enabled: false,
            ptt_mode: VoiceGateMode::Ptt,
            ptt_vk: 0x56, // 'V'
            ptt_release_ms: 150,
            zoom_factor: 1.0,
            win_x: None,
            win_y: None,
            win_w: 1300,
            win_h: 820,
            maximized: false,
        }
    }
}

pub fn vk_label(vk: u32) -> String {
    match vk {
        0x04 => "M3".into(),
        0x05 => "M4".into(),
        0x06 => "M5".into(),
        0x08 => "BKSP".into(),
        0x09 => "TAB".into(),
        0x10 | 0xA0 | 0xA1 => "SHIFT".into(),
        0x11 | 0xA2 | 0xA3 => "CTRL".into(),
        0x12 | 0xA4 | 0xA5 => "ALT".into(),
        0x14 => "CAPS".into(),
        0x20 => "SPACE".into(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0xC0 => "~".into(),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("0x{:02X}", vk),
    }
}

pub fn user_data_dir() -> PathBuf {
    let base = BaseDirs::new()
        .map(|b| b.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join(APP_NAME);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn webview_data_dir() -> PathBuf {
    let dir = user_data_dir().join("Chromium");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    user_data_dir().join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) {
    let path = config_path();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(path, json);
    }
}

pub fn resolve_launch_url(arg: &str, channel: ReleaseChannel) -> Option<String> {
    let trimmed = arg.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://discord.com/")
        || trimmed.starts_with("https://ptb.discord.com/")
        || trimmed.starts_with("https://canary.discord.com/")
        || trimmed.starts_with("https://discord.gg/")
    {
        return Some(trimmed.to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("discord://") {
        let rest = rest.trim_start_matches('/');
        if rest.starts_with("channels/") || rest.starts_with("invite/") || rest.starts_with("users/")
        {
            return Some(format!("https://{}/{}", channel.origin_host(), rest));
        }
        return Some(channel.home_url().to_string());
    }
    None
}

pub fn dir_size_mb(path: &std::path::Path) -> f64 {
    fn walk(p: &std::path::Path, acc: &mut u64, depth: u32) {
        if depth > 6 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(p) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_file() {
                if let Ok(meta) = entry.metadata() {
                    *acc += meta.len();
                }
            } else if ft.is_dir() {
                walk(&entry.path(), acc, depth + 1);
            }
        }
    }
    let mut bytes = 0u64;
    walk(path, &mut bytes, 0);
    (bytes as f64) / (1024.0 * 1024.0)
}

pub fn official_discord_dir() -> Option<PathBuf> {
    let base = BaseDirs::new()?;
    let p = base.data_local_dir().join("Discord");
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

pub fn sync_windows_autostart(enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        use crate::win32_util::to_wide;
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_SZ,
        };

        let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let name = to_wide(APP_NAME);
        let mut hkey = HKEY::default();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            )
            .is_ok()
            {
                if enabled {
                    if let Ok(exe) = std::env::current_exe() {
                        let cmd = format!("\"{}\" --minimized", exe.display());
                        let wide = to_wide(&cmd);
                        let bytes = std::slice::from_raw_parts(
                            wide.as_ptr() as *const u8,
                            wide.len() * std::mem::size_of::<u16>(),
                        );
                        let _ = RegSetValueExW(
                            hkey,
                            PCWSTR(name.as_ptr()),
                            Some(0),
                            REG_SZ,
                            Some(bytes),
                        );
                    }
                } else {
                    let _ = RegDeleteValueW(hkey, PCWSTR(name.as_ptr()));
                }
                let _ = RegCloseKey(hkey);
            }
        }
    }
}

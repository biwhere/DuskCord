use crate::config::ThemeMode;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[allow(non_snake_case)]
pub fn D2D1_ACCENT_SOFT(c: D2D1_COLOR_F) -> D2D1_COLOR_F {
    D2D1_COLOR_F { a: 0.22, ..c }
}

pub const fn rgba(hex: u32, a: f32) -> D2D1_COLOR_F {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub titlebar_bg: D2D1_COLOR_F,
    pub glow_left: D2D1_COLOR_F,
    pub glow_right: D2D1_COLOR_F,
    pub surface: D2D1_COLOR_F,
    pub pill_bg: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    pub hover: D2D1_COLOR_F,
    pub active: D2D1_COLOR_F,
    pub text: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub text_faint: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub green: D2D1_COLOR_F,
    pub amber: D2D1_COLOR_F,
    pub red: D2D1_COLOR_F,
    pub webview_bg_rgb: (u8, u8, u8),
}

impl Palette {
    pub fn for_theme(mode: ThemeMode) -> Self {
        match mode {
            // Directly inspired by Biw's Aeri screenshot:
            // deep warm obsidian base + muted olive-umber left wash + warm burnt-terracotta right glow
            ThemeMode::Ember => Self {
                titlebar_bg: rgba(0x141210, 1.0),
                glow_left: rgba(0x3A3526, 0.42),
                glow_right: rgba(0x6E2712, 0.46),
                surface: rgba(0x171311, 1.0),
                pill_bg: rgba(0xFFFFFF, 0.08),
                border: rgba(0xFFFFFF, 0.095),
                hover: rgba(0xFFFFFF, 0.11),
                active: rgba(0xFFFFFF, 0.16),
                text: rgba(0xF6F2EE, 1.0),
                text_muted: rgba(0xC2B8B0, 1.0),
                text_faint: rgba(0x8E837B, 1.0),
                accent: rgba(0xE85F3C, 1.0),
                green: rgba(0x3CB878, 1.0),
                amber: rgba(0xF0B25A, 1.0),
                red: rgba(0xD94343, 1.0),
                webview_bg_rgb: (0x12, 0x0E, 0x0C),
            },
            ThemeMode::Midnight => Self {
                titlebar_bg: rgba(0x0D1017, 1.0),
                glow_left: rgba(0x1E2A4A, 0.42),
                glow_right: rgba(0x321F5E, 0.42),
                surface: rgba(0x11151F, 1.0),
                pill_bg: rgba(0xFFFFFF, 0.075),
                border: rgba(0xFFFFFF, 0.09),
                hover: rgba(0xFFFFFF, 0.11),
                active: rgba(0xFFFFFF, 0.16),
                text: rgba(0xF0F3F8, 1.0),
                text_muted: rgba(0xAEB7C7, 1.0),
                text_faint: rgba(0x788296, 1.0),
                accent: rgba(0x6C82FF, 1.0),
                green: rgba(0x3CB878, 1.0),
                amber: rgba(0xF0B859, 1.0),
                red: rgba(0xDC474C, 1.0),
                webview_bg_rgb: (0x0D, 0x10, 0x17),
            },
            ThemeMode::Rose => Self {
                titlebar_bg: rgba(0x150F12, 1.0),
                glow_left: rgba(0x3B232B, 0.40),
                glow_right: rgba(0x6B2038, 0.44),
                surface: rgba(0x191115, 1.0),
                pill_bg: rgba(0xFFFFFF, 0.08),
                border: rgba(0xFFFFFF, 0.095),
                hover: rgba(0xFFFFFF, 0.11),
                active: rgba(0xFFFFFF, 0.16),
                text: rgba(0xF8F0F3, 1.0),
                text_muted: rgba(0xC6B2BA, 1.0),
                text_faint: rgba(0x907A83, 1.0),
                accent: rgba(0xE85E8A, 1.0),
                green: rgba(0x3CB878, 1.0),
                amber: rgba(0xF0B25A, 1.0),
                red: rgba(0xD9434F, 1.0),
                webview_bg_rgb: (0x14, 0x0E, 0x11),
            },
            ThemeMode::Classic => Self {
                titlebar_bg: rgba(0x141518, 1.0),
                glow_left: rgba(0x282A30, 0.30),
                glow_right: rgba(0x2C2F3A, 0.30),
                surface: rgba(0x18191D, 1.0),
                pill_bg: rgba(0xFFFFFF, 0.07),
                border: rgba(0xFFFFFF, 0.085),
                hover: rgba(0xFFFFFF, 0.10),
                active: rgba(0xFFFFFF, 0.15),
                text: rgba(0xF2F3F5, 1.0),
                text_muted: rgba(0xB5BAC1, 1.0),
                text_faint: rgba(0x80848E, 1.0),
                accent: rgba(0x5865F2, 1.0),
                green: rgba(0x23A55A, 1.0),
                amber: rgba(0xF0B232, 1.0),
                red: rgba(0xDA373C, 1.0),
                webview_bg_rgb: (0x14, 0x15, 0x18),
            },
        }
    }
}

/// Generates an Aeri-inspired translucent glass CSS theme for Discord web while preserving
/// 100% of Discord's native layout (server rail, channel sidebar, chat, composer, members).
pub fn build_discord_css(mode: ThemeMode, ambient_glow: bool) -> String {
    let (bg_base, glow_css, accent_hex, accent_rgb, accent_soft, surface_tint, rail_tint, border_col, text_primary, text_muted, text_faint) =
        match mode {
            ThemeMode::Ember => (
                "#110d0b",
                if ambient_glow {
                    "radial-gradient(ellipse 62% 72% at 14% 8%, rgba(86, 75, 48, 0.52) 0%, transparent 64%), radial-gradient(ellipse 60% 80% at 96% 42%, rgba(154, 48, 20, 0.56) 0%, transparent 68%), radial-gradient(ellipse 52% 54% at 48% 106%, rgba(178, 66, 26, 0.28) 0%, transparent 70%), linear-gradient(155deg, #17140f 0%, #0e0a08 55%, #180b07 100%)"
                } else {
                    "linear-gradient(180deg, #14110f 0%, #0e0b0a 100%)"
                },
                "#e85f3c",
                "232, 95, 60",
                "rgba(232, 95, 60, 0.18)",
                "rgba(16, 13, 11, 0.42)",
                "rgba(11, 9, 8, 0.54)",
                "rgba(255, 255, 255, 0.085)",
                "#f5f1ed",
                "#c4bab2",
                "#8d827a",
            ),
            ThemeMode::Midnight => (
                "#0b0e15",
                if ambient_glow {
                    "radial-gradient(ellipse 62% 72% at 14% 10%, rgba(34, 52, 96, 0.48) 0%, transparent 65%), radial-gradient(ellipse 58% 76% at 95% 45%, rgba(68, 40, 122, 0.44) 0%, transparent 68%), linear-gradient(155deg, #0d121d 0%, #090c12 58%, #100d1b 100%)"
                } else {
                    "linear-gradient(180deg, #0f131b 0%, #0a0d13 100%)"
                },
                "#6c82ff",
                "108, 130, 255",
                "rgba(108, 130, 255, 0.18)",
                "rgba(15, 19, 29, 0.48)",
                "rgba(10, 13, 20, 0.58)",
                "rgba(255, 255, 255, 0.085)",
                "#f0f3f8",
                "#b2bccd",
                "#7a8498",
            ),
            ThemeMode::Rose => (
                "#120c0f",
                if ambient_glow {
                    "radial-gradient(ellipse 62% 72% at 14% 8%, rgba(72, 38, 50, 0.44) 0%, transparent 65%), radial-gradient(ellipse 56% 78% at 96% 44%, rgba(124, 34, 64, 0.46) 0%, transparent 68%), linear-gradient(155deg, #181014 0%, #0e090c 58%, #180b10 100%)"
                } else {
                    "linear-gradient(180deg, #161013 0%, #0f0a0d 100%)"
                },
                "#e85e8a",
                "232, 94, 138",
                "rgba(232, 94, 138, 0.18)",
                "rgba(20, 13, 17, 0.46)",
                "rgba(14, 9, 12, 0.56)",
                "rgba(255, 255, 255, 0.085)",
                "#f7eff2",
                "#c7b3bb",
                "#8f7a82",
            ),
            ThemeMode::Classic => (
                "#131417",
                if ambient_glow {
                    "radial-gradient(ellipse 60% 70% at 16% 12%, rgba(56, 60, 74, 0.34) 0%, transparent 66%), radial-gradient(ellipse 55% 75% at 94% 50%, rgba(48, 52, 72, 0.32) 0%, transparent 68%), linear-gradient(180deg, #16171b 0%, #101114 100%)"
                } else {
                    "linear-gradient(180deg, #16171b 0%, #121316 100%)"
                },
                "#5865f2",
                "88, 101, 242",
                "rgba(88, 101, 242, 0.18)",
                "rgba(22, 23, 27, 0.55)",
                "rgba(16, 17, 20, 0.65)",
                "rgba(255, 255, 255, 0.08)",
                "#f2f3f5",
                "#b5bac1",
                "#80848e",
            ),
        };

    format!(
        r#"
/* ===== DuskCord — Aeri-Inspired Ambient Glass Theme (Discord Layout Preserved) ===== */
:root,
.theme-dark,
.visual-refresh .theme-dark,
.theme-midnight,
.theme-darker,
.theme-ash {{
  --dusk-accent: {accent_hex};
  --dusk-accent-rgb: {accent_rgb};
  --dusk-accent-soft: {accent_soft};
  --dusk-border: {border_col};
  --dusk-glass: rgba(255, 255, 255, 0.065);
  --dusk-glass-hover: rgba(255, 255, 255, 0.105);
  --dusk-glass-strong: rgba(255, 255, 255, 0.13);

  --background-primary: transparent !important;
  --background-secondary: {surface_tint} !important;
  --background-secondary-alt: rgba(14, 11, 10, 0.52) !important;
  --background-tertiary: {rail_tint} !important;
  --background-floating: rgba(20, 16, 15, 0.90) !important;
  --background-surface-high: rgba(28, 23, 21, 0.72) !important;
  --background-surface-higher: rgba(34, 28, 26, 0.80) !important;
  --background-surface-highest: rgba(42, 35, 32, 0.88) !important;
  --background-base-lowest: transparent !important;
  --background-base-lower: {surface_tint} !important;
  --background-base-low: rgba(18, 14, 13, 0.28) !important;
  --chat-background-default: transparent !important;
  --custom-app-top-bar-height: 0px !important;
  --custom-channel-textarea-text-area-height: 44px;
  --bg-base-primary: transparent !important;
  --bg-base-secondary: {surface_tint} !important;
  --bg-base-tertiary: {rail_tint} !important;
  --bg-overlay-chat: transparent !important;
  --bg-overlay-app-frame: transparent !important;
  --bg-overlay-2: rgba(255, 255, 255, 0.05) !important;
  --bg-overlay-3: rgba(255, 255, 255, 0.08) !important;
  --bg-overlay-selected: rgba(255, 255, 255, 0.11) !important;
  --bg-overlay-hover: rgba(255, 255, 255, 0.075) !important;
  --bg-surface-raised: rgba(28, 22, 20, 0.78) !important;
  --bg-surface-overlay: rgba(20, 16, 15, 0.90) !important;

  --channeltextarea-background: transparent !important;
  --background-modifier-hover: rgba(255, 255, 255, 0.07) !important;
  --background-modifier-active: rgba(255, 255, 255, 0.11) !important;
  --background-modifier-selected: rgba(255, 255, 255, 0.12) !important;
  --background-modifier-accent: {border_col} !important;
  --border-subtle: {border_col} !important;
  --border-faint: rgba(255, 255, 255, 0.05) !important;

  --text-normal: {text_primary} !important;
  --text-default: {text_primary} !important;
  --header-primary: {text_primary} !important;
  --text-muted: {text_muted} !important;
  --text-secondary: {text_muted} !important;
  --channels-default: {text_muted} !important;
  --interactive-normal: {text_muted} !important;
  --interactive-hover: {text_primary} !important;
  --interactive-active: {text_primary} !important;
  --interactive-muted: {text_faint} !important;

  --brand-experiment: {accent_hex} !important;
  --brand-500: {accent_hex} !important;
  --brand-560: rgba({accent_rgb}, 0.88) !important;
  --brand-experiment-15a: {accent_soft} !important;
  --brand-experiment-30a: rgba({accent_rgb}, 0.28) !important;
  --scrollbar-auto-thumb: rgba(255, 255, 255, 0.14) !important;
  --scrollbar-auto-track: transparent !important;
  --scrollbar-thin-thumb: rgba(255, 255, 255, 0.14) !important;
  --scrollbar-thin-track: transparent !important;
}}

/* Hide Discord Visual Refresh duplicate top bar so only DuskCord's native titlebar shows */
html.visual-refresh [class*="base_"] > div[class*="bar_"],
[class*="base_"] > [class*="bar_"][class*="systemBar_"],
[class*="base_"] > [class*="bar_"] {{
  display: none !important;
  height: 0px !important;
  min-height: 0px !important;
  overflow: hidden !important;
}}

/* Keep Discord layout 100% intact, make Visual Refresh shells translucent so ambient glow shines through */
[class*="appMount_"],
[class*="app_"],
[class*="bg_"],
[class*="layers_"],
[class*="layer_"],
[class*="base_"],
[class*="page_"],
[class*="content_"],
[class*="tabBody_"],
[class*="chat_"],
[class*="chatContent_"],
[class*="chatLayerWrapper_"],
[class*="messagesWrapper_"],
[class*="subtitleContainer_"],
[class*="form_"],
[class*="formWithLoadedChatInput_"],
[class*="scroller_"],
[class*="scrollerInner_"],
[class*="wrapper_"][class*="guilds_"],
nav[aria-label="Servers sidebar"] {{
  background-color: transparent !important;
  background-image: none !important;
}}

/* Restore seamless ambient glow specifically on the root frame (highest specificity) */
html,
html.visual-refresh,
body,
html.visual-refresh body,
#app-mount {{
  background-color: {bg_base} !important;
  background-image: {glow_css} !important;
  background-attachment: fixed !important;
  background-repeat: no-repeat !important;
  background-size: cover !important;
}}

/* Guild Rail (left icon strip, minimal glass feel) */
nav[aria-label="Servers sidebar"],
[class*="guilds_"] {{
  background: {rail_tint} !important;
  border-right: 1px solid {border_col} !important;
}}

/* Channel Sidebar & User Panel */
[class*="sidebar_"],
[class*="sidebarList_"] {{
  background: {surface_tint} !important;
  border-right: 1px solid {border_col} !important;
}}

[class*="panels_"] {{
  background: rgba(14, 10, 9, 0.62) !important;
  border: 1px solid {border_col} !important;
  backdrop-filter: blur(18px) !important;
  border-radius: 12px !important;
}}

/* Member list */
[class*="members_"],
[class*="membersWrap_"],
aside[class*="membersWrap_"] {{
  background: rgba(16, 12, 11, 0.30) !important;
  border-left: 1px solid {border_col} !important;
}}

/* Top channel header bar */
[class*="title_"][class*="container_"],
header[class*="header_"],
section[class*="title_"] {{
  background: rgba(18, 14, 12, 0.38) !important;
  border-bottom: 1px solid {border_col} !important;
  backdrop-filter: blur(16px) !important;
}}

/* Voice stage / call tiles blend smoothly with the dusk ambient backdrop */
[class*="callContainer_"],
[class*="voiceCallWrapper_"],
[class*="wrapper_"][class*="minimum_"] {{
  background: transparent !important;
}}

[class*="tile_"][class*="root_"],
[class*="tile_"] > [class*="tileChild_"] {{
  border-radius: 14px !important;
  border: 1px solid rgba(255, 255, 255, 0.08) !important;
  overflow: hidden !important;
}}

/* Single clean frosted rounded pill message composer (NO double box / seam behind '+' button!) */
[class*="channelTextArea_"] {{
  background: rgba(255, 255, 255, 0.068) !important;
  border: 1px solid {border_col} !important;
  border-radius: 16px !important;
  backdrop-filter: blur(20px) !important;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.22) !important;
  overflow: hidden !important;
}}

/* Strip all nested boxes, borders, shadows, and blur inside the composer */
[class*="channelTextArea_"] [class*="scrollableContainer_"],
[class*="channelTextArea_"] [class*="inner_"],
[class*="channelTextArea_"] [class*="attachWrapper_"],
[class*="channelTextArea_"] [class*="attachButton_"],
[class*="channelTextArea_"] [class*="textArea_"],
[class*="channelTextArea_"] [class*="buttons_"],
[class*="scrollableContainer_"][class*="themedBackground_"] {{
  background: transparent !important;
  background-color: transparent !important;
  border: none !important;
  border-radius: 0 !important;
  box-shadow: none !important;
  backdrop-filter: none !important;
}}

/* Soft circular hover highlight solely on the '+' upload button */
[class*="channelTextArea_"] [class*="attachButton_"]:hover {{
  background: rgba(255, 255, 255, 0.09) !important;
  border-radius: 999px !important;
}}

[class*="form_"]::before,
[class*="form_"]::after,
[class*="channelTextArea_"]::before,
[class*="channelTextArea_"]::after,
[class*="chatContent_"] [class*="form_"]::before {{
  display: none !important;
}}

/* Frosted hover/active pills on channels & buttons */
[class*="wrapper_"][class*="modeSelected_"] [class*="link_"],
[class*="channel_"][class*="selected_"] [class*="link_"] {{
  background: rgba(255, 255, 255, 0.115) !important;
  border: 1px solid rgba(255, 255, 255, 0.08) !important;
  border-radius: 10px !important;
}}

[class*="link_"] {{
  border-radius: 10px !important;
  transition: background 120ms ease !important;
}}

/* Frosted search bar */
[class*="searchBar_"],
[class*="searchBarComponent_"] {{
  background: rgba(255, 255, 255, 0.08) !important;
  border: 1px solid {border_col} !important;
  border-radius: 999px !important;
}}

/* Popouts, menus, modals & tooltips */
[class*="menu_"],
[class*="popout_"],
[class*="userPopoutOuter_"],
[class*="userProfileModalOuter_"],
[class*="root_"][role="dialog"],
[class*="tooltip_"] {{
  background: rgba(20, 16, 15, 0.88) !important;
  border: 1px solid rgba(255, 255, 255, 0.11) !important;
  backdrop-filter: blur(26px) saturate(135%) !important;
  border-radius: 14px !important;
  box-shadow: 0 18px 46px rgba(0, 0, 0, 0.45) !important;
}}

/* Aeri thin subtle scrollbars */
::-webkit-scrollbar {{
  width: 6px !important;
  height: 6px !important;
}}
::-webkit-scrollbar-track {{
  background: transparent !important;
}}
::-webkit-scrollbar-thumb {{
  background: rgba(255, 255, 255, 0.14) !important;
  border-radius: 999px !important;
}}
::-webkit-scrollbar-thumb:hover {{
  background: rgba(255, 255, 255, 0.24) !important;
}}

/* Subtle dusk accent highlight for unread pill & active reactions */
[class*="numberBadge_"] {{
  background-color: {accent_hex} !important;
}}
[class*="reactionMe_"] {{
  background: {accent_soft} !important;
  border-color: rgba({accent_rgb}, 0.55) !important;
}}
[class*="mention"] {{
  background: {accent_soft} !important;
  color: #fff3ee !important;
}}
[class*="newMessagesBar_"] {{
  background: rgba({accent_rgb}, 0.85) !important;
  backdrop-filter: blur(12px) !important;
  border-radius: 0 0 10px 10px !important;
}}
"#,
        bg_base = bg_base,
        glow_css = glow_css,
        accent_hex = accent_hex,
        accent_rgb = accent_rgb,
        accent_soft = accent_soft,
        surface_tint = surface_tint,
        rail_tint = rail_tint,
        border_col = border_col,
        text_primary = text_primary,
        text_muted = text_muted,
        text_faint = text_faint,
    )
}

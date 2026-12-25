use crate::config::{
    dir_size_mb, load_config, official_discord_dir, resolve_launch_url, save_config,
    sync_windows_autostart, user_data_dir, vk_label, AppConfig, ReleaseChannel, ThemeMode,
    VoiceGateMode, TITLEBAR_HEIGHT,
};
use crate::d2d::{D2dResources, Icon, RectF, TextAlign};
use crate::engine::{
    apply_theme_live, clear_cache, drain_events, map_shortcut, parse_discord_title, reload_page,
    set_bounds, set_ptt_state, trigger_discord_shortcut, EngineEvent, ShortcutAction, WebEngine,
    WM_ENGINE_EVENT,
};
use crate::modal_ui::{
    drain_modal_actions, open_settings_modal, open_tasks_modal, update_settings_state,
    update_tasks_data, ModalAction, WM_MODAL_ACTION,
};
use crate::theme::{rgba, Palette};
use crate::tray::{
    show_tray_menu, TrayIcon, ID_TRAY_CHANNEL_CANARY, ID_TRAY_CHANNEL_PTB, ID_TRAY_CHANNEL_STABLE,
    ID_TRAY_DEAFEN, ID_TRAY_MUTE, ID_TRAY_OPEN, ID_TRAY_PIN, ID_TRAY_QUIT, ID_TRAY_RELOAD,
    ID_TRAY_SETTINGS, ID_TRAY_TASKS, WM_TRAY_ICON,
};
use crate::win32_util::{
    apply_dwm_frame_style, apply_embedded_window_icon, client_size_px, decode_bytes_to_d2d_bitmap,
    flash_taskbar, monitor_work_area, open_external, to_wide, window_dpi_scale, window_rect_px,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Controller};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1HwndRenderTarget, ID2D1RenderTarget, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, RegisterHotKey, TrackMouseEvent, UnregisterHotKey,
    HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_MENU,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
    GetMessageW, GetSystemMetrics, IsIconic, IsWindowVisible, IsZoomed, KillTimer, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer, SetWindowPos,
    SetWindowTextW, ShowWindow, TranslateMessage, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, HTBOTTOM,
    HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT,
    HTTOPRIGHT, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, MINMAXINFO, MSG, NCCALCSIZE_PARAMS,
    SM_CXFRAME, SM_CXPADDEDBORDER, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCACTIVATE,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER,
    WNDCLASSEXW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};

pub const MAIN_CLASS: &str = "DuskCordMainWindow";
const TIMER_ANIM: usize = 801;
const TIMER_RAM: usize = 802;
const TIMER_PTT: usize = 803;
const HOTKEY_MUTE: i32 = 1;
const HOTKEY_DEAFEN: i32 = 2;

const APP_ICON_BYTES: &[u8] = include_bytes!("../assets/app.ico");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleHit {
    ThemeCycle,
    PttPill,
    RamPill,
    Home,
    Reload,
    Pin,
    Settings,
    Minimize,
    Maximize,
    Close,
}

struct AppState {
    hwnd: HWND,
    cfg: AppConfig,
    palette: Palette,
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    app_icon_bmp: Option<ID2D1Bitmap>,
    engine: WebEngine,
    controller: Option<ICoreWebView2Controller>,
    core: Option<ICoreWebView2>,
    tray: TrayIcon,

    splash_active: bool,
    splash_status: String,
    loading: bool,
    is_fullscreen: bool,
    saved_rect: Option<RECT>,

    subtitle: String,
    unread_count: u32,
    unread_dot: bool,
    ram_mb: f64,
    exe_size_mb: f64,
    official_discord_mb: Option<f64>,

    toast_text: Option<(String, Instant)>,
    start_time: Instant,
    hits: Vec<(RectF, TitleHit)>,
    hover: Option<TitleHit>,
    tracking_mouse: bool,
    hotkeys_registered: bool,
    ptt_talking: bool,
    ptt_last_pressed: Option<Instant>,
    quitting: bool,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

impl AppState {
    fn sync_hotkeys(&mut self) {
        if self.hotkeys_registered {
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_MUTE);
                let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_DEAFEN);
            }
            self.hotkeys_registered = false;
        }
        if self.cfg.global_voice_hotkeys {
            unsafe {
                let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_SHIFT.0);
                let ok1 = RegisterHotKey(Some(self.hwnd), HOTKEY_MUTE, mods, 0x4D).is_ok();
                let ok2 = RegisterHotKey(Some(self.hwnd), HOTKEY_DEAFEN, mods, 0x44).is_ok();
                self.hotkeys_registered = ok1 || ok2;
            }
        }
    }

    fn sync_ptt_timer(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_PTT);
            if self.cfg.ptt_enabled {
                SetTimer(Some(self.hwnd), TIMER_PTT, 25, None);
                self.ptt_talking = matches!(self.cfg.ptt_mode, VoiceGateMode::Ptm);
                self.ptt_last_pressed = None;
                if let Some(core) = &self.core {
                    set_ptt_state(core, true, self.ptt_talking);
                }
            } else {
                self.ptt_talking = false;
                self.ptt_last_pressed = None;
                if let Some(core) = &self.core {
                    set_ptt_state(core, false, true);
                }
            }
        }
    }

    fn poll_ptt(&mut self) {
        if !self.cfg.ptt_enabled {
            return;
        }
        let down = unsafe { (GetAsyncKeyState(self.cfg.ptt_vk as i32) as u16 & 0x8000) != 0 };
        let key_held = if down {
            self.ptt_last_pressed = Some(Instant::now());
            true
        } else if let Some(last) = self.ptt_last_pressed {
            last.elapsed().as_millis() < (self.cfg.ptt_release_ms as u128)
        } else {
            false
        };
        let should_talk = match self.cfg.ptt_mode {
            VoiceGateMode::Ptt => key_held,
            VoiceGateMode::Ptm => !key_held,
        };
        if should_talk != self.ptt_talking {
            self.ptt_talking = should_talk;
            if let Some(core) = &self.core {
                set_ptt_state(core, true, should_talk);
            }
            self.invalidate();
        }
    }

    fn apply_topmost(&self) {
        unsafe {
            let z = if self.cfg.always_on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let _ = SetWindowPos(self.hwnd, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast_text = Some((msg.into(), Instant::now()));
        self.invalidate();
    }

    fn invalidate(&self) {
        unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); }
    }

    fn layout_webview(&self) {
        let Some(ctrl) = &self.controller else { return };
        let (pw, ph) = client_size_px(self.hwnd);
        let top = if self.is_fullscreen {
            0
        } else {
            (TITLEBAR_HEIGHT * window_dpi_scale(self.hwnd)).round() as i32
        };
        if self.splash_active {
            unsafe { let _ = ctrl.SetIsVisible(false); }
        } else {
            set_bounds(ctrl, RECT { left: 0, top, right: pw, bottom: ph.max(top + 1) });
            unsafe { let _ = ctrl.SetIsVisible(true); }
        }
    }

    fn toggle_fullscreen(&mut self) {
        if self.is_fullscreen {
            self.is_fullscreen = false;
            if let Some(rc) = self.saved_rect.take() {
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, Default::default());
                }
            }
        } else {
            self.saved_rect = Some(window_rect_px(self.hwnd));
            self.is_fullscreen = true;
            let mon = monitor_work_area(self.hwnd);
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, mon.left, mon.top, mon.right - mon.left, mon.bottom - mon.top, Default::default());
            }
        }
        self.layout_webview();
        self.invalidate();
    }

    fn set_channel(&mut self, ch: ReleaseChannel) {
        if self.cfg.channel == ch { return; }
        self.cfg.channel = ch;
        save_config(&self.cfg);
        self.splash_active = true;
        self.splash_status = format!("Switching to Discord {}...", ch.label());
        self.layout_webview();
        if let Some(core) = &self.core {
            let w = to_wide(ch.app_url());
            unsafe { let _ = core.Navigate(PCWSTR(w.as_ptr())); }
        }
        update_settings_state(self.cfg.clone(), format!("Channel: {}", ch.label()));
        self.invalidate();
    }

    fn set_theme(&mut self, mode: ThemeMode) {
        self.cfg.theme = mode;
        self.palette = Palette::for_theme(mode);
        save_config(&self.cfg);
        if let (Some(core), Some(ctrl)) = (&self.core, &self.controller) {
            apply_theme_live(core, ctrl, mode, self.cfg.ambient_glow);
        }
        self.show_toast(format!("Theme: {}", mode.label()));
        update_settings_state(self.cfg.clone(), format!("Theme: {}", mode.label()));
    }

    fn cycle_theme(&mut self) {
        let next = match self.cfg.theme {
            ThemeMode::Ember => ThemeMode::Midnight,
            ThemeMode::Midnight => ThemeMode::Rose,
            ThemeMode::Rose => ThemeMode::Classic,
            ThemeMode::Classic => ThemeMode::Ember,
        };
        self.set_theme(next);
    }

    fn set_zoom(&mut self, z: f64) {
        let clamped = (z.clamp(0.6, 1.8) * 100.0).round() / 100.0;
        self.cfg.zoom_factor = clamped;
        save_config(&self.cfg);
        if let Some(ctrl) = &self.controller {
            unsafe { let _ = ctrl.SetZoomFactor(clamped); }
        }
        self.show_toast(format!("Zoom {:.0}%", clamped * 100.0));
        update_settings_state(self.cfg.clone(), format!("Zoom {:.0}%", clamped * 100.0));
    }

    fn persist_bounds(&mut self) {
        let is_max = unsafe { IsZoomed(self.hwnd).as_bool() };
        self.cfg.maximized = is_max;
        if !is_max && !self.is_fullscreen && !unsafe { IsIconic(self.hwnd).as_bool() } {
            let rc = window_rect_px(self.hwnd);
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w >= 500 && h >= 360 {
                self.cfg.win_x = Some(rc.left);
                self.cfg.win_y = Some(rc.top);
                self.cfg.win_w = w;
                self.cfg.win_h = h;
            }
        }
        save_config(&self.cfg);
    }

    fn handle_shortcut(&mut self, action: ShortcutAction) {
        match action {
            ShortcutAction::Reload => {
                if let Some(core) = &self.core { reload_page(core, false); }
            }
            ShortcutAction::HardReload => {
                if let Some(core) = &self.core { reload_page(core, true); self.show_toast("Hard reloaded"); }
            }
            ShortcutAction::ToggleFullscreen => self.toggle_fullscreen(),
            ShortcutAction::OpenDevTools => {
                if let Some(core) = &self.core { unsafe { let _ = core.OpenDevToolsWindow(); } }
            }
            ShortcutAction::OpenTasks => {
                let rows = self.engine.process_infos();
                open_tasks_modal(self.hwnd, self.d2d.clone(), self.palette, rows, self.exe_size_mb, self.official_discord_mb, self.engine.browser_version.clone());
            }
            ShortcutAction::OpenSettings => {
                open_settings_modal(self.hwnd, self.d2d.clone(), self.cfg.clone(), self.engine.browser_version.clone());
            }
            ShortcutAction::GoHome => {
                if let Some(core) = &self.core {
                    let w = to_wide(self.cfg.channel.home_url());
                    unsafe { let _ = core.Navigate(PCWSTR(w.as_ptr())); }
                }
            }
            ShortcutAction::ZoomIn => self.set_zoom(self.cfg.zoom_factor + 0.1),
            ShortcutAction::ZoomOut => self.set_zoom(self.cfg.zoom_factor - 0.1),
            ShortcutAction::ZoomReset => self.set_zoom(1.0),
        }
    }

    fn handle_engine_event(&mut self, evt: EngineEvent) {
        match evt {
            EngineEvent::Ready { controller, core } => {
                self.controller = Some(controller);
                self.core = Some(core);
                self.splash_status = format!("Connecting to Discord {}...", self.cfg.channel.label());
                self.layout_webview();
                self.invalidate();
            }
            EngineEvent::Failed(msg) => {
                self.splash_active = true;
                self.splash_status = format!("Error: {}", msg);
                self.invalidate();
            }
            EngineEvent::Loading(is_loading) => {
                self.loading = is_loading;
                if !is_loading && self.splash_active {
                    self.splash_active = false;
                    self.layout_webview();
                }
                if !is_loading {
                    if let (Some(core), Some(ctrl)) = (&self.core, &self.controller) {
                        apply_theme_live(core, ctrl, self.cfg.theme, self.cfg.ambient_glow);
                        set_ptt_state(core, self.cfg.ptt_enabled, !self.cfg.ptt_enabled || self.ptt_talking);
                    }
                }
                self.invalidate();
            }
            EngineEvent::TitleChanged(raw) => {
                let (count, has_dot, sub) = parse_discord_title(&raw);
                let prev = self.unread_count;
                self.unread_count = count;
                self.unread_dot = has_dot;
                self.subtitle = sub;

                let win_title = if count > 0 { format!("({}) DuskCord — Discord", count) } else { "DuskCord — Discord".to_string() };
                let tip = if count > 0 { format!("DuskCord ({} unread)", count) } else { "DuskCord".to_string() };
                unsafe { let _ = SetWindowTextW(self.hwnd, PCWSTR(to_wide(&win_title).as_ptr())); }
                self.tray.update_tooltip(&tip);

                if count > prev && self.cfg.flash_taskbar_on_mention && unsafe { GetForegroundWindow() != self.hwnd } {
                    flash_taskbar(self.hwnd);
                }
                if self.splash_active && raw.to_lowercase().contains("discord") {
                    self.splash_active = false;
                    self.layout_webview();
                }
                self.invalidate();
            }
            EngineEvent::FullScreenChanged(fs) => {
                if fs != self.is_fullscreen { self.toggle_fullscreen(); }
            }
            EngineEvent::Shortcut(act) => self.handle_shortcut(act),
            EngineEvent::CacheCleared => {
                self.show_toast("Disk cache cleared");
                update_settings_state(self.cfg.clone(), "Cache cleared (login kept)".into());
            }
        }
    }

    fn handle_modal_action(&mut self, act: ModalAction) {
        match act {
            ModalAction::SetChannel(c) => self.set_channel(c),
            ModalAction::SetTheme(t) => self.set_theme(t),
            ModalAction::ToggleAmbientGlow => {
                self.cfg.ambient_glow = !self.cfg.ambient_glow;
                save_config(&self.cfg);
                if let (Some(core), Some(ctrl)) = (&self.core, &self.controller) {
                    apply_theme_live(core, ctrl, self.cfg.theme, self.cfg.ambient_glow);
                }
                update_settings_state(self.cfg.clone(), String::new());
                self.invalidate();
            }
            ModalAction::ToggleCloseToTray => {
                self.cfg.close_to_tray = !self.cfg.close_to_tray;
                save_config(&self.cfg);
                update_settings_state(self.cfg.clone(), String::new());
            }
            ModalAction::ToggleStartWithWindows => {
                self.cfg.start_with_windows = !self.cfg.start_with_windows;
                sync_windows_autostart(self.cfg.start_with_windows);
                save_config(&self.cfg);
                update_settings_state(self.cfg.clone(), String::new());
            }
            ModalAction::ToggleFlashTaskbar => {
                self.cfg.flash_taskbar_on_mention = !self.cfg.flash_taskbar_on_mention;
                save_config(&self.cfg);
                update_settings_state(self.cfg.clone(), String::new());
            }
            ModalAction::ToggleAlwaysOnTop => {
                self.cfg.always_on_top = !self.cfg.always_on_top;
                save_config(&self.cfg);
                self.apply_topmost();
                update_settings_state(self.cfg.clone(), String::new());
                self.invalidate();
            }
            ModalAction::ToggleGlobalHotkeys => {
                self.cfg.global_voice_hotkeys = !self.cfg.global_voice_hotkeys;
                save_config(&self.cfg);
                self.sync_hotkeys();
                let note = if self.cfg.global_voice_hotkeys { "Global hotkeys ON (Ctrl+Shift+M / D)" } else { "Global hotkeys OFF" };
                update_settings_state(self.cfg.clone(), note.into());
            }
            ModalAction::ToggleAutoTrimRam => {
                self.cfg.auto_trim_ram = !self.cfg.auto_trim_ram;
                save_config(&self.cfg);
                update_settings_state(
                    self.cfg.clone(),
                    if self.cfg.auto_trim_ram { "Auto-trim RAM enabled" } else { "Auto-trim RAM disabled" }.into(),
                );
            }
            ModalAction::TrimRamNow => {
                let before = self.ram_mb;
                let after = self.engine.trim_memory();
                self.ram_mb = after;
                let rows = self.engine.process_infos();
                update_tasks_data(self.palette, rows);
                self.show_toast(format!("RAM trimmed: {:.0} -> {:.0} MB", before, after));
                self.invalidate();
            }
            ModalAction::TogglePtt => {
                self.cfg.ptt_enabled = !self.cfg.ptt_enabled;
                save_config(&self.cfg);
                self.sync_ptt_timer();
                let note = if self.cfg.ptt_enabled {
                    format!("{} ON — hold {}", self.cfg.ptt_mode.short_label(), vk_label(self.cfg.ptt_vk))
                } else {
                    format!("{} OFF — mic open", self.cfg.ptt_mode.short_label())
                };
                self.show_toast(note.clone());
                update_settings_state(self.cfg.clone(), note);
                self.invalidate();
            }
            ModalAction::CyclePttMode => {
                self.cfg.ptt_mode = match self.cfg.ptt_mode {
                    VoiceGateMode::Ptt => VoiceGateMode::Ptm,
                    VoiceGateMode::Ptm => VoiceGateMode::Ptt,
                };
                save_config(&self.cfg);
                self.sync_ptt_timer();
                let note = format!("Voice gate: {}", self.cfg.ptt_mode.label());
                self.show_toast(note.clone());
                update_settings_state(self.cfg.clone(), note);
                self.invalidate();
            }
            ModalAction::SetPttKey(vk) => {
                self.cfg.ptt_vk = vk;
                save_config(&self.cfg);
                self.show_toast(format!("PTT Key: {}", vk_label(vk)));
                update_settings_state(self.cfg.clone(), format!("PTT key bound to {}", vk_label(vk)));
                self.invalidate();
            }
            ModalAction::CyclePttDelay => {
                self.cfg.ptt_release_ms = match self.cfg.ptt_release_ms {
                    0 => 150,
                    150 => 300,
                    300 => 500,
                    _ => 0,
                };
                save_config(&self.cfg);
                update_settings_state(self.cfg.clone(), format!("PTT release delay: {} ms", self.cfg.ptt_release_ms));
            }
            ModalAction::ToggleHardwareAccel => {
                self.cfg.hardware_acceleration = !self.cfg.hardware_acceleration;
                save_config(&self.cfg);
                update_settings_state(self.cfg.clone(), "Restart DuskCord to apply GPU change".into());
            }
            ModalAction::OpenDataFolder => open_external(&user_data_dir().to_string_lossy()),
            ModalAction::ClearCache => {
                if let Some(core) = &self.core { clear_cache(self.hwnd, core); }
            }
            ModalAction::ResetZoom => self.set_zoom(1.0),
            ModalAction::OpenDevTools => self.handle_shortcut(ShortcutAction::OpenDevTools),
            ModalAction::RequestTasksRefresh => {
                let rows = self.engine.process_infos();
                self.ram_mb = rows.iter().map(|r| r.memory_kb).sum::<u64>() as f64 / 1024.0;
                update_tasks_data(self.palette, rows);
                self.invalidate();
            }
        }
    }

    fn handle_tray_cmd(&mut self, cmd: usize) {
        match cmd {
            ID_TRAY_RELOAD => self.handle_shortcut(ShortcutAction::Reload),
            ID_TRAY_MUTE => if let Some(core) = &self.core { trigger_discord_shortcut(core, "M", "KeyM", 77); },
            ID_TRAY_DEAFEN => if let Some(core) = &self.core { trigger_discord_shortcut(core, "D", "KeyD", 68); },
            ID_TRAY_PIN => self.handle_modal_action(ModalAction::ToggleAlwaysOnTop),
            ID_TRAY_TASKS => self.handle_shortcut(ShortcutAction::OpenTasks),
            ID_TRAY_SETTINGS => self.handle_shortcut(ShortcutAction::OpenSettings),
            ID_TRAY_CHANNEL_STABLE => self.set_channel(ReleaseChannel::Stable),
            ID_TRAY_CHANNEL_PTB => self.set_channel(ReleaseChannel::Ptb),
            ID_TRAY_CHANNEL_CANARY => self.set_channel(ReleaseChannel::Canary),
            _ => {}
        }
    }

    fn paint(&mut self) {
        let (pw, ph) = client_size_px(self.hwnd);
        let scale = window_dpi_scale(self.hwnd);
        let dip_w = pw as f32 / scale;
        let dip_h = ph as f32 / scale;

        if self.rt.is_none() {
            self.rt = self.d2d.create_hwnd_target(self.hwnd, pw as u32, ph as u32, scale).ok();
            self.app_icon_bmp = None;
        }
        let Some(rt_hwnd) = self.rt.clone() else { return };
        let Ok(rt) = rt_hwnd.cast::<ID2D1RenderTarget>() else { return };

        if self.app_icon_bmp.is_none() {
            if let Some(wic) = &self.d2d.wic {
                self.app_icon_bmp = decode_bytes_to_d2d_bitmap(wic, &rt, APP_ICON_BYTES);
            }
        }

        let p = self.palette;
        let d = &self.d2d;
        self.hits.clear();

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&p.titlebar_bg));
        }

        if !self.is_fullscreen {
            // Aeri ambient radial lighting across the frameless top bar
            let tb = RectF::new(0.0, 0.0, dip_w, TITLEBAR_HEIGHT);
            if self.cfg.ambient_glow {
                d.fill_radial_glow(&rt, tb, dip_w * 0.14, 14.0, dip_w * 0.42, 90.0, p.glow_left);
                d.fill_radial_glow(&rt, tb, dip_w * 0.92, 14.0, dip_w * 0.45, 95.0, p.glow_right);
            }
            d.fill_rect(&rt, RectF::new(0.0, TITLEBAR_HEIGHT - 1.0, dip_w, 1.0), p.border);

            // LEFT: Discord icon + DuskCord brand + unread badge
            let icon_x = 12.0;
            let icon_y = (TITLEBAR_HEIGHT - 18.0) * 0.5;
            if let Some(bmp) = &self.app_icon_bmp {
                let dst = RectF::new(icon_x, icon_y, 18.0, 18.0).to_d2d();
                unsafe { rt.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); }
            }
            let mut lx = 37.0;
            d.draw_text(&rt, "DuskCord", RectF::new(lx, 0.0, 62.0, TITLEBAR_HEIGHT), &d.font_brand, p.text, TextAlign::Left);
            lx += 64.0;

            if self.unread_count > 0 {
                let badge_txt = if self.unread_count > 99 { "99+".to_string() } else { self.unread_count.to_string() };
                let bw = if badge_txt.len() >= 3 { 28.0 } else { 20.0 };
                let brc = RectF::new(lx, 10.0, bw, 18.0);
                d.fill_round_rect(&rt, brc, 9.0, p.accent);
                d.draw_text(&rt, &badge_txt, brc, &d.font_badge, p.text, TextAlign::Center);
                lx += bw + 8.0;
            } else if self.unread_dot {
                d.fill_circle(&rt, lx + 4.0, TITLEBAR_HEIGHT * 0.5, 3.5, p.accent);
                lx += 14.0;
            }

            // RIGHT: minimal Aeri-style thin window buttons & frosted utility icons
            let win_btn_w = 42.0;
            let close_rc = RectF::new(dip_w - win_btn_w, 0.0, win_btn_w, TITLEBAR_HEIGHT);
            let max_rc = RectF::new(dip_w - win_btn_w * 2.0, 0.0, win_btn_w, TITLEBAR_HEIGHT);
            let min_rc = RectF::new(dip_w - win_btn_w * 3.0, 0.0, win_btn_w, TITLEBAR_HEIGHT);

            let is_max = unsafe { IsZoomed(self.hwnd).as_bool() };
            for (hit, rc, icon) in [
                (TitleHit::Minimize, min_rc, Icon::Minimize),
                (TitleHit::Maximize, max_rc, if is_max { Icon::Restore } else { Icon::Maximize }),
                (TitleHit::Close, close_rc, Icon::Close),
            ] {
                if self.hover == Some(hit) {
                    d.fill_rect(&rt, rc, if hit == TitleHit::Close { p.red } else { p.hover });
                }
                let fg = if self.hover == Some(hit) && hit == TitleHit::Close { p.text } else { p.text_muted };
                d.draw_icon(&rt, icon, rc.cx(), rc.cy(), 12.5, fg);
                self.hits.push((rc, hit));
            }

            let mut rx = min_rc.x - 6.0;
            let util_w = 30.0;
            let settings_rc = RectF::new(rx - util_w, 5.0, util_w, TITLEBAR_HEIGHT - 10.0);
            rx -= util_w + 2.0;
            let theme_rc = RectF::new(rx - util_w, 5.0, util_w, TITLEBAR_HEIGHT - 10.0);
            rx -= util_w + 2.0;
            let pin_rc = RectF::new(rx - util_w, 5.0, util_w, TITLEBAR_HEIGHT - 10.0);
            rx -= util_w + 2.0;
            let reload_rc = RectF::new(rx - util_w, 5.0, util_w, TITLEBAR_HEIGHT - 10.0);
            rx -= util_w + 2.0;
            let home_rc = RectF::new(rx - util_w, 5.0, util_w, TITLEBAR_HEIGHT - 10.0);
            rx -= util_w + 8.0;

            for (hit, rc, icon, tint) in [
                (TitleHit::Settings, settings_rc, Icon::Settings, None),
                (TitleHit::ThemeCycle, theme_rc, Icon::Spark, Some(p.accent)),
                (TitleHit::Pin, pin_rc, Icon::Pin, if self.cfg.always_on_top { Some(p.accent) } else { None }),
                (TitleHit::Reload, reload_rc, Icon::Reload, None),
                (TitleHit::Home, home_rc, Icon::Home, None),
            ] {
                if self.hover == Some(hit) {
                    d.fill_round_rect(&rt, rc, 8.0, p.hover);
                }
                let fg = tint.unwrap_or(if self.hover == Some(hit) { p.text } else { p.text_muted });
                if hit == TitleHit::Reload && self.loading {
                    let t = self.start_time.elapsed().as_secs_f32() * 6.0;
                    d.draw_arc_spinner(&rt, rc.cx(), rc.cy(), 5.5, t, 4.2, 1.5, p.accent);
                } else {
                    d.draw_icon(&rt, icon, rc.cx(), rc.cy(), 13.5, fg);
                }
                self.hits.push((rc, hit));
            }

            // Live RAM pill
            let ram_label = if self.ram_mb > 0.0 { format!("{:.0} MB", self.ram_mb) } else { "RAM".to_string() };
            let ram_rc = RectF::new(rx - 68.0, 8.0, 68.0, TITLEBAR_HEIGHT - 16.0);
            d.fill_round_rect(&rt, ram_rc, 11.0, if self.hover == Some(TitleHit::RamPill) { p.active } else { p.pill_bg });
            d.stroke_round_rect(&rt, ram_rc, 11.0, 1.0, p.border);
            d.fill_circle(&rt, ram_rc.x + 11.0, ram_rc.cy(), 3.0, if self.ram_mb < 350.0 { p.green } else { p.amber });
            d.draw_text(&rt, &ram_label, RectF::new(ram_rc.x + 17.0, ram_rc.y, ram_rc.w - 22.0, ram_rc.h), &d.font_mono, p.text_muted, TextAlign::Center);
            self.hits.push((ram_rc, TitleHit::RamPill));
            rx = ram_rc.x - 6.0;

            // Global Push to Talk / Push to Mute toggle pill
            let key_lbl = vk_label(self.cfg.ptt_vk);
            let mode_lbl = self.cfg.ptt_mode.short_label();
            let ptt_label = if self.cfg.ptt_enabled {
                format!("{} {}", mode_lbl, key_lbl)
            } else {
                mode_lbl.to_string()
            };
            let ptt_w = if self.cfg.ptt_enabled {
                (44.0 + key_lbl.len() as f32 * 6.5).clamp(62.0, 96.0)
            } else {
                48.0
            };
            let ptt_rc = RectF::new(rx - ptt_w, 8.0, ptt_w, TITLEBAR_HEIGHT - 16.0);
            let ptt_muted_hold = self.cfg.ptt_enabled
                && self.cfg.ptt_mode == VoiceGateMode::Ptm
                && !self.ptt_talking;
            let ptt_bg = if self.cfg.ptt_enabled && self.ptt_talking {
                rgba(0x3CB878, 0.28)
            } else if ptt_muted_hold {
                rgba(0xD94343, 0.28)
            } else if self.hover == Some(TitleHit::PttPill) {
                p.active
            } else {
                p.pill_bg
            };
            let ptt_border = if self.cfg.ptt_enabled && self.ptt_talking {
                p.green
            } else if ptt_muted_hold {
                p.red
            } else if self.cfg.ptt_enabled {
                rgba(0xE85F3C, 0.60)
            } else {
                p.border
            };
            d.fill_round_rect(&rt, ptt_rc, 11.0, ptt_bg);
            d.stroke_round_rect(&rt, ptt_rc, 11.0, 1.0, ptt_border);
            let dot_col = if self.cfg.ptt_enabled && self.ptt_talking {
                p.green
            } else if ptt_muted_hold {
                p.red
            } else if self.cfg.ptt_enabled {
                p.accent
            } else {
                p.text_faint
            };
            d.fill_circle(&rt, ptt_rc.x + 10.0, ptt_rc.cy(), 3.0, dot_col);
            d.draw_text(
                &rt,
                &ptt_label,
                RectF::new(ptt_rc.x + 16.0, ptt_rc.y, ptt_rc.w - 20.0, ptt_rc.h),
                &d.font_mono,
                if self.cfg.ptt_enabled { p.text } else { p.text_faint },
                TextAlign::Center,
            );
            self.hits.push((ptt_rc, TitleHit::PttPill));
            rx = ptt_rc.x - 12.0;

            // Aeri-signature centered frosted pill showing active channel / toast (draggable)
            let active_toast = self.toast_text.as_ref().filter(|(_, t)| t.elapsed().as_secs_f32() < 2.6).map(|(s, _)| s.clone());
            let pill_text = active_toast.clone().unwrap_or_else(|| {
                if !self.subtitle.is_empty() {
                    self.subtitle.clone()
                } else {
                    format!("Discord  •  {}", self.cfg.theme.label())
                }
            });
            let avail_w = rx - lx;
            if avail_w > 130.0 {
                let pw_pill = avail_w.min(420.0);
                let px_pill = (dip_w * 0.5 - pw_pill * 0.5).clamp(lx, rx - pw_pill);
                let prc = RectF::new(px_pill, 7.0, pw_pill, TITLEBAR_HEIGHT - 14.0);
                d.fill_round_rect(&rt, prc, 12.0, p.pill_bg);
                d.stroke_round_rect(&rt, prc, 12.0, 1.0, p.border);
                d.draw_text(
                    &rt,
                    &pill_text,
                    RectF::new(prc.x + 12.0, prc.y, prc.w - 24.0, prc.h),
                    &d.font_small,
                    if active_toast.is_some() { p.green } else { p.text_muted },
                    TextAlign::Center,
                );
            }
        }

        // Seamless Aeri ambient splash screen while Discord loads
        if self.splash_active {
            let top = if self.is_fullscreen { 0.0 } else { TITLEBAR_HEIGHT };
            let bg_rc = RectF::new(0.0, top, dip_w, (dip_h - top).max(1.0));
            d.fill_rect(&rt, bg_rc, p.surface);
            if self.cfg.ambient_glow {
                d.fill_radial_glow(&rt, bg_rc, dip_w * 0.16, top + (dip_h - top) * 0.20, dip_w * 0.58, (dip_h - top) * 0.65, p.glow_left);
                d.fill_radial_glow(&rt, bg_rc, dip_w * 0.90, top + (dip_h - top) * 0.52, dip_w * 0.62, (dip_h - top) * 0.78, p.glow_right);
            }

            let cx = dip_w * 0.5;
            let cy = top + (dip_h - top) * 0.45;
            let t = self.start_time.elapsed().as_secs_f32();
            d.fill_circle(&rt, cx, cy, 62.0, rgba(0xFFFFFF, 0.035));
            d.fill_circle(&rt, cx, cy, 46.0, rgba(0xFFFFFF, 0.045));
            d.draw_arc_spinner(&rt, cx, cy, 48.0, t * 3.6, 2.0, 2.8, p.accent);

            if let Some(bmp) = &self.app_icon_bmp {
                let dst = RectF::new(cx - 26.0, cy - 26.0, 52.0, 52.0).to_d2d();
                unsafe { rt.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); }
            }

            d.draw_text(&rt, "DuskCord", RectF::new(cx - 180.0, cy + 68.0, 360.0, 28.0), &d.font_title, p.text, TextAlign::Center);
            d.draw_text(&rt, &self.splash_status, RectF::new(cx - 240.0, cy + 98.0, 480.0, 22.0), &d.font_ui, p.text_muted, TextAlign::Center);
            d.draw_text(&rt, "Native Rust  •  Dusk Ambient Glass  •  Discord Online", RectF::new(cx - 240.0, dip_h - 42.0, 480.0, 20.0), &d.font_small, p.text_faint, TextAlign::Center);
        }

        if unsafe { rt.EndDraw(None, None) }.is_err() {
            self.rt = None;
        }
    }
}

unsafe extern "system" fn main_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCACTIVATE => if IsIconic(hwnd).as_bool() { DefWindowProcW(hwnd, msg, wparam, lparam) } else { LRESULT(1) },
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                if IsZoomed(hwnd).as_bool() {
                    let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                    let pad = GetSystemMetrics(SM_CXFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                    params.rgrc[0].left += pad;
                    params.rgrc[0].top += pad;
                    params.rgrc[0].right -= pad;
                    params.rgrc[0].bottom -= pad;
                }
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let scale = window_dpi_scale(hwnd);
            mmi.ptMinTrackSize.x = (640.0 * scale).round() as i32;
            mmi.ptMinTrackSize.y = (420.0 * scale).round() as i32;
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let (pw, ph) = client_size_px(hwnd);
            let scale = window_dpi_scale(hwnd);
            let border = (6.0 * scale).round() as i32;

            let is_fs = APP.with(|a| a.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.is_fullscreen)).unwrap_or(false));
            if !IsZoomed(hwnd).as_bool() && !is_fs {
                let left = pt.x < border;
                let right = pt.x >= pw - border;
                let top = pt.y < border;
                let bottom = pt.y >= ph - border;
                if top && left { return LRESULT(HTTOPLEFT as isize); }
                if top && right { return LRESULT(HTTOPRIGHT as isize); }
                if bottom && left { return LRESULT(HTBOTTOMLEFT as isize); }
                if bottom && right { return LRESULT(HTBOTTOMRIGHT as isize); }
                if left { return LRESULT(HTLEFT as isize); }
                if right { return LRESULT(HTRIGHT as isize); }
                if top { return LRESULT(HTTOP as isize); }
                if bottom { return LRESULT(HTBOTTOM as isize); }
            }

            let dx = pt.x as f32 / scale;
            let dy = pt.y as f32 / scale;
            if !is_fs && dy < TITLEBAR_HEIGHT {
                let on_hit = APP.with(|a| {
                    a.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.hits.iter().any(|(r, _)| r.contains(dx, dy)))).unwrap_or(false)
                });
                return LRESULT(if on_hit { HTCLIENT } else { HTCAPTION } as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP.with(|a| { if let Ok(mut g) = a.try_borrow_mut() { if let Some(s) = g.as_mut() { s.paint(); } } });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let (pw, ph) = client_size_px(hwnd);
            let minimized = IsIconic(hwnd).as_bool();
            APP.with(|a| {
                if let Ok(mut g) = a.try_borrow_mut() {
                    if let Some(s) = g.as_mut() {
                        if minimized {
                            if s.cfg.auto_trim_ram {
                                s.ram_mb = s.engine.trim_memory();
                            }
                        } else {
                            if let Some(rt) = &s.rt {
                                let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width: pw as u32, height: ph as u32 });
                            }
                            s.layout_webview();
                            s.invalidate();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let scale = window_dpi_scale(hwnd);
            APP.with(|a| {
                if let Ok(mut g) = a.try_borrow_mut() {
                    if let Some(s) = g.as_mut() {
                        if let Some(rt) = &s.rt { rt.SetDpi(96.0 * scale, 96.0 * scale); }
                        s.layout_webview();
                        s.invalidate();
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let scale = window_dpi_scale(hwnd);
            let dx = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            APP.with(|a| {
                if let Ok(mut g) = a.try_borrow_mut() {
                    if let Some(s) = g.as_mut() {
                        if !s.tracking_mouse {
                            let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                            let _ = TrackMouseEvent(&mut tme);
                            s.tracking_mouse = true;
                        }
                        let next = s.hits.iter().find(|(r, _)| r.contains(dx, dy)).map(|(_, h)| *h);
                        if next != s.hover { s.hover = next; s.invalidate(); }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            APP.with(|a| {
                if let Ok(mut g) = a.try_borrow_mut() {
                    if let Some(s) = g.as_mut() {
                        s.tracking_mouse = false;
                        if s.hover.take().is_some() { s.invalidate(); }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let scale = window_dpi_scale(hwnd);
            let dy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            if dy < TITLEBAR_HEIGHT {
                let cmd = if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                let _ = ShowWindow(hwnd, cmd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let dx = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            let hit = APP.with(|a| {
                a.try_borrow().ok().and_then(|g| g.as_ref().and_then(|s| s.hits.iter().find(|(r, _)| r.contains(dx, dy)).map(|(_, h)| *h)))
            });
            if let Some(h) = hit {
                match h {
                    TitleHit::Minimize => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
                    TitleHit::Maximize => {
                        let cmd = if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                        let _ = ShowWindow(hwnd, cmd);
                    }
                    TitleHit::Close => {
                        let hide = APP.with(|a| {
                            if let Ok(mut g) = a.try_borrow_mut() {
                                if let Some(s) = g.as_mut() {
                                    s.persist_bounds();
                                    if s.cfg.close_to_tray { return true; }
                                    s.quitting = true;
                                    s.tray.remove();
                                }
                            }
                            false
                        });
                        if hide { let _ = ShowWindow(hwnd, SW_HIDE); } else { let _ = DestroyWindow(hwnd); }
                    }
                    TitleHit::Home => APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_shortcut(ShortcutAction::GoHome); } }),
                    TitleHit::Reload => APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_shortcut(ShortcutAction::Reload); } }),
                    TitleHit::Pin => APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_modal_action(ModalAction::ToggleAlwaysOnTop); } }),
                    TitleHit::ThemeCycle => APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.cycle_theme(); } }),
                    TitleHit::PttPill => APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_modal_action(ModalAction::TogglePtt); } }),
                    TitleHit::Settings => APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_shortcut(ShortcutAction::OpenSettings); } }),
                    TitleHit::RamPill => APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_shortcut(ShortcutAction::OpenTasks); } }),
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
            if let Some(act) = map_shortcut(wparam.0 as u16, ctrl, shift, alt) {
                APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_shortcut(act); } });
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_HOTKEY => {
            APP.with(|a| {
                if let Some(s) = a.borrow().as_ref() {
                    if let Some(core) = &s.core {
                        match wparam.0 as i32 {
                            HOTKEY_MUTE => trigger_discord_shortcut(core, "M", "KeyM", 77),
                            HOTKEY_DEAFEN => trigger_discord_shortcut(core, "D", "KeyD", 68),
                            _ => {}
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_TIMER => {
            APP.with(|a| {
                if let Ok(mut g) = a.try_borrow_mut() {
                    if let Some(s) = g.as_mut() {
                        if wparam.0 == TIMER_ANIM {
                            if s.splash_active || s.loading || s.toast_text.is_some() {
                                if let Some((_, t)) = &s.toast_text {
                                    if t.elapsed().as_secs_f32() >= 2.6 { s.toast_text = None; }
                                }
                                s.invalidate();
                            }
                        } else if wparam.0 == TIMER_RAM {
                            s.ram_mb = s.engine.total_memory_mb();
                            s.invalidate();
                        } else if wparam.0 == TIMER_PTT {
                            s.poll_ptt();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_ENGINE_EVENT => {
            let events = drain_events();
            APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { for e in events { s.handle_engine_event(e); } } });
            LRESULT(0)
        }
        WM_MODAL_ACTION => {
            let actions = drain_modal_actions();
            APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { for act in actions { s.handle_modal_action(act); } } });
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let mouse_msg = (lparam.0 & 0xFFFF) as u32;
            match mouse_msg {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    if !IsWindowVisible(hwnd).as_bool() { let _ = ShowWindow(hwnd, SW_SHOW); }
                    if IsIconic(hwnd).as_bool() { let _ = ShowWindow(hwnd, SW_RESTORE); }
                    let _ = SetForegroundWindow(hwnd);
                }
                WM_RBUTTONUP => {
                    let snapshot = APP.with(|a| a.try_borrow().ok().and_then(|g| g.as_ref().map(|s| (s.cfg.clone(), s.unread_count))));
                    if let Some((cfg, unread)) = snapshot {
                        let cmd = show_tray_menu(hwnd, &cfg, unread);
                        if cmd == ID_TRAY_OPEN {
                            if !IsWindowVisible(hwnd).as_bool() { let _ = ShowWindow(hwnd, SW_SHOW); }
                            if IsIconic(hwnd).as_bool() { let _ = ShowWindow(hwnd, SW_RESTORE); }
                            let _ = SetForegroundWindow(hwnd);
                        } else if cmd == ID_TRAY_QUIT {
                            APP.with(|a| {
                                if let Ok(mut g) = a.try_borrow_mut() {
                                    if let Some(s) = g.as_mut() {
                                        s.quitting = true;
                                        s.persist_bounds();
                                        s.tray.remove();
                                    }
                                }
                            });
                            let _ = DestroyWindow(hwnd);
                        } else if cmd != 0 {
                            APP.with(|a| { if let Some(s) = a.borrow_mut().as_mut() { s.handle_tray_cmd(cmd); } });
                        }
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let hide = APP.with(|a| {
                if let Some(s) = a.borrow_mut().as_mut() {
                    s.persist_bounds();
                    if s.cfg.close_to_tray && !s.quitting { return true; }
                    s.tray.remove();
                }
                false
            });
            if hide { let _ = ShowWindow(hwnd, SW_HIDE); } else { let _ = DestroyWindow(hwnd); }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_ANIM);
            let _ = KillTimer(Some(hwnd), TIMER_RAM);
            let _ = KillTimer(Some(hwnd), TIMER_PTT);
            APP.with(|a| {
                if let Some(mut s) = a.borrow_mut().take() {
                    if s.hotkeys_registered {
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_MUTE);
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_DEAFEN);
                    }
                    if let Some(ctrl) = s.controller.take() { let _ = ctrl.Close(); }
                    s.tray.remove();
                }
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run(initial_arg: Option<String>, start_minimized: bool) -> Result<(), String> {
    let cfg = load_config();
    let palette = Palette::for_theme(cfg.theme);
    let d2d = Rc::new(D2dResources::new().map_err(|e| format!("Direct2D init failed: {}", e))?);
    let engine = WebEngine::create(cfg.hardware_acceleration)?;

    let exe_size_mb = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    let official_discord_mb = official_discord_dir().map(|d| dir_size_mb(&d));

    let class_w = to_wide(MAIN_CLASS);
    let title_w = to_wide("DuskCord — Discord");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(main_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(class_w.as_ptr()),
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };

    let work = unsafe {
        let mut rc = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        let _ = windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            windows::Win32::UI::WindowsAndMessaging::SPI_GETWORKAREA,
            0,
            Some(&mut rc as *mut _ as *mut _),
            Default::default(),
        );
        rc
    };
    let w = cfg.win_w.clamp(640, (work.right - work.left).max(640));
    let h = cfg.win_h.clamp(420, (work.bottom - work.top).max(420));
    let x = cfg.win_x.filter(|&vx| vx > work.left - 100 && vx < work.right - 100).unwrap_or_else(|| work.left + ((work.right - work.left) - w) / 2);
    let y = cfg.win_y.filter(|&vy| vy > work.top - 40 && vy < work.bottom - 100).unwrap_or_else(|| work.top + ((work.bottom - work.top) - h) / 2);

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {}", e))?
    };

    apply_dwm_frame_style(hwnd, true, true);
    apply_embedded_window_icon(hwnd);

    let tray = TrayIcon::new(hwnd);
    let initial_url = initial_arg
        .as_deref()
        .and_then(|a| resolve_launch_url(a, cfg.channel))
        .unwrap_or_else(|| cfg.channel.app_url().to_string());

    let mut state = AppState {
        hwnd,
        cfg: cfg.clone(),
        palette,
        d2d: d2d.clone(),
        rt: None,
        app_icon_bmp: None,
        engine: engine.clone(),
        controller: None,
        core: None,
        tray,
        splash_active: true,
        splash_status: format!("Loading Discord {} with {}...", cfg.channel.label(), cfg.theme.label()),
        loading: true,
        is_fullscreen: false,
        saved_rect: None,
        subtitle: String::new(),
        unread_count: 0,
        unread_dot: false,
        ram_mb: engine.total_memory_mb(),
        exe_size_mb,
        official_discord_mb,
        toast_text: None,
        start_time: Instant::now(),
        hits: Vec::new(),
        hover: None,
        tracking_mouse: false,
        hotkeys_registered: false,
        ptt_talking: false,
        ptt_last_pressed: None,
        quitting: false,
    };
    state.apply_topmost();
    state.sync_hotkeys();
    state.sync_ptt_timer();

    APP.with(|a| *a.borrow_mut() = Some(state));

    unsafe {
        SetTimer(Some(hwnd), TIMER_ANIM, 45, None);
        SetTimer(Some(hwnd), TIMER_RAM, 2500, None);
        if start_minimized {
            let _ = ShowWindow(hwnd, SW_HIDE);
        } else if cfg.maximized {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

    engine.spawn_discord_view(hwnd, d2d, palette, initial_url, cfg.theme, cfg.ambient_glow, cfg.zoom_factor);

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

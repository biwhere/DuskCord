use crate::config::{vk_label, AppConfig, ReleaseChannel, ThemeMode, VoiceGateMode};
use crate::d2d::{D2dResources, Icon, RectF, TextAlign};
use crate::engine::ProcessRow;
use crate::theme::{rgba, Palette};
use crate::win32_util::{
    apply_dwm_frame_style, apply_embedded_window_icon, client_size_px, monitor_work_area, to_wide,
    window_dpi_scale,
};
use std::cell::RefCell;
use std::rc::Rc;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IsWindow, KillTimer, LoadCursorW,
    PostMessageW, RegisterClassExW, SetForegroundWindow, SetTimer, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, HTCAPTION, HTCLIENT, IDC_ARROW, SW_SHOW, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT,
    WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_POPUP, WS_SYSMENU, WS_VISIBLE,
};

pub const WM_MODAL_ACTION: u32 = WM_APP + 310;
const SETTINGS_CLASS: &str = "DuskCordSettingsModal";
const TASKS_CLASS: &str = "DuskCordTasksModal";
const TIMER_REFRESH_TASKS: usize = 401;

#[derive(Debug, Clone)]
pub enum ModalAction {
    SetChannel(ReleaseChannel),
    SetTheme(ThemeMode),
    ToggleAmbientGlow,
    ToggleCloseToTray,
    ToggleStartWithWindows,
    ToggleFlashTaskbar,
    ToggleAlwaysOnTop,
    ToggleGlobalHotkeys,
    ToggleAutoTrimRam,
    TogglePtt,
    CyclePttMode,
    SetPttKey(u32),
    CyclePttDelay,
    TrimRamNow,
    ToggleHardwareAccel,
    OpenDataFolder,
    ClearCache,
    ResetZoom,
    OpenDevTools,
    RequestTasksRefresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsHit {
    Close,
    Channel(ReleaseChannel),
    Theme(ThemeMode),
    ToggleAmbientGlow,
    ToggleCloseToTray,
    ToggleStartWithWindows,
    ToggleFlashTaskbar,
    ToggleAlwaysOnTop,
    ToggleGlobalHotkeys,
    ToggleAutoTrimRam,
    TogglePtt,
    BtnPttMode,
    BtnPttKey,
    BtnPttDelay,
    ToggleHardwareAccel,
    BtnDataFolder,
    BtnClearCache,
    BtnResetZoom,
    BtnDevTools,
}

struct SettingsModalState {
    owner: HWND,
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    cfg: AppConfig,
    chromium_version: String,
    hits: Vec<(RectF, SettingsHit)>,
    hover: Option<SettingsHit>,
    tracking: bool,
    binding_ptt: bool,
    status_note: String,
}

struct TasksModalState {
    owner: HWND,
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    palette: Palette,
    rows: Vec<ProcessRow>,
    exe_size_mb: f64,
    official_discord_mb: Option<f64>,
    chromium_version: String,
    close_rect: RectF,
    trim_rect: RectF,
    hover_close: bool,
    hover_trim: bool,
    tracking: bool,
}

thread_local! {
    static SETTINGS_HWND: RefCell<Option<HWND>> = const { RefCell::new(None) };
    static SETTINGS_STATE: RefCell<Option<SettingsModalState>> = const { RefCell::new(None) };
    static TASKS_HWND: RefCell<Option<HWND>> = const { RefCell::new(None) };
    static TASKS_STATE: RefCell<Option<TasksModalState>> = const { RefCell::new(None) };
    static MODAL_QUEUE: RefCell<Vec<ModalAction>> = const { RefCell::new(Vec::new()) };
    static CLASSES_REG: RefCell<bool> = const { RefCell::new(false) };
}

pub fn drain_modal_actions() -> Vec<ModalAction> {
    MODAL_QUEUE.with(|q| q.borrow_mut().drain(..).collect())
}

fn emit_action(owner: HWND, act: ModalAction) {
    MODAL_QUEUE.with(|q| q.borrow_mut().push(act));
    unsafe { let _ = PostMessageW(Some(owner), WM_MODAL_ACTION, WPARAM(0), LPARAM(0)); }
}

fn ensure_classes() {
    CLASSES_REG.with(|reg| {
        if *reg.borrow() { return; }
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };

        let s_cls = to_wide(SETTINGS_CLASS);
        let wc_s = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinst.into(),
            hCursor: cursor,
            lpszClassName: PCWSTR(s_cls.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc_s) };

        let t_cls = to_wide(TASKS_CLASS);
        let wc_t = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(tasks_wnd_proc),
            hInstance: hinst.into(),
            hCursor: cursor,
            lpszClassName: PCWSTR(t_cls.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc_t) };
        *reg.borrow_mut() = true;
    });
}

pub fn open_settings_modal(
    owner: HWND,
    d2d: Rc<D2dResources>,
    cfg: AppConfig,
    chromium_version: String,
) {
    ensure_classes();
    if let Some(existing) = SETTINGS_HWND.with(|h| *h.borrow()) {
        if unsafe { IsWindow(Some(existing)).as_bool() } {
            update_settings_state(cfg, String::new());
            unsafe { let _ = SetForegroundWindow(existing); }
            return;
        }
    }

    let scale = window_dpi_scale(owner);
    let w = (500.0 * scale).round() as i32;
    let h = (734.0 * scale).round() as i32;
    let work = monitor_work_area(owner);
    let x = work.left + ((work.right - work.left) - w) / 2;
    let y = work.top + ((work.bottom - work.top) - h) / 2;

    let cls = to_wide(SETTINGS_CLASS);
    let title = to_wide("DuskCord Settings");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w,
            h,
            Some(owner),
            None,
            Some(hinst.into()),
            None,
        )
    }) else {
        return;
    };

    apply_dwm_frame_style(hwnd, true, false);
    apply_embedded_window_icon(hwnd);

    SETTINGS_STATE.with(|st| {
        *st.borrow_mut() = Some(SettingsModalState {
            owner,
            d2d,
            rt: None,
            cfg,
            chromium_version,
            hits: Vec::new(),
            hover: None,
            tracking: false,
            binding_ptt: false,
            status_note: String::new(),
        });
    });
    SETTINGS_HWND.with(|h| *h.borrow_mut() = Some(hwnd));

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn update_settings_state(cfg: AppConfig, note: String) {
    let hwnd_opt = SETTINGS_HWND.with(|h| *h.borrow());
    SETTINGS_STATE.with(|st| {
        if let Some(s) = st.borrow_mut().as_mut() {
            s.cfg = cfg;
            if !note.is_empty() {
                s.status_note = note;
            }
        }
    });
    if let Some(hwnd) = hwnd_opt {
        if unsafe { IsWindow(Some(hwnd)).as_bool() } {
            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
        }
    }
}

pub fn open_tasks_modal(
    owner: HWND,
    d2d: Rc<D2dResources>,
    palette: Palette,
    rows: Vec<ProcessRow>,
    exe_size_mb: f64,
    official_discord_mb: Option<f64>,
    chromium_version: String,
) {
    ensure_classes();
    if let Some(existing) = TASKS_HWND.with(|h| *h.borrow()) {
        if unsafe { IsWindow(Some(existing)).as_bool() } {
            update_tasks_data(palette, rows);
            unsafe { let _ = SetForegroundWindow(existing); }
            return;
        }
    }

    let scale = window_dpi_scale(owner);
    let w = (520.0 * scale).round() as i32;
    let h = (448.0 * scale).round() as i32;
    let work = monitor_work_area(owner);
    let x = work.left + ((work.right - work.left) - w) / 2;
    let y = work.top + ((work.bottom - work.top) - h) / 2;

    let cls = to_wide(TASKS_CLASS);
    let title = to_wide("DuskCord Performance");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w,
            h,
            Some(owner),
            None,
            Some(hinst.into()),
            None,
        )
    }) else {
        return;
    };

    apply_dwm_frame_style(hwnd, true, false);
    apply_embedded_window_icon(hwnd);

    TASKS_STATE.with(|st| {
        *st.borrow_mut() = Some(TasksModalState {
            owner,
            d2d,
            rt: None,
            palette,
            rows,
            exe_size_mb,
            official_discord_mb,
            chromium_version,
            close_rect: RectF::default(),
            trim_rect: RectF::default(),
            hover_close: false,
            hover_trim: false,
            tracking: false,
        });
    });
    TASKS_HWND.with(|h| *h.borrow_mut() = Some(hwnd));

    unsafe {
        SetTimer(Some(hwnd), TIMER_REFRESH_TASKS, 1000, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn update_tasks_data(palette: Palette, rows: Vec<ProcessRow>) {
    let hwnd_opt = TASKS_HWND.with(|h| *h.borrow());
    TASKS_STATE.with(|st| {
        if let Some(s) = st.borrow_mut().as_mut() {
            s.palette = palette;
            s.rows = rows;
        }
    });
    if let Some(hwnd) = hwnd_opt {
        if unsafe { IsWindow(Some(hwnd)).as_bool() } {
            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
        }
    }
}

fn draw_toggle(d: &D2dResources, rt: &ID2D1RenderTarget, rc: RectF, on: bool, p: Palette) {
    let bg = if on { p.accent } else { rgba(0xFFFFFF, 0.14) };
    d.fill_round_rect(rt, rc, rc.h * 0.5, bg);
    let knob_r = rc.h * 0.5 - 3.0;
    let kx = if on { rc.right() - rc.h * 0.5 } else { rc.x + rc.h * 0.5 };
    d.fill_circle(rt, kx, rc.cy(), knob_r, p.text);
}

fn paint_settings(hwnd: HWND, st: &mut SettingsModalState) {
    let (pw, ph) = client_size_px(hwnd);
    let scale = window_dpi_scale(hwnd);
    let dip_w = pw as f32 / scale;
    let dip_h = ph as f32 / scale;

    if st.rt.is_none() {
        st.rt = st.d2d.create_hwnd_target(hwnd, pw as u32, ph as u32, scale).ok();
    }
    let Some(rt_hwnd) = st.rt.clone() else { return };
    let Ok(rt) = rt_hwnd.cast::<ID2D1RenderTarget>() else { return };

    let p = Palette::for_theme(st.cfg.theme);
    let d = &st.d2d;
    st.hits.clear();

    unsafe {
        rt.BeginDraw();
        rt.Clear(Some(&p.surface));
    }

    // Soft Aeri ambient glow across the modal surface
    let full = RectF::new(0.0, 0.0, dip_w, dip_h);
    if st.cfg.ambient_glow {
        d.fill_radial_glow(&rt, full, dip_w * 0.15, 24.0, dip_w * 0.65, dip_h * 0.55, p.glow_left);
        d.fill_radial_glow(&rt, full, dip_w * 0.95, dip_h * 0.45, dip_w * 0.65, dip_h * 0.72, p.glow_right);
    }

    d.fill_rect(&rt, RectF::new(0.0, 50.0, dip_w, 1.0), p.border);
    d.stroke_round_rect(&rt, RectF::new(0.5, 0.5, dip_w - 1.0, dip_h - 1.0), 10.0, 1.0, p.border);

    d.draw_icon(&rt, Icon::Spark, 28.0, 25.0, 16.0, p.accent);
    d.draw_text(
        &rt,
        "DuskCord Settings",
        RectF::new(46.0, 0.0, 260.0, 50.0),
        &d.font_title,
        p.text,
        TextAlign::Left,
    );

    let close_rc = RectF::new(dip_w - 42.0, 7.0, 36.0, 36.0);
    if st.hover == Some(SettingsHit::Close) {
        d.fill_round_rect(&rt, close_rc, 8.0, p.red);
    }
    d.draw_icon(
        &rt,
        Icon::Close,
        close_rc.cx(),
        close_rc.cy(),
        14.0,
        if st.hover == Some(SettingsHit::Close) { p.text } else { p.text_muted },
    );
    st.hits.push((close_rc, SettingsHit::Close));

    let pad = 22.0;
    let inner_w = dip_w - pad * 2.0;
    let mut y = 66.0;

    // Aeri Theme selector (4 glass pills)
    d.draw_text(&rt, "DUSK THEME", RectF::new(pad, y, inner_w, 18.0), &d.font_small, p.text_faint, TextAlign::Left);
    y += 22.0;
    let t_gap = 8.0;
    let t_w = (inner_w - t_gap * 3.0) / 4.0;
    for (i, (th, label, swatch)) in [
        (ThemeMode::Ember, "Ember", 0xE85F3Cu32),
        (ThemeMode::Midnight, "Midnight", 0x6C82FF),
        (ThemeMode::Rose, "Rose", 0xE85E8A),
        (ThemeMode::Classic, "Classic", 0x5865F2),
    ]
    .into_iter()
    .enumerate()
    {
        let rc = RectF::new(pad + (t_w + t_gap) * i as f32, y, t_w, 34.0);
        let hit = SettingsHit::Theme(th);
        let active = st.cfg.theme == th;
        let bg = if active { rgba(swatch, 0.28) } else if st.hover == Some(hit) { p.active } else { p.pill_bg };
        d.fill_round_rect(&rt, rc, 10.0, bg);
        d.stroke_round_rect(&rt, rc, 10.0, 1.0, if active { rgba(swatch, 0.78) } else { p.border });
        d.fill_circle(&rt, rc.x + 14.0, rc.cy(), 4.5, rgba(swatch, 1.0));
        d.draw_text(
            &rt,
            label,
            RectF::new(rc.x + 22.0, rc.y, rc.w - 26.0, rc.h),
            &d.font_small,
            if active { p.text } else { p.text_muted },
            TextAlign::Center,
        );
        st.hits.push((rc, hit));
    }

    y += 50.0;
    // Release Channel
    d.draw_text(&rt, "DISCORD CHANNEL", RectF::new(pad, y, inner_w, 18.0), &d.font_small, p.text_faint, TextAlign::Left);
    y += 22.0;
    let seg_gap = 8.0;
    let seg_w = (inner_w - seg_gap * 2.0) / 3.0;
    for (i, ch) in [ReleaseChannel::Stable, ReleaseChannel::Ptb, ReleaseChannel::Canary].into_iter().enumerate() {
        let rc = RectF::new(pad + (seg_w + seg_gap) * i as f32, y, seg_w, 32.0);
        let hit = SettingsHit::Channel(ch);
        let active = st.cfg.channel == ch;
        let bg = if active { p.accent } else if st.hover == Some(hit) { p.active } else { p.pill_bg };
        d.fill_round_rect(&rt, rc, 10.0, bg);
        if !active { d.stroke_round_rect(&rt, rc, 10.0, 1.0, p.border); }
        d.draw_text(&rt, ch.label(), rc, &d.font_ui_med, if active { p.text } else { p.text_muted }, TextAlign::Center);
        st.hits.push((rc, hit));
    }

    y += 48.0;
    d.fill_rect(&rt, RectF::new(pad, y, inner_w, 1.0), p.border);
    y += 10.0;

    let toggles = [
        ("Ambient dusk radial glow", st.cfg.ambient_glow, SettingsHit::ToggleAmbientGlow),
        ("Minimize to tray on close", st.cfg.close_to_tray, SettingsHit::ToggleCloseToTray),
        ("Start automatically with Windows", st.cfg.start_with_windows, SettingsHit::ToggleStartWithWindows),
        ("Flash taskbar on unread mention", st.cfg.flash_taskbar_on_mention, SettingsHit::ToggleFlashTaskbar),
        ("Keep window Always on Top", st.cfg.always_on_top, SettingsHit::ToggleAlwaysOnTop),
        ("Global hotkeys (Ctrl+Shift+M / D)", st.cfg.global_voice_hotkeys, SettingsHit::ToggleGlobalHotkeys),
        ("Auto-trim RAM when minimized", st.cfg.auto_trim_ram, SettingsHit::ToggleAutoTrimRam),
        ("Hardware acceleration (restart)", st.cfg.hardware_acceleration, SettingsHit::ToggleHardwareAccel),
    ];
    for (label, on, hit) in toggles {
        let row_rc = RectF::new(pad - 6.0, y, inner_w + 12.0, 34.0);
        if st.hover == Some(hit) {
            d.fill_round_rect(&rt, row_rc, 8.0, p.hover);
        }
        d.draw_text(&rt, label, RectF::new(pad + 2.0, y, inner_w - 54.0, 34.0), &d.font_ui_med, p.text, TextAlign::Left);
        let sw = RectF::new(dip_w - pad - 42.0, y + 6.0, 42.0, 22.0);
        draw_toggle(d, &rt, sw, on, p);
        st.hits.push((row_rc, hit));
        y += 35.0;
    }

    y += 6.0;
    d.fill_rect(&rt, RectF::new(pad, y, inner_w, 1.0), p.border);
    y += 10.0;

    // Native Global Voice Gate (works in background games, silent mic gate)
    d.draw_text(&rt, "VOICE GATE (GLOBAL • NO BEEP)", RectF::new(pad, y, inner_w, 18.0), &d.font_small, p.accent, TextAlign::Left);
    y += 20.0;
    let ptt_row = RectF::new(pad - 6.0, y, inner_w + 12.0, 34.0);
    if st.hover == Some(SettingsHit::TogglePtt) {
        d.fill_round_rect(&rt, ptt_row, 8.0, p.hover);
    }
    d.draw_text(&rt, &format!("Enable native {}", st.cfg.ptt_mode.label()), RectF::new(pad + 2.0, y, inner_w - 54.0, 34.0), &d.font_ui_med, p.text, TextAlign::Left);
    draw_toggle(d, &rt, RectF::new(dip_w - pad - 42.0, y + 6.0, 42.0, 22.0), st.cfg.ptt_enabled, p);
    st.hits.push((ptt_row, SettingsHit::TogglePtt));
    y += 38.0;

    let third_gap = 8.0;
    let third_w = (inner_w - third_gap * 2.0) / 3.0;
    let mode_rc = RectF::new(pad, y, third_w, 32.0);
    let mode_bg = if st.hover == Some(SettingsHit::BtnPttMode) { p.active } else { p.pill_bg };
    d.fill_round_rect(&rt, mode_rc, 10.0, mode_bg);
    d.stroke_round_rect(&rt, mode_rc, 10.0, 1.0, p.border);
    let mode_lbl = match st.cfg.ptt_mode {
        VoiceGateMode::Ptt => "Mode: PTT",
        VoiceGateMode::Ptm => "Mode: PTM",
    };
    d.draw_text(&rt, mode_lbl, mode_rc, &d.font_small, p.text, TextAlign::Center);
    st.hits.push((mode_rc, SettingsHit::BtnPttMode));

    let key_rc = RectF::new(pad + third_w + third_gap, y, third_w, 32.0);
    let key_bg = if st.binding_ptt {
        rgba(0xE85F3C, 0.28)
    } else if st.hover == Some(SettingsHit::BtnPttKey) {
        p.active
    } else {
        p.pill_bg
    };
    d.fill_round_rect(&rt, key_rc, 10.0, key_bg);
    d.stroke_round_rect(&rt, key_rc, 10.0, 1.0, if st.binding_ptt { p.accent } else { p.border });
    let key_txt = if st.binding_ptt {
        "Press key...".to_string()
    } else {
        format!("Key: {}", vk_label(st.cfg.ptt_vk))
    };
    d.draw_text(&rt, &key_txt, key_rc, &d.font_small, p.text, TextAlign::Center);
    st.hits.push((key_rc, SettingsHit::BtnPttKey));

    let delay_rc = RectF::new(pad + (third_w + third_gap) * 2.0, y, third_w, 32.0);
    let delay_bg = if st.hover == Some(SettingsHit::BtnPttDelay) { p.active } else { p.pill_bg };
    d.fill_round_rect(&rt, delay_rc, 10.0, delay_bg);
    d.stroke_round_rect(&rt, delay_rc, 10.0, 1.0, p.border);
    d.draw_text(&rt, &format!("Delay: {} ms", st.cfg.ptt_release_ms), delay_rc, &d.font_small, p.text, TextAlign::Center);
    st.hits.push((delay_rc, SettingsHit::BtnPttDelay));
    y += 42.0;

    d.fill_rect(&rt, RectF::new(pad, y, inner_w, 1.0), p.border);
    y += 12.0;

    let btn_gap = 8.0;
    let btn_w = (inner_w - btn_gap * 3.0) / 4.0;
    for (i, (label, hit)) in [
        ("Data Folder", SettingsHit::BtnDataFolder),
        ("Clear Cache", SettingsHit::BtnClearCache),
        ("Reset Zoom", SettingsHit::BtnResetZoom),
        ("DevTools", SettingsHit::BtnDevTools),
    ]
    .into_iter()
    .enumerate()
    {
        let rc = RectF::new(pad + (btn_w + btn_gap) * i as f32, y, btn_w, 32.0);
        let bg = if st.hover == Some(hit) { p.active } else { p.pill_bg };
        d.fill_round_rect(&rt, rc, 10.0, bg);
        d.stroke_round_rect(&rt, rc, 10.0, 1.0, p.border);
        d.draw_text(&rt, label, rc, &d.font_small, p.text, TextAlign::Center);
        st.hits.push((rc, hit));
    }

    let footer = if st.status_note.is_empty() {
        format!("DuskCord v1.0.0  •  WebView2 {}  •  Zoom {:.0}%", st.chromium_version, st.cfg.zoom_factor * 100.0)
    } else {
        st.status_note.clone()
    };
    let footer_color = if st.status_note.is_empty() { p.text_faint } else { p.green };
    d.draw_text(&rt, &footer, RectF::new(pad, dip_h - 32.0, inner_w, 22.0), &d.font_small, footer_color, TextAlign::Center);

    if unsafe { rt.EndDraw(None, None) }.is_err() {
        st.rt = None;
    }
}

fn paint_tasks(hwnd: HWND, st: &mut TasksModalState) {
    let (pw, ph) = client_size_px(hwnd);
    let scale = window_dpi_scale(hwnd);
    let dip_w = pw as f32 / scale;
    let dip_h = ph as f32 / scale;

    if st.rt.is_none() {
        st.rt = st.d2d.create_hwnd_target(hwnd, pw as u32, ph as u32, scale).ok();
    }
    let Some(rt_hwnd) = st.rt.clone() else { return };
    let Ok(rt) = rt_hwnd.cast::<ID2D1RenderTarget>() else { return };

    let p = st.palette;
    let d = &st.d2d;

    unsafe {
        rt.BeginDraw();
        rt.Clear(Some(&p.surface));
    }

    let full = RectF::new(0.0, 0.0, dip_w, dip_h);
    d.fill_radial_glow(&rt, full, dip_w * 0.14, 24.0, dip_w * 0.65, dip_h * 0.5, p.glow_left);
    d.fill_radial_glow(&rt, full, dip_w * 0.94, dip_h * 0.5, dip_w * 0.65, dip_h * 0.72, p.glow_right);
    d.fill_rect(&rt, RectF::new(0.0, 48.0, dip_w, 1.0), p.border);
    d.stroke_round_rect(&rt, RectF::new(0.5, 0.5, dip_w - 1.0, dip_h - 1.0), 10.0, 1.0, p.border);

    d.draw_icon(&rt, Icon::Cpu, 26.0, 24.0, 18.0, p.accent);
    d.draw_text(&rt, "DuskCord Performance", RectF::new(44.0, 0.0, 320.0, 48.0), &d.font_title, p.text, TextAlign::Left);

    st.close_rect = RectF::new(dip_w - 42.0, 6.0, 36.0, 36.0);
    if st.hover_close {
        d.fill_round_rect(&rt, st.close_rect, 8.0, p.red);
    }
    d.draw_icon(&rt, Icon::Close, st.close_rect.cx(), st.close_rect.cy(), 14.0, if st.hover_close { p.text } else { p.text_muted });

    st.trim_rect = RectF::new(dip_w - 134.0, 10.0, 84.0, 28.0);
    d.fill_round_rect(&rt, st.trim_rect, 8.0, if st.hover_trim { p.active } else { p.pill_bg });
    d.stroke_round_rect(&rt, st.trim_rect, 8.0, 1.0, p.border);
    d.draw_text(&rt, "Trim RAM", st.trim_rect, &d.font_small, p.text, TextAlign::Center);

    let pad = 20.0;
    let inner_w = dip_w - pad * 2.0;
    let total_kb: u64 = st.rows.iter().map(|r| r.memory_kb).sum();
    let total_mb = total_kb as f64 / 1024.0;

    let gap = 10.0;
    let card_w = (inner_w - gap * 2.0) / 3.0;
    let cy = 64.0;
    let ch = 66.0;

    for (i, (label, val, accent)) in [
        ("TOTAL RAM", format!("{:.1} MB", total_mb), p.green),
        ("PROCESSES", format!("{}", st.rows.len()), p.accent),
        ("DUSKCORD BIN", format!("{:.2} MB", st.exe_size_mb), p.amber),
    ]
    .into_iter()
    .enumerate()
    {
        let rc = RectF::new(pad + (card_w + gap) * i as f32, cy, card_w, ch);
        d.fill_round_rect(&rt, rc, 10.0, p.pill_bg);
        d.stroke_round_rect(&rt, rc, 10.0, 1.0, p.border);
        d.draw_text(&rt, label, RectF::new(rc.x + 12.0, rc.y + 10.0, rc.w - 24.0, 16.0), &d.font_small, p.text_faint, TextAlign::Left);
        d.draw_text(&rt, &val, RectF::new(rc.x + 12.0, rc.y + 28.0, rc.w - 24.0, 28.0), &d.font_title, accent, TextAlign::Left);
    }

    let mut y = cy + ch + 14.0;
    if let Some(off_mb) = st.official_discord_mb {
        let saved_pct = if off_mb > 0.0 { ((off_mb - st.exe_size_mb) / off_mb * 100.0).max(0.0) } else { 0.0 };
        let brc = RectF::new(pad, y, inner_w, 30.0);
        d.fill_round_rect(&rt, brc, 8.0, p.pill_bg);
        let msg = format!("AppData\\Local\\Discord: {:.0} MB  vs  DuskCord: {:.2} MB ({:.1}% smaller)", off_mb, st.exe_size_mb, saved_pct);
        d.draw_text(&rt, &msg, brc, &d.font_small, p.text_muted, TextAlign::Center);
        y += 42.0;
    }

    d.draw_text(&rt, "PROCESS", RectF::new(pad + 8.0, y, 220.0, 20.0), &d.font_small, p.text_faint, TextAlign::Left);
    d.draw_text(&rt, "PID", RectF::new(pad + 230.0, y, 60.0, 20.0), &d.font_small, p.text_faint, TextAlign::Right);
    d.draw_text(&rt, "WORKING SET", RectF::new(dip_w - pad - 110.0, y, 102.0, 20.0), &d.font_small, p.text_faint, TextAlign::Right);
    y += 22.0;
    d.fill_rect(&rt, RectF::new(pad, y, inner_w, 1.0), p.border);
    y += 6.0;

    let max_kb = st.rows.iter().map(|r| r.memory_kb).max().unwrap_or(1).max(1);
    for row in st.rows.iter().take(7) {
        let rc = RectF::new(pad, y, inner_w, 28.0);
        let frac = (row.memory_kb as f32 / max_kb as f32).clamp(0.02, 1.0);
        let bar_rc = RectF::new(rc.x, rc.y + 3.0, rc.w * frac, rc.h - 6.0);
        d.fill_round_rect(&rt, bar_rc, 5.0, crate::theme::D2D1_ACCENT_SOFT(p.accent));
        d.draw_text(&rt, &row.kind, RectF::new(rc.x + 8.0, rc.y, 220.0, rc.h), &d.font_ui_med, p.text, TextAlign::Left);
        d.draw_text(&rt, &format!("{}", row.pid), RectF::new(rc.x + 230.0, rc.y, 60.0, rc.h), &d.font_mono, p.text_muted, TextAlign::Right);
        d.draw_text(&rt, &format!("{:.1} MB", row.memory_kb as f64 / 1024.0), RectF::new(dip_w - pad - 110.0, rc.y, 102.0, rc.h), &d.font_mono, p.text, TextAlign::Right);
        y += 30.0;
    }

    d.draw_text(&rt, &format!("Live refresh (1s)  •  Chromium WebView2 {}", st.chromium_version), RectF::new(pad, dip_h - 30.0, inner_w, 22.0), &d.font_small, p.text_faint, TextAlign::Center);

    if unsafe { rt.EndDraw(None, None) }.is_err() {
        st.rt = None;
    }
}

unsafe extern "system" fn settings_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let scale = window_dpi_scale(hwnd);
            let dx = pt.x as f32 / scale;
            let dy = pt.y as f32 / scale;
            if dy < 50.0 {
                let on_close = SETTINGS_STATE.with(|s| {
                    s.borrow().as_ref().map_or(false, |st| st.hits.iter().any(|(r, h)| *h == SettingsHit::Close && r.contains(dx, dy)))
                });
                return LRESULT(if on_close { HTCLIENT } else { HTCAPTION } as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            SETTINGS_STATE.with(|s| { if let Some(st) = s.borrow_mut().as_mut() { paint_settings(hwnd, st); } });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE | WM_DPICHANGED => {
            SETTINGS_STATE.with(|s| { if let Some(st) = s.borrow_mut().as_mut() { st.rt = None; } });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let scale = window_dpi_scale(hwnd);
            let dx = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            SETTINGS_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    if !st.tracking {
                        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut tme);
                        st.tracking = true;
                    }
                    let next = st.hits.iter().find(|(r, _)| r.contains(dx, dy)).map(|(_, h)| *h);
                    if next != st.hover { st.hover = next; let _ = InvalidateRect(Some(hwnd), None, false); }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            SETTINGS_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.tracking = false;
                    if st.hover.take().is_some() { let _ = InvalidateRect(Some(hwnd), None, false); }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let dx = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            let clicked = SETTINGS_STATE.with(|s| {
                s.borrow().as_ref().and_then(|st| {
                    let hit = st.hits.iter().find(|(r, _)| r.contains(dx, dy)).map(|(_, h)| *h)?;
                    Some((st.owner, hit))
                })
            });
            if let Some((owner, hit)) = clicked {
                match hit {
                    SettingsHit::Close => { let _ = DestroyWindow(hwnd); }
                    SettingsHit::Channel(c) => emit_action(owner, ModalAction::SetChannel(c)),
                    SettingsHit::Theme(t) => emit_action(owner, ModalAction::SetTheme(t)),
                    SettingsHit::ToggleAmbientGlow => emit_action(owner, ModalAction::ToggleAmbientGlow),
                    SettingsHit::ToggleCloseToTray => emit_action(owner, ModalAction::ToggleCloseToTray),
                    SettingsHit::ToggleStartWithWindows => emit_action(owner, ModalAction::ToggleStartWithWindows),
                    SettingsHit::ToggleFlashTaskbar => emit_action(owner, ModalAction::ToggleFlashTaskbar),
                    SettingsHit::ToggleAlwaysOnTop => emit_action(owner, ModalAction::ToggleAlwaysOnTop),
                    SettingsHit::ToggleGlobalHotkeys => emit_action(owner, ModalAction::ToggleGlobalHotkeys),
                    SettingsHit::ToggleAutoTrimRam => emit_action(owner, ModalAction::ToggleAutoTrimRam),
                    SettingsHit::TogglePtt => emit_action(owner, ModalAction::TogglePtt),
                    SettingsHit::BtnPttMode => emit_action(owner, ModalAction::CyclePttMode),
                    SettingsHit::BtnPttKey => {
                        SETTINGS_STATE.with(|s| {
                            if let Some(st) = s.borrow_mut().as_mut() {
                                st.binding_ptt = !st.binding_ptt;
                                st.status_note = if st.binding_ptt {
                                    "Press any key, Mouse 4/5, or Esc to cancel".into()
                                } else {
                                    String::new()
                                };
                            }
                        });
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    SettingsHit::BtnPttDelay => emit_action(owner, ModalAction::CyclePttDelay),
                    SettingsHit::ToggleHardwareAccel => emit_action(owner, ModalAction::ToggleHardwareAccel),
                    SettingsHit::BtnDataFolder => emit_action(owner, ModalAction::OpenDataFolder),
                    SettingsHit::BtnClearCache => emit_action(owner, ModalAction::ClearCache),
                    SettingsHit::BtnResetZoom => emit_action(owner, ModalAction::ResetZoom),
                    SettingsHit::BtnDevTools => emit_action(owner, ModalAction::OpenDevTools),
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN | 0x0104 => { // WM_KEYDOWN | WM_SYSKEYDOWN
            let vk = wparam.0 as u32;
            let bound_owner = SETTINGS_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    if st.binding_ptt {
                        st.binding_ptt = false;
                        if vk == 0x1B {
                            st.status_note = "Key binding cancelled".into();
                            return Some((st.owner, None));
                        }
                        st.cfg.ptt_vk = vk;
                        st.status_note = format!("PTT key set to {}", vk_label(vk));
                        return Some((st.owner, Some(vk)));
                    }
                }
                None
            });
            if let Some((owner, vk_opt)) = bound_owner {
                if let Some(new_vk) = vk_opt {
                    emit_action(owner, ModalAction::SetPttKey(new_vk));
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if vk == 0x1B { let _ = DestroyWindow(hwnd); }
            LRESULT(0)
        }
        0x0207 => { // WM_MBUTTONDOWN
            let bound = SETTINGS_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    if st.binding_ptt {
                        st.binding_ptt = false;
                        st.cfg.ptt_vk = 0x04;
                        st.status_note = "PTT key set to M3".into();
                        return Some(st.owner);
                    }
                }
                None
            });
            if let Some(owner) = bound {
                emit_action(owner, ModalAction::SetPttKey(0x04));
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            LRESULT(0)
        }
        0x020B => { // WM_XBUTTONDOWN (Mouse 4 / Mouse 5)
            let xbtn = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let vk = if xbtn == 1 { 0x05 } else { 0x06 };
            let bound = SETTINGS_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    if st.binding_ptt {
                        st.binding_ptt = false;
                        st.cfg.ptt_vk = vk;
                        st.status_note = format!("PTT key set to {}", vk_label(vk));
                        return Some(st.owner);
                    }
                }
                None
            });
            if let Some(owner) = bound {
                emit_action(owner, ModalAction::SetPttKey(vk));
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(1);
            }
            LRESULT(0)
        }
        WM_CLOSE => { let _ = DestroyWindow(hwnd); LRESULT(0) }
        WM_DESTROY => {
            SETTINGS_HWND.with(|h| *h.borrow_mut() = None);
            SETTINGS_STATE.with(|s| *s.borrow_mut() = None);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn tasks_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let scale = window_dpi_scale(hwnd);
            let dx = pt.x as f32 / scale;
            let dy = pt.y as f32 / scale;
            if dy < 48.0 {
                let on_btn = TASKS_STATE.with(|s| {
                    s.borrow().as_ref().map_or(false, |st| {
                        st.close_rect.contains(dx, dy) || st.trim_rect.contains(dx, dy)
                    })
                });
                return LRESULT(if on_btn { HTCLIENT } else { HTCAPTION } as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            TASKS_STATE.with(|s| { if let Some(st) = s.borrow_mut().as_mut() { paint_tasks(hwnd, st); } });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_REFRESH_TASKS {
                let owner = TASKS_STATE.with(|s| s.borrow().as_ref().map(|st| st.owner));
                if let Some(o) = owner { emit_action(o, ModalAction::RequestTasksRefresh); }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let scale = window_dpi_scale(hwnd);
            let dx = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            TASKS_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    if !st.tracking {
                        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut tme);
                        st.tracking = true;
                    }
                    let over_close = st.close_rect.contains(dx, dy);
                    let over_trim = st.trim_rect.contains(dx, dy);
                    if over_close != st.hover_close || over_trim != st.hover_trim {
                        st.hover_close = over_close;
                        st.hover_trim = over_trim;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TASKS_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.tracking = false;
                    if st.hover_close || st.hover_trim {
                        st.hover_close = false;
                        st.hover_trim = false;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let dx = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            let action = TASKS_STATE.with(|s| {
                s.borrow().as_ref().and_then(|st| {
                    if st.close_rect.contains(dx, dy) {
                        Some((st.owner, 1u8))
                    } else if st.trim_rect.contains(dx, dy) {
                        Some((st.owner, 2u8))
                    } else {
                        None
                    }
                })
            });
            match action {
                Some((_, 1)) => { let _ = DestroyWindow(hwnd); }
                Some((owner, 2)) => { emit_action(owner, ModalAction::TrimRamNow); }
                _ => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN => { if wparam.0 == 0x1B { let _ = DestroyWindow(hwnd); } LRESULT(0) }
        WM_CLOSE => { let _ = DestroyWindow(hwnd); LRESULT(0) }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_REFRESH_TASKS);
            TASKS_HWND.with(|h| *h.borrow_mut() = None);
            TASKS_STATE.with(|s| *s.borrow_mut() = None);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

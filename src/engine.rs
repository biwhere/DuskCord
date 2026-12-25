use crate::config::{webview_data_dir, ThemeMode};
use crate::d2d::D2dResources;
use crate::popup_browser::spawn_oauth_popup;
use crate::theme::{build_discord_css, Palette};
use crate::win32_util::{
    open_external, process_memory_kb, take_pwstr, to_wide, trim_process_memory,
};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Controller2, ICoreWebView2Environment, ICoreWebView2Environment8,
    ICoreWebView2EnvironmentOptions, ICoreWebView2Profile2, ICoreWebView2Settings6,
    ICoreWebView2_13, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, COREWEBVIEW2_COLOR,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    COREWEBVIEW2_PERMISSION_KIND_CAMERA, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
    COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
    COREWEBVIEW2_PROCESS_KIND_BROWSER, COREWEBVIEW2_PROCESS_KIND_GPU,
    COREWEBVIEW2_PROCESS_KIND_RENDERER, COREWEBVIEW2_PROCESS_KIND_UTILITY,
    COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ClearBrowsingDataCompletedHandler,
    ContainsFullScreenElementChangedEventHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    DocumentTitleChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler,
};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_ENGINE_EVENT: u32 = WM_APP + 305;

#[derive(Debug, Clone)]
pub struct ProcessRow {
    pub pid: u32,
    pub kind: String,
    pub memory_kb: u64,
}

pub enum EngineEvent {
    Ready {
        controller: ICoreWebView2Controller,
        core: ICoreWebView2,
    },
    Failed(String),
    Loading(bool),
    TitleChanged(String),
    FullScreenChanged(bool),
    Shortcut(ShortcutAction),
    CacheCleared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    Reload,
    HardReload,
    ToggleFullscreen,
    OpenDevTools,
    OpenTasks,
    OpenSettings,
    GoHome,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

thread_local! {
    static EVENTS: RefCell<VecDeque<EngineEvent>> = RefCell::new(VecDeque::new());
}

fn emit(owner: HWND, evt: EngineEvent) {
    EVENTS.with(|q| q.borrow_mut().push_back(evt));
    unsafe {
        let _ = PostMessageW(Some(owner), WM_ENGINE_EVENT, WPARAM(0), LPARAM(0));
    }
}

pub fn drain_events() -> Vec<EngineEvent> {
    EVENTS.with(|q| q.borrow_mut().drain(..).collect())
}

#[derive(Clone)]
pub struct WebEngine {
    pub env: ICoreWebView2Environment,
    pub browser_version: String,
}

impl WebEngine {
    pub fn create(hardware_acceleration: bool) -> Result<Self, String> {
        let data_dir = webview_data_dir();
        let data_w = to_wide(&data_dir.to_string_lossy());

        let opts_impl = CoreWebView2EnvironmentOptions::default();
        let mut args = vec![
            "--autoplay-policy=no-user-gesture-required",
            "--disable-features=msEdgeMouseGestureDefaultEnabled,msSmartScreenProtection,CalculateNativeWinOcclusion",
            "--disable-background-timer-throttling",
        ];
        if !hardware_acceleration {
            args.push("--disable-gpu");
            args.push("--disable-gpu-compositing");
        }
        unsafe {
            opts_impl.set_language("en-US".to_string());
            opts_impl.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY);
            opts_impl.set_additional_browser_arguments(args.join(" "));
        }
        let opts: ICoreWebView2EnvironmentOptions = opts_impl.into();

        let (tx, rx) = mpsc::channel::<Result<ICoreWebView2Environment, String>>();
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |err, env_opt| {
                let res = match (err, env_opt) {
                    (Ok(()), Some(e)) => Ok(e),
                    (Err(e), _) => Err(format!("WebView2 error: {}", e)),
                    _ => Err("WebView2 returned None".into()),
                };
                let _ = tx.send(res);
                Ok(())
            },
        ));

        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR(data_w.as_ptr()),
                &opts,
                &handler,
            )
            .map_err(|e| format!("CreateCoreWebView2EnvironmentWithOptions failed: {}", e))?;
        }

        let env = webview2_com::wait_with_pump(rx)
            .map_err(|e| format!("WebView2 pump failed: {}", e))??;

        let browser_version = unsafe {
            let mut p = PWSTR::null();
            if env.BrowserVersionString(&mut p).is_ok() {
                take_pwstr(p)
            } else {
                "Chromium".to_string()
            }
        };

        Ok(Self {
            env,
            browser_version,
        })
    }

    pub fn process_infos(&self) -> Vec<ProcessRow> {
        let mut rows = Vec::new();
        let my_pid = std::process::id();
        rows.push(ProcessRow {
            pid: my_pid,
            kind: "DuskCord Main UI".to_string(),
            memory_kb: process_memory_kb(my_pid),
        });

        let Ok(env8) = self.env.cast::<ICoreWebView2Environment8>() else {
            return rows;
        };
        let Ok(list) = (unsafe { env8.GetProcessInfos() }) else {
            return rows;
        };
        let mut count = 0u32;
        if unsafe { list.Count(&mut count) }.is_err() {
            return rows;
        }
        for i in 0..count {
            if let Ok(info) = unsafe { list.GetValueAtIndex(i) } {
                let mut pid = 0i32;
                let mut kind = COREWEBVIEW2_PROCESS_KIND_BROWSER;
                let _ = unsafe { info.ProcessId(&mut pid) };
                let _ = unsafe { info.Kind(&mut kind) };
                let kind_str = if kind == COREWEBVIEW2_PROCESS_KIND_BROWSER {
                    "Chromium Host"
                } else if kind == COREWEBVIEW2_PROCESS_KIND_RENDERER {
                    "Discord Renderer"
                } else if kind == COREWEBVIEW2_PROCESS_KIND_GPU {
                    "GPU Process"
                } else if kind == COREWEBVIEW2_PROCESS_KIND_UTILITY {
                    "Audio / Network"
                } else {
                    "Helper"
                };
                let upid = pid.max(0) as u32;
                rows.push(ProcessRow {
                    pid: upid,
                    kind: kind_str.to_string(),
                    memory_kb: process_memory_kb(upid),
                });
            }
        }
        rows
    }

    pub fn total_memory_mb(&self) -> f64 {
        let kb: u64 = self.process_infos().iter().map(|r| r.memory_kb).sum();
        kb as f64 / 1024.0
    }

    pub fn trim_memory(&self) -> f64 {
        let rows = self.process_infos();
        for r in &rows {
            trim_process_memory(r.pid);
        }
        self.total_memory_mb()
    }

    pub fn spawn_discord_view(
        &self,
        owner: HWND,
        d2d: Rc<D2dResources>,
        palette: Palette,
        initial_url: String,
        theme: ThemeMode,
        ambient_glow: bool,
        zoom: f64,
    ) {
        let env_clone = self.env.clone();
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |err, ctrl_opt| {
                let Some(ctrl) = ctrl_opt else {
                    let msg = err
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "Failed to initialize WebView2".into());
                    emit(owner, EngineEvent::Failed(msg));
                    return Ok(());
                };
                let Ok(core) = (unsafe { ctrl.CoreWebView2() }) else {
                    emit(owner, EngineEvent::Failed("CoreWebView2 unavailable".into()));
                    return Ok(());
                };

                if let Ok(ctrl2) = ctrl.cast::<ICoreWebView2Controller2>() {
                    let (r, g, b) = palette.webview_bg_rgb;
                    unsafe {
                        let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                            A: 255,
                            R: r,
                            G: g,
                            B: b,
                        });
                    }
                }
                if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
                    if let Ok(profile) = unsafe { core13.Profile() } {
                        unsafe {
                            let _ = profile
                                .SetPreferredColorScheme(COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK);
                        }
                    }
                }

                if let Ok(settings) = unsafe { core.Settings() } {
                    unsafe {
                        let _ = settings.SetIsWebMessageEnabled(true);
                        let _ = settings.SetAreDevToolsEnabled(true);
                        let _ = settings.SetAreDefaultContextMenusEnabled(true);
                        let _ = settings.SetIsStatusBarEnabled(true);
                        let _ = settings.SetIsZoomControlEnabled(true);
                        let _ = settings.SetIsBuiltInErrorPageEnabled(true);
                        let _ = settings.SetAreDefaultScriptDialogsEnabled(true);
                    }
                    if let Ok(s6) = settings.cast::<ICoreWebView2Settings6>() {
                        unsafe {
                            let _ = s6.SetIsSwipeNavigationEnabled(false);
                            let _ = s6.SetIsPinchZoomEnabled(true);
                        }
                    }
                }

                let _ = unsafe { ctrl.SetZoomFactor(zoom.clamp(0.5, 2.0)) };

                // Inject Aeri ambient glass theme stylesheet on every document load
                let init_js = build_init_script(theme, ambient_glow);
                let init_w = to_wide(&init_js);
                unsafe {
                    let _ = core.AddScriptToExecuteOnDocumentCreated(PCWSTR(init_w.as_ptr()), None);
                }

                // Shortcuts
                {
                    let mut tok = 0i64;
                    let h = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args_opt| {
                        let Some(args) = args_opt else { return Ok(()) };
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        let mut vk = 0u32;
                        unsafe {
                            let _ = args.KeyEventKind(&mut kind);
                            let _ = args.VirtualKey(&mut vk);
                        }
                        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                        {
                            return Ok(());
                        }
                        let ctrl_down =
                            unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
                        let shift_down =
                            unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                        let alt_down =
                            unsafe { (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 };

                        if let Some(action) =
                            map_shortcut(vk as u16, ctrl_down, shift_down, alt_down)
                        {
                            unsafe { let _ = args.SetHandled(true); }
                            emit(owner, EngineEvent::Shortcut(action));
                        }
                        Ok(())
                    }));
                    unsafe { let _ = ctrl.add_AcceleratorKeyPressed(&h, &mut tok); }
                }

                {
                    let mut tok = 0i64;
                    let h = NavigationStartingEventHandler::create(Box::new(move |_, _| {
                        emit(owner, EngineEvent::Loading(true));
                        Ok(())
                    }));
                    unsafe { let _ = core.add_NavigationStarting(&h, &mut tok); }
                }
                {
                    let mut tok = 0i64;
                    let h = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                        emit(owner, EngineEvent::Loading(false));
                        Ok(())
                    }));
                    unsafe { let _ = core.add_NavigationCompleted(&h, &mut tok); }
                }
                {
                    let mut tok = 0i64;
                    let h = DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(wv) = sender {
                            let mut p = PWSTR::null();
                            if unsafe { wv.DocumentTitle(&mut p) }.is_ok() {
                                let title = unsafe { take_pwstr(p) };
                                emit(owner, EngineEvent::TitleChanged(title));
                            }
                        }
                        Ok(())
                    }));
                    unsafe { let _ = core.add_DocumentTitleChanged(&h, &mut tok); }
                }
                {
                    let mut tok = 0i64;
                    let h = ContainsFullScreenElementChangedEventHandler::create(Box::new(
                        move |sender, _| {
                            if let Some(wv) = sender {
                                let mut fs = windows_core::BOOL::from(false);
                                if unsafe { wv.ContainsFullScreenElement(&mut fs) }.is_ok() {
                                    emit(owner, EngineEvent::FullScreenChanged(fs.as_bool()));
                                }
                            }
                            Ok(())
                        },
                    ));
                    unsafe { let _ = core.add_ContainsFullScreenElementChanged(&h, &mut tok); }
                }
                {
                    let mut tok = 0i64;
                    let h = PermissionRequestedEventHandler::create(Box::new(move |_, args_opt| {
                        let Some(args) = args_opt else { return Ok(()) };
                        let mut uri_p = PWSTR::null();
                        let uri = if unsafe { args.Uri(&mut uri_p) }.is_ok() {
                            unsafe { take_pwstr(uri_p) }
                        } else {
                            String::new()
                        };
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND_MICROPHONE;
                        let _ = unsafe { args.PermissionKind(&mut kind) };

                        if is_trusted_discord_url(&uri)
                            && (kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
                                || kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA
                                || kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS
                                || kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ)
                        {
                            unsafe { let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW); }
                        }
                        Ok(())
                    }));
                    unsafe { let _ = core.add_PermissionRequested(&h, &mut tok); }
                }
                {
                    let env_popup = env_clone.clone();
                    let d2d_popup = d2d.clone();
                    let mut tok = 0i64;
                    let h = NewWindowRequestedEventHandler::create(Box::new(move |_, args_opt| {
                        let Some(args) = args_opt else { return Ok(()) };
                        let mut uri_p = PWSTR::null();
                        let uri = if unsafe { args.Uri(&mut uri_p) }.is_ok() {
                            unsafe { take_pwstr(uri_p) }
                        } else {
                            String::new()
                        };
                        let mut has_size = windows_core::BOOL::from(false);
                        let mut req_w = 500i32;
                        let mut req_h = 660i32;
                        if let Ok(feat) = unsafe { args.WindowFeatures() } {
                            unsafe {
                                let _ = feat.HasSize(&mut has_size);
                                if has_size.as_bool() {
                                    let mut w = 0u32;
                                    let mut h = 0u32;
                                    if feat.Width(&mut w).is_ok() && w >= 240 { req_w = w as i32; }
                                    if feat.Height(&mut h).is_ok() && h >= 240 { req_h = h as i32; }
                                }
                            }
                        }

                        if is_oauth_or_popup_url(&uri, has_size.as_bool()) {
                            if let Ok(def) = unsafe { args.GetDeferral() } {
                                spawn_oauth_popup(
                                    owner,
                                    env_popup.clone(),
                                    d2d_popup.clone(),
                                    palette,
                                    uri,
                                    req_w,
                                    req_h,
                                    args,
                                    def,
                                );
                            }
                        } else {
                            unsafe { let _ = args.SetHandled(true); }
                            if uri.starts_with("http://") || uri.starts_with("https://") {
                                open_external(&uri);
                            }
                        }
                        Ok(())
                    }));
                    unsafe { let _ = core.add_NewWindowRequested(&h, &mut tok); }
                }

                let url_w = to_wide(&initial_url);
                unsafe { let _ = core.Navigate(PCWSTR(url_w.as_ptr())); }

                emit(
                    owner,
                    EngineEvent::Ready {
                        controller: ctrl,
                        core,
                    },
                );
                Ok(())
            },
        ));

        let _ = unsafe { self.env.CreateCoreWebView2Controller(owner, &handler) };
    }
}

pub fn apply_theme_live(
    core: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
    mode: ThemeMode,
    ambient_glow: bool,
) {
    let pal = Palette::for_theme(mode);
    if let Ok(ctrl2) = controller.cast::<ICoreWebView2Controller2>() {
        let (r, g, b) = pal.webview_bg_rgb;
        unsafe {
            let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: r,
                G: g,
                B: b,
            });
        }
    }
    let css = build_discord_css(mode, ambient_glow);
    let js = build_apply_css_script(&css);
    let w = to_wide(&js);
    unsafe {
        let _ = core.ExecuteScript(PCWSTR(w.as_ptr()), None);
    }
}

pub fn trigger_discord_shortcut(core: &ICoreWebView2, key: &str, code: &str, key_code: u32) {
    let js = format!(
        r#"(function(){{
          try {{
            const ev = new KeyboardEvent('keydown', {{
              key: '{key}',
              code: '{code}',
              keyCode: {key_code},
              which: {key_code},
              ctrlKey: true,
              shiftKey: true,
              bubbles: true,
              cancelable: true
            }});
            document.dispatchEvent(ev);
          }} catch (_) {{}}
        }})();"#,
        key = key,
        code = code,
        key_code = key_code
    );
    let w = to_wide(&js);
    unsafe { let _ = core.ExecuteScript(PCWSTR(w.as_ptr()), None); }
}

pub fn reload_page(core: &ICoreWebView2, hard: bool) {
    if hard {
        let method = to_wide("Page.reload");
        let params = to_wide("{\"ignoreCache\":true}");
        unsafe {
            let _ = core.CallDevToolsProtocolMethod(
                PCWSTR(method.as_ptr()),
                PCWSTR(params.as_ptr()),
                None,
            );
        }
    } else {
        unsafe { let _ = core.Reload(); }
    }
}

pub fn clear_cache(owner: HWND, core: &ICoreWebView2) {
    let Ok(core13) = core.cast::<ICoreWebView2_13>() else { return };
    let Ok(profile) = (unsafe { core13.Profile() }) else { return };
    let Ok(profile2) = profile.cast::<ICoreWebView2Profile2>() else { return };
    let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
        emit(owner, EngineEvent::CacheCleared);
        Ok(())
    }));
    unsafe {
        let _ = profile2.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, &handler);
    }
}

pub fn set_bounds(ctrl: &ICoreWebView2Controller, rc: RECT) {
    unsafe { let _ = ctrl.SetBounds(rc); }
}

fn build_init_script(mode: ThemeMode, ambient_glow: bool) -> String {
    let css = build_discord_css(mode, ambient_glow);
    let escaped = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"
(function() {{
  const css = {css};
  function applyDuskTheme(text) {{
    let el = document.getElementById('duskcord-theme-css');
    if (!text) {{ if (el) el.remove(); return; }}
    if (!el) {{
      el = document.createElement('style');
      el.id = 'duskcord-theme-css';
      (document.head || document.documentElement).appendChild(el);
    }}
    el.textContent = text;
  }}
  window.__duskcordApplyTheme = applyDuskTheme;
  if (document.documentElement) applyDuskTheme(css);
  document.addEventListener('DOMContentLoaded', () => applyDuskTheme(css), {{ once: true }});
  setTimeout(() => applyDuskTheme(css), 1200);
  setTimeout(() => applyDuskTheme(css), 3500);

  // ===== Native Global Push to Talk (Silent WebRTC Mic Gate — zero Discord mute beep) =====
  if (!window.__duskcordPttInstalled) {{
    window.__duskcordPttInstalled = true;
    window.__duskcordPttEnabled = false;
    window.__duskcordPttTalking = true;
    window.__duskcordMicTracks = [];

    function pruneAndApply() {{
      const live = [];
      for (const t of window.__duskcordMicTracks) {{
        if (t && t.readyState !== 'ended') {{
          t.enabled = window.__duskcordPttEnabled ? Boolean(window.__duskcordPttTalking) : true;
          live.push(t);
        }}
      }}
      window.__duskcordMicTracks = live;
    }}

    window.__duskcordSetPttState = function(enabled, talking) {{
      window.__duskcordPttEnabled = Boolean(enabled);
      window.__duskcordPttTalking = Boolean(talking);
      pruneAndApply();
    }};

    if (navigator.mediaDevices && navigator.mediaDevices.getUserMedia) {{
      const origGUM = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
      navigator.mediaDevices.getUserMedia = async function(constraints) {{
        const stream = await origGUM(constraints);
        try {{
          const audioTracks = stream.getAudioTracks();
          for (const tr of audioTracks) {{
            if (!window.__duskcordMicTracks.includes(tr)) {{
              window.__duskcordMicTracks.push(tr);
            }}
            if (window.__duskcordPttEnabled) {{
              tr.enabled = Boolean(window.__duskcordPttTalking);
            }}
          }}
        }} catch (_) {{}}
        return stream;
      }};
    }}
  }}
}})();
"#,
        css = escaped
    )
}

pub fn set_ptt_state(core: &ICoreWebView2, enabled: bool, talking: bool) {
    let js = format!(
        "(function(){{ try {{ if (window.__duskcordSetPttState) window.__duskcordSetPttState({}, {}); }} catch (_) {{}} }})();",
        if enabled { "true" } else { "false" },
        if talking { "true" } else { "false" }
    );
    let w = to_wide(&js);
    unsafe {
        let _ = core.ExecuteScript(PCWSTR(w.as_ptr()), None);
    }
}

fn build_apply_css_script(css: &str) -> String {
    let escaped = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function(){{
          const text = {css};
          if (window.__duskcordApplyTheme) {{ window.__duskcordApplyTheme(text); return; }}
          let el = document.getElementById('duskcord-theme-css');
          if (!el) {{ el = document.createElement('style'); el.id = 'duskcord-theme-css'; (document.head || document.documentElement).appendChild(el); }}
          el.textContent = text;
        }})();"#,
        css = escaped
    )
}

fn is_trusted_discord_url(raw: &str) -> bool {
    let Ok(u) = url::Url::parse(raw) else { return false };
    matches!(
        u.host_str().unwrap_or_default().to_lowercase().as_str(),
        "discord.com" | "ptb.discord.com" | "canary.discord.com" | "discordapp.com"
    )
}

fn is_oauth_or_popup_url(raw: &str, has_size: bool) -> bool {
    if has_size { return true; }
    let Ok(u) = url::Url::parse(raw) else { return false };
    let host = u.host_str().unwrap_or_default().to_lowercase();
    let path = u.path().to_lowercase();
    host.contains("hcaptcha.com")
        || host.contains("challenges.cloudflare.com")
        || (host.contains("discord.com")
            && (path.starts_with("/oauth2")
                || path.starts_with("/login")
                || path.starts_with("/register")
                || path.starts_with("/billing")
                || path.starts_with("/popout")))
        || host == "accounts.google.com"
        || (host == "github.com" && path.contains("/login/oauth"))
        || host == "accounts.spotify.com"
        || host == "id.twitch.tv"
}

pub fn map_shortcut(vk: u16, ctrl: bool, shift: bool, alt: bool) -> Option<ShortcutAction> {
    if vk == 0x74 { return Some(if ctrl || shift { ShortcutAction::HardReload } else { ShortcutAction::Reload }); }
    if vk == 0x7A { return Some(ShortcutAction::ToggleFullscreen); }
    if vk == 0x7B { return Some(ShortcutAction::OpenDevTools); }
    if shift && !ctrl && !alt && vk == 0x1B { return Some(ShortcutAction::OpenTasks); }
    if ctrl && !alt && !shift && vk == 0x52 { return Some(ShortcutAction::Reload); }
    if ctrl && shift && !alt && vk == 0x52 { return Some(ShortcutAction::HardReload); }
    if ctrl && shift && !alt && vk == 0x49 { return Some(ShortcutAction::OpenDevTools); }
    if ctrl && shift && !alt && vk == 0xBC { return Some(ShortcutAction::OpenSettings); }
    if alt && !ctrl && !shift && vk == 0x48 { return Some(ShortcutAction::GoHome); }
    if ctrl && !alt && (vk == 0xBB || vk == 0x6B) { return Some(ShortcutAction::ZoomIn); }
    if ctrl && !alt && (vk == 0xBD || vk == 0x6D) { return Some(ShortcutAction::ZoomOut); }
    if ctrl && !alt && !shift && (vk == 0x30 || vk == 0x60) { return Some(ShortcutAction::ZoomReset); }
    None
}

pub fn parse_discord_title(raw: &str) -> (u32, bool, String) {
    let mut s = raw.trim();
    let mut count = 0u32;
    let mut has_dot = false;

    if let Some(rest) = s.strip_prefix('(') {
        if let Some(end) = rest.find(')') {
            if let Ok(n) = rest[..end].trim().parse::<u32>() {
                count = n;
                s = rest[end + 1..].trim();
            }
        }
    }
    if let Some(rest) = s.strip_prefix('•') {
        has_dot = true;
        s = rest.trim();
    }

    let cleaned = if let Some(rest) = s.strip_prefix("Discord |") {
        rest.trim().replace(" | ", "  •  ")
    } else if s.eq_ignore_ascii_case("Discord") || s.is_empty() {
        String::new()
    } else {
        s.replace(" | ", "  •  ")
    };

    (count, has_dot, cleaned)
}

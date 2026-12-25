use crate::d2d::{D2dResources, Icon, RectF, TextAlign};
use crate::theme::Palette;
use crate::win32_util::{
    apply_dwm_frame_style, apply_embedded_window_icon, client_size_px, monitor_work_area,
    take_pwstr, to_wide, window_dpi_scale,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Deferral,
    ICoreWebView2Environment, ICoreWebView2NewWindowRequestedEventArgs, COREWEBVIEW2_COLOR,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, DocumentTitleChangedEventHandler,
    SourceChangedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, IsIconic, IsZoomed,
    LoadCursorW, PostMessageW, RegisterClassExW, ShowWindow, CS_HREDRAW, CS_VREDRAW, HTBOTTOM,
    HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT,
    HTTOPRIGHT, IDC_ARROW, NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXPADDEDBORDER, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_SIZE,
    WNDCLASSEXW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};

const POPUP_CLASS: &str = "DuskCordOAuthPopup";
const HEADER_H: f32 = 34.0;

struct PopupState {
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    controller: Option<ICoreWebView2Controller>,
    palette: Palette,
    title: String,
    url: String,
    hover_btn: u8,
    tracking_mouse: bool,
    min_rect: RectF,
    max_rect: RectF,
    close_rect: RectF,
}

thread_local! {
    static POPUPS: RefCell<HashMap<isize, RefCell<PopupState>>> = RefCell::new(HashMap::new());
    static REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

fn ensure_class() {
    REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        let cls = to_wide(POPUP_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc) };
        *reg.borrow_mut() = true;
    });
}

fn layout_webview(hwnd: HWND, st: &PopupState) {
    let Some(ctrl) = &st.controller else { return };
    let (pw, ph) = client_size_px(hwnd);
    let top = (HEADER_H * window_dpi_scale(hwnd)).round() as i32;
    let bounds = RECT {
        left: 0,
        top,
        right: pw,
        bottom: ph.max(top + 1),
    };
    unsafe {
        let _ = ctrl.SetBounds(bounds);
    }
}

fn paint_popup(hwnd: HWND, st: &mut PopupState) {
    let (pw, ph) = client_size_px(hwnd);
    let scale = window_dpi_scale(hwnd);
    let dip_w = pw as f32 / scale;

    if st.rt.is_none() {
        st.rt = st
            .d2d
            .create_hwnd_target(hwnd, pw as u32, ph as u32, scale)
            .ok();
    }
    let Some(rt_hwnd) = st.rt.clone() else {
        return;
    };
    let Ok(rt) = rt_hwnd.cast::<ID2D1RenderTarget>() else {
        return;
    };

    let btn_w = 42.0;
    st.close_rect = RectF::new(dip_w - btn_w, 0.0, btn_w, HEADER_H);
    st.max_rect = RectF::new(dip_w - btn_w * 2.0, 0.0, btn_w, HEADER_H);
    st.min_rect = RectF::new(dip_w - btn_w * 3.0, 0.0, btn_w, HEADER_H);

    unsafe {
        rt.BeginDraw();
        rt.Clear(Some(&st.palette.titlebar_bg));
    }

    let d = &st.d2d;
    let p = st.palette;
    d.fill_radial_glow(&rt, RectF::new(0.0, 0.0, dip_w, HEADER_H), dip_w * 0.9, 12.0, dip_w * 0.45, 70.0, p.glow_right);
    d.fill_rect(&rt, RectF::new(0.0, HEADER_H - 1.0, dip_w, 1.0), p.border);

    let origin = url::Url::parse(&st.url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
        .unwrap_or_else(|| "Secure Popup".to_string());
    let heading = if st.title.trim().is_empty() {
        origin
    } else {
        format!("{} — {}", st.title.trim(), origin)
    };
    d.fill_circle(&rt, 16.0, HEADER_H * 0.5, 4.0, p.green);
    d.draw_text(
        &rt,
        &heading,
        RectF::new(28.0, 0.0, (dip_w - btn_w * 3.0 - 38.0).max(40.0), HEADER_H),
        &d.font_small,
        p.text_muted,
        TextAlign::Left,
    );

    let is_max = unsafe { IsZoomed(hwnd).as_bool() };
    for (id, rc, icon) in [
        (1u8, st.min_rect, Icon::Minimize),
        (
            2u8,
            st.max_rect,
            if is_max { Icon::Restore } else { Icon::Maximize },
        ),
        (3u8, st.close_rect, Icon::Close),
    ] {
        if st.hover_btn == id {
            let bg = if id == 3 { p.red } else { p.hover };
            d.fill_rect(&rt, rc, bg);
        }
        let fg = if st.hover_btn == id && id == 3 {
            p.text
        } else {
            p.text_muted
        };
        d.draw_icon(&rt, icon, rc.cx(), rc.cy(), 13.0, fg);
    }

    if unsafe { rt.EndDraw(None, None) }.is_err() {
        st.rt = None;
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCACTIVATE => {
            if IsIconic(hwnd).as_bool() {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            } else {
                LRESULT(1)
            }
        }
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
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let (pw, ph) = client_size_px(hwnd);
            let border = (6.0 * window_dpi_scale(hwnd)).round() as i32;

            if !IsZoomed(hwnd).as_bool() {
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

            let scale = window_dpi_scale(hwnd);
            let dip_x = pt.x as f32 / scale;
            let dip_y = pt.y as f32 / scale;
            if dip_y < HEADER_H {
                let on_btn = POPUPS.with(|m| {
                    m.borrow().get(&(hwnd.0 as isize)).map_or(false, |cell| {
                        let st = cell.borrow();
                        st.min_rect.contains(dip_x, dip_y)
                            || st.max_rect.contains(dip_x, dip_y)
                            || st.close_rect.contains(dip_x, dip_y)
                    })
                });
                return LRESULT(if on_btn { HTCLIENT } else { HTCAPTION } as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    paint_popup(hwnd, &mut cell.borrow_mut());
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let (pw, ph) = client_size_px(hwnd);
            POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    let st = cell.borrow();
                    if let Some(rt) = &st.rt {
                        let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                            width: pw as u32,
                            height: ph as u32,
                        });
                    }
                    layout_webview(hwnd, &st);
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let scale = window_dpi_scale(hwnd);
            POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    let st = cell.borrow();
                    if let Some(rt) = &st.rt {
                        rt.SetDpi(96.0 * scale, 96.0 * scale);
                    }
                    layout_webview(hwnd, &st);
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let scale = window_dpi_scale(hwnd);
            let dip_x = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dip_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = cell.borrow_mut();
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                        st.tracking_mouse = true;
                    }
                    let next = if st.close_rect.contains(dip_x, dip_y) {
                        3
                    } else if st.max_rect.contains(dip_x, dip_y) {
                        2
                    } else if st.min_rect.contains(dip_x, dip_y) {
                        1
                    } else {
                        0
                    };
                    if next != st.hover_btn {
                        st.hover_btn = next;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = cell.borrow_mut();
                    st.tracking_mouse = false;
                    if st.hover_btn != 0 {
                        st.hover_btn = 0;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let dip_x = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
            let dip_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
            let btn = POPUPS.with(|m| {
                m.borrow().get(&(hwnd.0 as isize)).map_or(0, |cell| {
                    let st = cell.borrow();
                    if st.close_rect.contains(dip_x, dip_y) { 3 }
                    else if st.max_rect.contains(dip_x, dip_y) { 2 }
                    else if st.min_rect.contains(dip_x, dip_y) { 1 }
                    else { 0 }
                })
            });
            match btn {
                1 => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
                2 => {
                    let cmd = if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                    let _ = ShowWindow(hwnd, cmd);
                }
                3 => { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            POPUPS.with(|m| {
                if let Some(cell) = m.borrow_mut().remove(&(hwnd.0 as isize)) {
                    if let Some(ctrl) = cell.borrow_mut().controller.take() {
                        let _ = ctrl.Close();
                    }
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn spawn_oauth_popup(
    parent_hwnd: HWND,
    env: ICoreWebView2Environment,
    d2d: Rc<D2dResources>,
    palette: Palette,
    initial_url: String,
    req_w: i32,
    req_h: i32,
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
) {
    ensure_class();
    let work = monitor_work_area(parent_hwnd);
    let w = req_w.clamp(420, (work.right - work.left - 80).max(460));
    let h = req_h.clamp(500, (work.bottom - work.top - 80).max(520));
    let x = work.left + ((work.right - work.left) - w) / 2;
    let y = work.top + ((work.bottom - work.top) - h) / 2;

    let cls = to_wide(POPUP_CLASS);
    let title = to_wide("Discord Sign-In");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let hwnd = unsafe {
        match CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            Some(parent_hwnd),
            None,
            Some(hinst.into()),
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                let _ = args.SetHandled(false);
                let _ = deferral.Complete();
                return;
            }
        }
    };

    apply_dwm_frame_style(hwnd, true, true);
    apply_embedded_window_icon(hwnd);

    POPUPS.with(|m| {
        m.borrow_mut().insert(
            hwnd.0 as isize,
            RefCell::new(PopupState {
                d2d,
                rt: None,
                controller: None,
                palette,
                title: String::new(),
                url: initial_url,
                hover_btn: 0,
                tracking_mouse: false,
                min_rect: RectF::default(),
                max_rect: RectF::default(),
                close_rect: RectF::default(),
            }),
        );
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }

    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |_err, ctrl_opt| {
            let Some(ctrl) = ctrl_opt else {
                unsafe {
                    let _ = args.SetHandled(false);
                    let _ = deferral.Complete();
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                return Ok(());
            };

            let Ok(core) = (unsafe { ctrl.CoreWebView2() }) else {
                unsafe {
                    let _ = args.SetHandled(false);
                    let _ = deferral.Complete();
                }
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

            {
                let mut tok = 0i64;
                let h = DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender {
                        let mut p = PWSTR::null();
                        if unsafe { wv.DocumentTitle(&mut p) }.is_ok() {
                            let t = unsafe { take_pwstr(p) };
                            POPUPS.with(|m| {
                                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                                    cell.borrow_mut().title = t;
                                    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                                }
                            });
                        }
                    }
                    Ok(())
                }));
                unsafe { let _ = core.add_DocumentTitleChanged(&h, &mut tok); }
            }

            {
                let mut tok = 0i64;
                let h = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender {
                        let mut p = PWSTR::null();
                        if unsafe { wv.Source(&mut p) }.is_ok() {
                            let u = unsafe { take_pwstr(p) };
                            POPUPS.with(|m| {
                                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                                    cell.borrow_mut().url = u;
                                    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                                }
                            });
                        }
                    }
                    Ok(())
                }));
                unsafe { let _ = core.add_SourceChanged(&h, &mut tok); }
            }

            {
                let mut tok = 0i64;
                let h = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                    unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                    Ok(())
                }));
                unsafe { let _ = core.add_WindowCloseRequested(&h, &mut tok); }
            }

            POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = cell.borrow_mut();
                    st.controller = Some(ctrl.clone());
                    layout_webview(hwnd, &st);
                }
            });

            unsafe {
                let _ = ctrl.SetIsVisible(true);
                let _ = args.SetNewWindow(&core);
                let _ = args.SetHandled(true);
                let _ = deferral.Complete();
            }
            Ok(())
        },
    ));

    let _ = unsafe { env.CreateCoreWebView2Controller(hwnd, &handler) };
}

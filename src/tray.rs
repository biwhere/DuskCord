use crate::config::{AppConfig, ReleaseChannel};
use crate::win32_util::{load_embedded_icon, to_wide};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow, TrackPopupMenu,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAY_ICON: u32 = WM_APP + 301;

pub const ID_TRAY_OPEN: usize = 2001;
pub const ID_TRAY_RELOAD: usize = 2002;
pub const ID_TRAY_MUTE: usize = 2003;
pub const ID_TRAY_DEAFEN: usize = 2004;
pub const ID_TRAY_PIN: usize = 2005;
pub const ID_TRAY_TASKS: usize = 2006;
pub const ID_TRAY_SETTINGS: usize = 2007;
pub const ID_TRAY_CHANNEL_STABLE: usize = 2010;
pub const ID_TRAY_CHANNEL_PTB: usize = 2011;
pub const ID_TRAY_CHANNEL_CANARY: usize = 2012;
pub const ID_TRAY_QUIT: usize = 2099;

pub struct TrayIcon {
    hwnd: HWND,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let mut s = Self { hwnd, added: false };
        s.add("DuskCord");
        s
    }

    fn fill_tip(nid: &mut NOTIFYICONDATAW, tip: &str) {
        let wide = to_wide(tip);
        let max_len = nid.szTip.len().saturating_sub(1);
        let copy_len = wide.len().saturating_sub(1).min(max_len);
        nid.szTip.fill(0);
        nid.szTip[..copy_len].copy_from_slice(&wide[..copy_len]);
    }

    pub fn add(&mut self, tip: &str) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            ..Default::default()
        };
        if let Some(hicon) = load_embedded_icon() {
            nid.hIcon = hicon;
        }
        Self::fill_tip(&mut nid, tip);
        unsafe {
            self.added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        }
    }

    pub fn update_tooltip(&self, tip: &str) {
        if !self.added {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_TIP,
            ..Default::default()
        };
        Self::fill_tip(&mut nid, tip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn remove(&mut self) {
        if !self.added {
            return;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.added = false;
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}

pub fn show_tray_menu(hwnd: HWND, cfg: &AppConfig, unread_count: u32) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        let open_label = if unread_count > 0 {
            format!("Open DuskCord ({} unread)", unread_count)
        } else {
            "Open DuskCord".to_string()
        };
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_OPEN, PCWSTR(to_wide(&open_label).as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_RELOAD, PCWSTR(to_wide("Reload Discord\tCtrl+R").as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_MUTE, PCWSTR(to_wide("Toggle Mute\tCtrl+Shift+M").as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_DEAFEN, PCWSTR(to_wide("Toggle Deafen\tCtrl+Shift+D").as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        let pin_flags = if cfg.always_on_top {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(menu, pin_flags, ID_TRAY_PIN, PCWSTR(to_wide("Always on Top").as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_TASKS, PCWSTR(to_wide("Task Manager (RAM)\tShift+Esc").as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_SETTINGS, PCWSTR(to_wide("DuskCord Settings").as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        let flag_for = |ch: ReleaseChannel| {
            if cfg.channel == ch {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            }
        };
        let _ = AppendMenuW(menu, flag_for(ReleaseChannel::Stable), ID_TRAY_CHANNEL_STABLE, PCWSTR(to_wide("Channel: Stable").as_ptr()));
        let _ = AppendMenuW(menu, flag_for(ReleaseChannel::Ptb), ID_TRAY_CHANNEL_PTB, PCWSTR(to_wide("Channel: PTB").as_ptr()));
        let _ = AppendMenuW(menu, flag_for(ReleaseChannel::Canary), ID_TRAY_CHANNEL_CANARY, PCWSTR(to_wide("Channel: Canary").as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_QUIT, PCWSTR(to_wide("Quit DuskCord").as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        cmd.0 as usize
    }
}

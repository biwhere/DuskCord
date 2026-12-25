#![windows_subsystem = "windows"]

mod app;
mod config;
mod d2d;
mod engine;
mod modal_ui;
mod popup_browser;
mod theme;
mod tray;
mod win32_util;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

fn main() {
    std::panic::set_hook(Box::new(|info| {
        win32_util::log_crash(&format!("PANIC: {}", info));
    }));

    win32_util::enable_per_monitor_dpi();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let start_minimized = args.iter().any(|a| a == "--minimized");
    let launch_url = args
        .iter()
        .find(|a| a.starts_with("discord://") || a.starts_with("https://"))
        .cloned();

    let mutex_name = win32_util::to_wide("Local\\DuskCordSingleInstanceMutex");
    let _mutex = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let cls = win32_util::to_wide(app::MAIN_CLASS);
            if let Ok(existing) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
                let _ = ShowWindow(existing, SW_SHOW);
                if IsIconic(existing).as_bool() {
                    let _ = ShowWindow(existing, SW_RESTORE);
                }
                let _ = SetForegroundWindow(existing);
            }
        }
        return;
    }

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if let Err(e) = app::run(launch_url, start_minimized) {
        win32_util::log_crash(&format!("FATAL: {}", e));
    }

    unsafe {
        CoUninitialize();
    }
}

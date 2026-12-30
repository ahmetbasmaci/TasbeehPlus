//! Native Windows 10/11 window chrome and Acrylic backdrop via DWM / User32 APIs (zero extra crates).

use tauri::WebviewWindow;

/// Matches the main window's native Windows title bar with the app theme (dark / light).
pub fn apply_main_window_chrome(win: &WebviewWindow, is_dark: bool) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = win.hwnd() {
            win_impl::set_immersive_dark_mode(hwnd.0 as isize, is_dark);
            win_impl::set_rounded_corners(hwnd.0 as isize);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (win, is_dark);
    }
}

/// Applies native Windows rounded corners and subtle Acrylic blur behind the floating HUD window.
/// Uses dynamic `GetProcAddress` for `SetWindowCompositionAttribute` and falls back cleanly on older builds.
pub fn apply_hud_acrylic(win: &WebviewWindow, enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = win.hwnd() {
            let raw = hwnd.0 as isize;
            win_impl::set_rounded_corners(raw);
            if enabled {
                win_impl::set_acrylic_blur(raw, 0x99_1c1a17);
            } else {
                win_impl::disable_accent(raw);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (win, enabled);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use std::ffi::c_void;
    use std::mem::{size_of, transmute};

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;

    const WCA_ACCENT_POLICY: i32 = 19;
    const ACCENT_DISABLED: i32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: i32 = 4;

    #[repr(C)]
    struct AccentPolicy {
        accent_state: i32,
        accent_flags: i32,
        gradient_color: u32, // AABBGGRR
        animation_id: i32,
    }

    #[repr(C)]
    struct WindowCompositionAttribData {
        attribute: i32,
        data: *mut c_void,
        size_of_data: usize,
    }

    type SetWindowCompositionAttributeFn =
        unsafe extern "system" fn(isize, *mut WindowCompositionAttribData) -> i32;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(lp_module_name: *const u8) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
    }

    fn resolve_set_wca() -> Option<SetWindowCompositionAttributeFn> {
        unsafe {
            let user32 = GetModuleHandleA(b"user32.dll\0".as_ptr());
            if user32.is_null() {
                return None;
            }
            let proc = GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr());
            if proc.is_null() {
                return None;
            }
            Some(transmute::<*mut c_void, SetWindowCompositionAttributeFn>(proc))
        }
    }

    pub fn set_immersive_dark_mode(hwnd: isize, is_dark: bool) {
        let val: i32 = if is_dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &val as *const i32 as *const c_void,
                size_of::<i32>() as u32,
            );
        }
    }

    pub fn set_rounded_corners(hwnd: isize) {
        let pref: u32 = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
        }
    }

    pub fn set_acrylic_blur(hwnd: isize, abgr_color: u32) {
        let Some(func) = resolve_set_wca() else {
            return;
        };
        let mut policy = AccentPolicy {
            accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            accent_flags: 2,
            gradient_color: abgr_color,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attribute: WCA_ACCENT_POLICY,
            data: &mut policy as *mut AccentPolicy as *mut c_void,
            size_of_data: size_of::<AccentPolicy>(),
        };
        unsafe {
            let _ = func(hwnd, &mut data);
        }
    }

    pub fn disable_accent(hwnd: isize) {
        let Some(func) = resolve_set_wca() else {
            return;
        };
        let mut policy = AccentPolicy {
            accent_state: ACCENT_DISABLED,
            accent_flags: 0,
            gradient_color: 0,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attribute: WCA_ACCENT_POLICY,
            data: &mut policy as *mut AccentPolicy as *mut c_void,
            size_of_data: size_of::<AccentPolicy>(),
        };
        unsafe {
            let _ = func(hwnd, &mut data);
        }
    }
}

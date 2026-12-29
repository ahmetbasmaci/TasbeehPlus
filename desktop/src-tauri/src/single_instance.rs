//! Single-instance guard for Windows using a named mutex and a hidden message-only window.
//! When a second instance is launched, it signals the running instance to show its main window
//! and exits immediately before opening the database or loading AI models.

use tauri::AppHandle;

#[cfg(target_os = "windows")]
pub struct InstanceGuard(isize);

#[cfg(not(target_os = "windows"))]
pub struct InstanceGuard;

#[cfg(target_os = "windows")]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                win_impl::CloseHandle(self.0);
            }
        }
    }
}

/// Attempts to acquire the single-instance lock.
/// Returns `None` when another instance is already running (after signaling it to surface).
pub fn acquire_or_focus_existing() -> Option<InstanceGuard> {
    #[cfg(target_os = "windows")]
    {
        win_impl::acquire_or_focus()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(InstanceGuard)
    }
}

/// Spawns a tiny message-only window listener that surfaces the main window
/// whenever a duplicate launch sends `WM_APP_SHOW_MAIN`.
pub fn start_activation_listener(app: AppHandle) {
    #[cfg(target_os = "windows")]
    {
        std::thread::Builder::new()
            .name("tasbeeh-single-instance".into())
            .spawn(move || win_impl::run_listener(app))
            .ok();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use std::ffi::c_void;
    use std::ptr;

    use tauri::AppHandle;

    use super::InstanceGuard;

    const MUTEX_NAME: &str = r"Local\TasbeehPlus.SingleInstance";
    const CLASS_NAME: &str = "TasbeehPlusSingleInstanceMsgWin";
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ASFW_ANY: u32 = 0xFFFF_FFFF;
    const WM_APP_SHOW_MAIN: u32 = 0x8002;
    const HWND_MESSAGE: *mut c_void = -3isize as *mut c_void;

    #[repr(C)]
    #[derive(Default)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
        l_private: u32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> isize;
        fn GetLastError() -> u32;
        pub(super) fn CloseHandle(h_object: isize) -> i32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: *mut c_void,
            h_menu: *mut c_void,
            h_instance: *mut c_void,
            lp_param: *mut c_void,
        ) -> *mut c_void;
        fn FindWindowExW(
            h_wnd_parent: *mut c_void,
            h_wnd_child_after: *mut c_void,
            lpsz_class: *const u16,
            lpsz_window: *const u16,
        ) -> *mut c_void;
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn GetMessageW(lp_msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, w_param: usize, l_param: isize) -> isize;
    }

    fn to_wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: *mut c_void,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        DefWindowProcW(hwnd, msg, w_param, l_param)
    }

    pub fn acquire_or_focus() -> Option<InstanceGuard> {
        let wide_name = to_wide(MUTEX_NAME);
        let handle = unsafe { CreateMutexW(ptr::null(), 1, wide_name.as_ptr()) };
        if handle == 0 {
            crate::logger::log("INSTANCE", "CreateMutexW failed; continuing without guard");
            return Some(InstanceGuard(0));
        }

        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            let wide_class = to_wide(CLASS_NAME);
            unsafe {
                let hwnd = FindWindowExW(HWND_MESSAGE, ptr::null_mut(), wide_class.as_ptr(), ptr::null());
                if !hwnd.is_null() {
                    AllowSetForegroundWindow(ASFW_ANY);
                    PostMessageW(hwnd, WM_APP_SHOW_MAIN, 0, 0);
                }
                CloseHandle(handle);
            }
            return None;
        }

        Some(InstanceGuard(handle))
    }

    pub fn run_listener(app: AppHandle) {
        let wide_class = to_wide(CLASS_NAME);
        let h_instance = unsafe { GetModuleHandleW(ptr::null()) };

        let wc = WndClassW {
            style: 0,
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance,
            h_icon: ptr::null_mut(),
            h_cursor: ptr::null_mut(),
            hbr_background: ptr::null_mut(),
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: wide_class.as_ptr(),
        };
        unsafe {
            RegisterClassW(&wc);
        }

        let hwnd = unsafe {
            CreateWindowExW(
                0,
                wide_class.as_ptr(),
                wide_class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                h_instance,
                ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            crate::logger::log("INSTANCE", "Failed to create activation message window");
            return;
        }

        let mut msg = Msg::default();
        loop {
            let ret = unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) };
            if ret <= 0 {
                break;
            }
            if msg.message == WM_APP_SHOW_MAIN {
                crate::show_main_window(&app);
            } else {
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

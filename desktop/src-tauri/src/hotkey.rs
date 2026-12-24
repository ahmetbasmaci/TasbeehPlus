use std::sync::Arc;
use std::thread;

use crossbeam_channel::{bounded, Sender};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;

/// Zero-dependency native Windows global hotkey manager using Win32 `RegisterHotKey`.
/// Works even when the main window is closed / minimized to System Tray or inside other apps/games.
pub struct HotkeyManager {
    #[cfg(target_os = "windows")]
    rebind_tx: Sender<(String, Sender<Result<(), String>>)>,
    #[cfg(target_os = "windows")]
    thread_id: u32,
}

impl HotkeyManager {
    pub fn start(app: AppHandle, initial_shortcut: String) -> Arc<Self> {
        #[cfg(target_os = "windows")]
        {
            let (rebind_tx, rebind_rx) = bounded::<(String, Sender<Result<(), String>>)>(8);
            let (tid_tx, tid_rx) = bounded::<u32>(1);

            thread::Builder::new()
                .name("tasbeeh-global-hotkey".into())
                .spawn(move || {
                    win_impl::run_hotkey_loop(app, initial_shortcut, rebind_rx, tid_tx);
                })
                .expect("Failed to spawn global hotkey thread");

            let thread_id = tid_rx.recv().unwrap_or(0);
            Arc::new(Self {
                rebind_tx,
                thread_id,
            })
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (app, initial_shortcut);
            Arc::new(Self {})
        }
    }

    /// Dynamically updates the global Show/Hide HUD shortcut.
    /// Empty string disables the global shortcut cleanly.
    pub fn update_shortcut(&self, shortcut: &str) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            let (reply_tx, reply_rx) = bounded(1);
            let _ = self.rebind_tx.send((shortcut.trim().to_string(), reply_tx));
            win_impl::wake_thread(self.thread_id);
            reply_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap_or(Ok(()))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = shortcut;
            Ok(())
        }
    }
}

fn toggle_hud_from_hotkey(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if let Ok(mut settings) = state.db.get_settings() {
        settings.hud.enabled = !settings.hud.enabled;
        let _ = state.db.save_settings(&settings);
        state.pipeline.set_hud_settings(settings.hud.clone());
        let wird_count = state
            .db
            .get_active_wird_dhikrs()
            .map(|w| w.len())
            .unwrap_or(0);
        crate::sync_hud_window(app, &settings.hud, wird_count);
        let _ = app.emit("tasbeeh://settings-updated", &settings);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::toggle_hud_from_hotkey;
    use crossbeam_channel::{Receiver, Sender};
    use std::ffi::c_void;
    use tauri::AppHandle;

    const WM_HOTKEY: u32 = 0x0312;
    const WM_APP_REBIND: u32 = 0x8001;

    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    const HOTKEY_ID_PRIMARY: i32 = 1001;
    const HOTKEY_ID_NUMPAD_ALIAS: i32 = 1002;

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

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(hwnd: *mut c_void, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
        fn GetMessageW(lp_msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn PeekMessageW(
            lp_msg: *mut Msg,
            hwnd: *mut c_void,
            min: u32,
            max: u32,
            remove: u32,
        ) -> i32;
        fn PostThreadMessageW(id_thread: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    pub fn wake_thread(thread_id: u32) {
        if thread_id != 0 {
            unsafe {
                PostThreadMessageW(thread_id, WM_APP_REBIND, 0, 0);
            }
        }
    }

    /// Parses human-readable shortcut strings like "Ctrl+Shift+0", "Alt+H", "Ctrl+Alt+F9"
    /// into `(modifiers, primary_vk, optional_numpad_alias_vk)`.
    fn parse_shortcut(spec: &str) -> Result<(u32, u32, Option<u32>), String> {
        let trimmed = spec.trim();
        let mut mods: u32 = MOD_NOREPEAT;
        let mut main_key: Option<&str> = None;

        for raw_part in trimmed.split('+') {
            let part = raw_part.trim();
            if part.is_empty() {
                continue;
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => mods |= MOD_CONTROL,
                "shift" => mods |= MOD_SHIFT,
                "alt" => mods |= MOD_ALT,
                "win" | "meta" | "super" => mods |= MOD_WIN,
                _ => main_key = Some(part),
            }
        }

        let key = main_key.ok_or_else(|| "يرجى اختيار مفتاح رئيسي مع الاختصار (مثل 0 أو H أو F9).".to_string())?;
        let upper = key.to_ascii_uppercase();

        let (vk, numpad_alias): (u32, Option<u32>) = if upper.len() == 1 {
            let ch = upper.chars().next().unwrap();
            if ch.is_ascii_digit() {
                let d = (ch as u32) - ('0' as u32);
                (0x30 + d, Some(0x60 + d)) // Top-row digit + Numpad digit alias!
            } else if ch.is_ascii_uppercase() {
                (ch as u32, None)
            } else {
                return Err(format!("مفتاح غير مدعوم في الاختصار: {key}"));
            }
        } else if let Some(fnum) = upper.strip_prefix('F').and_then(|s| s.parse::<u32>().ok()) {
            if (1..=12).contains(&fnum) {
                (0x6F + fnum, None) // VK_F1 = 0x70 .. VK_F12 = 0x7B
            } else {
                return Err(format!("مفتاح غير مدعوم في الاختصار: {key}"));
            }
        } else if let Some(d) = upper
            .strip_prefix("NUMPAD")
            .and_then(|s| s.parse::<u32>().ok())
        {
            if d <= 9 {
                (0x60 + d, None)
            } else {
                return Err(format!("مفتاح غير مدعوم في الاختصار: {key}"));
            }
        } else {
            match upper.as_str() {
                "SPACE" => (0x20, None),
                "TAB" => (0x09, None),
                "HOME" => (0x24, None),
                "END" => (0x23, None),
                "INSERT" => (0x2D, None),
                "DELETE" => (0x2E, None),
                "PAGEUP" => (0x21, None),
                "PAGEDOWN" => (0x22, None),
                _ => return Err(format!("مفتاح غير مدعوم في الاختصار: {key}")),
            }
        };

        // Allow F1..F12 standalone, otherwise require at least one modifier so normal typing isn't hijacked
        let is_fn_key = (0x70..=0x7B).contains(&vk);
        if !is_fn_key && (mods & !MOD_NOREPEAT) == 0 {
            return Err("يرجى تضمين Ctrl أو Alt أو Shift مع المفتاح لتجنب التداخل مع الكتابة.".to_string());
        }

        Ok((mods, vk, numpad_alias))
    }

    fn apply_registration(spec: &str, active_ids: &mut Vec<i32>) -> Result<(), String> {
        // Clear previous registrations first
        for id in active_ids.drain(..) {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), id);
            }
        }

        if spec.trim().is_empty() {
            return Ok(());
        }

        let (mods, vk, numpad_alias) = parse_shortcut(spec)?;
        let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), HOTKEY_ID_PRIMARY, mods, vk) };
        if ok == 0 {
            return Err(format!(
                "تعذر حجز الاختصار «{spec}» لأنه مستخدم من برنامج آخر — جرّب اختصاراً مختلفاً."
            ));
        }
        active_ids.push(HOTKEY_ID_PRIMARY);

        // Best-effort Numpad alias when binding digit keys (e.g. Ctrl+Shift+0 works on both top-row & numpad 0)
        if let Some(np_vk) = numpad_alias {
            let np_ok =
                unsafe { RegisterHotKey(std::ptr::null_mut(), HOTKEY_ID_NUMPAD_ALIAS, mods, np_vk) };
            if np_ok != 0 {
                active_ids.push(HOTKEY_ID_NUMPAD_ALIAS);
            }
        }

        Ok(())
    }

    pub fn run_hotkey_loop(
        app: AppHandle,
        initial_shortcut: String,
        rebind_rx: Receiver<(String, Sender<Result<(), String>>)>,
        tid_tx: Sender<u32>,
    ) {
        // Force creation of this thread's Windows message queue before publishing thread_id
        let mut msg = Msg::default();
        unsafe {
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 0);
        }
        let tid = unsafe { GetCurrentThreadId() };
        let _ = tid_tx.send(tid);

        let mut active_ids: Vec<i32> = Vec::new();
        let _ = apply_registration(&initial_shortcut, &mut active_ids);

        loop {
            let ret = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if ret <= 0 {
                break;
            }
            if msg.message == WM_HOTKEY {
                toggle_hud_from_hotkey(&app);
            } else if msg.message == WM_APP_REBIND {
                while let Ok((new_spec, reply)) = rebind_rx.try_recv() {
                    let res = apply_registration(&new_spec, &mut active_ids);
                    let _ = reply.send(res);
                }
            }
        }

        for id in active_ids {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), id);
            }
        }
    }
}

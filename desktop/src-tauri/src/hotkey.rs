use std::sync::Arc;
use std::thread;

use crossbeam_channel::{bounded, Sender};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;
use crate::domain::HudSettings;

/// What a global shortcut controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleVisible,
    ToggleLock,
    ToggleMic,
    ManualCount,
}

const RESERVED_SHORTCUTS: &[&str] = &[
    "ctrl+c",
    "ctrl+v",
    "ctrl+x",
    "ctrl+z",
    "ctrl+y",
    "ctrl+a",
    "ctrl+s",
    "ctrl+p",
    "alt+tab",
    "alt+f4",
    "shift+tab",
];

fn normalize_shortcut_key(spec: &str) -> String {
    spec.split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("+")
}

pub fn is_forbidden_shortcut(spec: &str) -> bool {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return false;
    }
    let norm = normalize_shortcut_key(trimmed);
    if RESERVED_SHORTCUTS.contains(&norm.as_str()) {
        return true;
    }
    // Reject Shift+<single letter or digit> without Ctrl/Alt/Win (breaks normal uppercase typing)
    let parts: Vec<&str> = norm.split('+').collect();
    let has_safe_mod = parts
        .iter()
        .any(|p| matches!(*p, "ctrl" | "control" | "alt" | "win" | "meta" | "super"));
    let has_shift = parts.iter().any(|p| *p == "shift");
    let main_key = parts.last().copied().unwrap_or("");
    if has_shift && !has_safe_mod && main_key.len() == 1 && main_key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return true;
    }
    false
}

fn validate_shortcuts(hud: &HudSettings) -> Result<(), String> {
    let entries = [
        hud.toggle_shortcut.trim(),
        hud.lock_shortcut.trim(),
        hud.mic_shortcut.trim(),
        hud.count_shortcut.trim(),
    ];
    for entry in entries {
        if is_forbidden_shortcut(entry) {
            return Err("هذا الاختصار محجوز لوظائف أساسية في ويندوز أو الكتابة. اختر اختصاراً آخر.".to_string());
        }
    }
    for i in 0..entries.len() {
        if entries[i].is_empty() {
            continue;
        }
        let ni = normalize_shortcut_key(entries[i]);
        for j in (i + 1)..entries.len() {
            if !entries[j].is_empty() && ni == normalize_shortcut_key(entries[j]) {
                return Err("هذا الاختصار مستخدم لأمر آخر. اختر اختصاراً مختلفاً.".to_string());
            }
        }
    }
    Ok(())
}

/// Clears any forbidden or duplicate shortcuts (used when importing untrusted backups).
pub fn sanitize_shortcuts(hud: &mut HudSettings) {
    let defaults = HudSettings::default();
    if is_forbidden_shortcut(&hud.toggle_shortcut) {
        hud.toggle_shortcut = defaults.toggle_shortcut.clone();
    }
    if is_forbidden_shortcut(&hud.lock_shortcut) {
        hud.lock_shortcut = defaults.lock_shortcut.clone();
    }
    if is_forbidden_shortcut(&hud.mic_shortcut) {
        hud.mic_shortcut = defaults.mic_shortcut.clone();
    }
    if is_forbidden_shortcut(&hud.count_shortcut) {
        hud.count_shortcut.clear();
    }
    if validate_shortcuts(hud).is_err() {
        hud.toggle_shortcut = defaults.toggle_shortcut;
        hud.lock_shortcut = defaults.lock_shortcut;
        hud.mic_shortcut = defaults.mic_shortcut;
        hud.count_shortcut.clear();
    }
}

#[cfg(target_os = "windows")]
type Rebind = (HotkeyAction, String, Sender<Result<(), String>>);

/// Zero-dependency native Windows global hotkey manager using Win32 `RegisterHotKey`.
/// Works even when the main window is closed / minimized to System Tray or inside other apps/games.
pub struct HotkeyManager {
    #[cfg(target_os = "windows")]
    rebind_tx: Sender<Rebind>,
    #[cfg(target_os = "windows")]
    thread_id: u32,
}

impl HotkeyManager {
    pub fn start(app: AppHandle, hud: &HudSettings) -> Arc<Self> {
        #[cfg(target_os = "windows")]
        {
            let shortcuts = [
                hud.toggle_shortcut.clone(),
                hud.lock_shortcut.clone(),
                hud.mic_shortcut.clone(),
                hud.count_shortcut.clone(),
            ];
            let (rebind_tx, rebind_rx) = bounded::<Rebind>(8);
            let (tid_tx, tid_rx) = bounded::<u32>(1);

            thread::Builder::new()
                .name("tasbeeh-global-hotkey".into())
                .spawn(move || {
                    win_impl::run_hotkey_loop(app, shortcuts, rebind_rx, tid_tx);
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
            let _ = (app, hud);
            Arc::new(Self {})
        }
    }

    /// Registers the shortcuts that differ. On an error the earlier shortcut keeps working.
    pub fn apply(&self, prev: &HudSettings, next: &HudSettings) -> Result<(), String> {
        validate_shortcuts(next)?;
        if prev.toggle_shortcut != next.toggle_shortcut {
            self.update_shortcut(HotkeyAction::ToggleVisible, &next.toggle_shortcut)?;
        }
        if prev.lock_shortcut != next.lock_shortcut {
            self.update_shortcut(HotkeyAction::ToggleLock, &next.lock_shortcut)?;
        }
        if prev.mic_shortcut != next.mic_shortcut {
            self.update_shortcut(HotkeyAction::ToggleMic, &next.mic_shortcut)?;
        }
        if prev.count_shortcut != next.count_shortcut {
            self.update_shortcut(HotkeyAction::ManualCount, &next.count_shortcut)?;
        }
        Ok(())
    }

    /// Empty string disables the shortcut.
    fn update_shortcut(&self, action: HotkeyAction, shortcut: &str) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            let (reply_tx, reply_rx) = bounded(1);
            let _ = self.rebind_tx.send((action, shortcut.trim().to_string(), reply_tx));
            win_impl::wake_thread(self.thread_id);
            reply_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap_or(Ok(()))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (action, shortcut);
            Ok(())
        }
    }
}

fn change_hud(app: &AppHandle, change: impl FnOnce(&mut HudSettings)) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(mut settings) = state.db.get_settings() else {
        return;
    };
    change(&mut settings.hud);
    let _ = state.db.save_settings(&settings);
    state.pipeline.set_hud_settings(settings.hud.clone());
    let wird_count = state.db.get_active_wird_dhikrs().map(|w| w.len()).unwrap_or(0);
    crate::sync_hud_window(app, &settings.hud, wird_count);
    let _ = app.emit("tasbeeh://settings-updated", &settings);
}

pub fn toggle_hud(app: &AppHandle) {
    change_hud(app, |hud| hud.enabled = !hud.enabled);
}

/// Locked, the counter stays where it is and lets the mouse through. A hidden counter is shown, so the
/// effect is always visible.
pub fn toggle_hud_lock(app: &AppHandle) {
    change_hud(app, |hud| {
        if !hud.click_through && hud.enabled {
            keep_current_position(app, hud);
        }
        hud.click_through = !hud.click_through;
        hud.enabled = true;
    });
}

pub fn keep_current_position(app: &AppHandle, hud: &mut HudSettings) {
    let Some(win) = app.get_webview_window("hud") else {
        return;
    };
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());
    if let (Ok(pos), Some(mon)) = (win.outer_position(), monitor) {
        let scale = mon.scale_factor();
        hud.position = "custom".to_string();
        hud.monitor_name = mon.name().cloned();
        hud.custom_x = Some((pos.x as f64 / scale).round());
        hud.custom_y = Some((pos.y as f64 / scale).round());
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::{toggle_hud, toggle_hud_lock, HotkeyAction, Rebind};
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

    /// Ids of the shortcut itself and of its numpad twin.
    const fn hotkey_ids(action: HotkeyAction) -> (i32, i32) {
        match action {
            HotkeyAction::ToggleVisible => (1001, 1002),
            HotkeyAction::ToggleLock => (1003, 1004),
            HotkeyAction::ToggleMic => (1005, 1006),
            HotkeyAction::ManualCount => (1007, 1008),
        }
    }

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

    fn register(action: HotkeyAction, spec: &str) -> Result<(), String> {
        let (id, numpad_id) = hotkey_ids(action);
        for old in [id, numpad_id] {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), old);
            }
        }
        if spec.trim().is_empty() {
            return Ok(());
        }
        if super::is_forbidden_shortcut(spec) {
            return Err("هذا الاختصار محجوز لوظائف أساسية في ويندوز أو الكتابة.".to_string());
        }
        let (mods, vk, numpad_alias) = parse_shortcut(spec)?;
        if unsafe { RegisterHotKey(std::ptr::null_mut(), id, mods, vk) } == 0 {
            return Err(format!(
                "تعذر حجز الاختصار «{spec}» لأنه مستخدم من برنامج آخر — جرّب اختصاراً مختلفاً."
            ));
        }
        // Digits also work from the numpad when nothing else holds that key.
        if let Some(numpad_vk) = numpad_alias {
            unsafe {
                RegisterHotKey(std::ptr::null_mut(), numpad_id, mods, numpad_vk);
            }
        }
        Ok(())
    }

    pub fn run_hotkey_loop(
        app: AppHandle,
        [mut visible, mut lock, mut mic, mut count]: [String; 4],
        rebind_rx: Receiver<Rebind>,
        tid_tx: Sender<u32>,
    ) {
        // Force creation of this thread's Windows message queue before publishing thread_id
        let mut msg = Msg::default();
        unsafe {
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 0);
        }
        let tid = unsafe { GetCurrentThreadId() };
        let _ = tid_tx.send(tid);

        for (action, spec) in [
            (HotkeyAction::ToggleVisible, &visible),
            (HotkeyAction::ToggleLock, &lock),
            (HotkeyAction::ToggleMic, &mic),
            (HotkeyAction::ManualCount, &count),
        ] {
            if let Err(err) = register(action, spec) {
                crate::logger::log("HOTKEY", &err);
            }
        }

        loop {
            let ret = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if ret <= 0 {
                break;
            }
            if msg.message == WM_HOTKEY {
                match msg.w_param as i32 {
                    1003 | 1004 => toggle_hud_lock(&app),
                    1005 | 1006 => crate::toggle_mic(&app),
                    1007 | 1008 => crate::silent_manual_count(&app),
                    _ => toggle_hud(&app),
                }
            } else if msg.message == WM_APP_REBIND {
                while let Ok((action, spec, reply)) = rebind_rx.try_recv() {
                    let current = match action {
                        HotkeyAction::ToggleVisible => &mut visible,
                        HotkeyAction::ToggleLock => &mut lock,
                        HotkeyAction::ToggleMic => &mut mic,
                        HotkeyAction::ManualCount => &mut count,
                    };
                    let res = register(action, &spec);
                    if res.is_ok() {
                        *current = spec;
                    } else {
                        let _ = register(action, current);
                    }
                    let _ = reply.send(res);
                }
            }
        }

        for id in 1001..=1008 {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_all_three_shortcuts_against_duplicates() {
        let defaults = HudSettings::default();
        assert_eq!(defaults.mic_shortcut, "Ctrl+Alt+2");
        assert!(validate_shortcuts(&defaults).is_ok());

        let mut dup_with_toggle = defaults.clone();
        dup_with_toggle.mic_shortcut = dup_with_toggle.toggle_shortcut.clone();
        assert!(validate_shortcuts(&dup_with_toggle).is_err());

        let mut dup_with_lock = defaults.clone();
        dup_with_lock.mic_shortcut = dup_with_lock.lock_shortcut.clone();
        assert!(validate_shortcuts(&dup_with_lock).is_err());

        let mut empty_allowed = defaults;
        empty_allowed.toggle_shortcut.clear();
        empty_allowed.mic_shortcut.clear();
        assert!(validate_shortcuts(&empty_allowed).is_ok());
    }

    #[test]
    fn rejects_reserved_system_and_typing_shortcuts() {
        for bad in ["Ctrl+C", "ctrl+v", "Ctrl+Z", "Ctrl+A", "Ctrl+S", "Alt+F4", "Alt+Tab", "Shift+Tab", "Shift+A", "Shift+k"] {
            assert!(is_forbidden_shortcut(bad), "expected {bad} to be rejected");
        }
        for good in ["Ctrl+Alt+0", "Ctrl+Alt+1", "Ctrl+Alt+2", "Ctrl+Alt+Space", "Ctrl+Shift+M", "F9"] {
            assert!(!is_forbidden_shortcut(good), "expected {good} to be allowed");
        }
        let mut hud = HudSettings {
            toggle_shortcut: "Ctrl+C".into(),
            lock_shortcut: "Alt+F4".into(),
            mic_shortcut: "Shift+A".into(),
            count_shortcut: "Ctrl+V".into(),
            ..HudSettings::default()
        };
        sanitize_shortcuts(&mut hud);
        assert_eq!(hud.toggle_shortcut, "Ctrl+Alt+0");
        assert_eq!(hud.lock_shortcut, "Ctrl+Alt+1");
        assert_eq!(hud.mic_shortcut, "Ctrl+Alt+2");
        assert!(hud.count_shortcut.is_empty());
    }
}

//! Detects active meetings, screen sharing, presentations, or fullscreen apps on Windows
//! so reminders, celebration cards, and sound effects stay quiet while presenting or on calls.

pub const MEETING_PROCESS_NAMES: &[&str] = &[
    "zoom.exe",
    "ms-teams.exe",
    "teams.exe",
    "ciscocollabhost.exe",
    "obs64.exe",
];

/// Pure helper so process matching can be unit-tested on any platform.
pub fn is_meeting_process_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    MEETING_PROCESS_NAMES.iter().any(|&m| lower == m)
}

/// Returns `true` when the user appears to be in a fullscreen app, presentation, or video meeting.
pub fn is_quiet_focus_active() -> bool {
    #[cfg(target_os = "windows")]
    {
        win_impl::is_presentation_or_fullscreen() || win_impl::has_active_meeting_process()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Returns `Some(reason_ar)` when quiet focus mode should silence pop-ups and sounds.
pub fn active_focus_reason() -> Option<&'static str> {
    #[cfg(target_os = "windows")]
    {
        if win_impl::is_presentation_or_fullscreen() {
            return Some("وضع العرض أو ملء الشاشة");
        }
        if win_impl::has_active_meeting_process() {
            return Some("اجتماع نشط");
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::is_meeting_process_name;
    use std::ffi::c_void;
    use std::mem::size_of;

    const QUNS_BUSY: i32 = 2;
    const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;
    const QUNS_PRESENTATION_MODE: i32 = 4;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHQueryUserNotificationState(pquns: *mut i32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> isize;
        fn Process32FirstW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn CloseHandle(h_object: isize) -> i32;
    }

    pub fn is_presentation_or_fullscreen() -> bool {
        let mut state: i32 = 0;
        let hr = unsafe { SHQueryUserNotificationState(&mut state) };
        if hr != 0 {
            return false;
        }
        matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
    }

    pub fn has_active_meeting_process() -> bool {
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap == INVALID_HANDLE_VALUE || snap == 0 {
            return false;
        }
        let mut entry = ProcessEntry32W {
            dw_size: size_of::<ProcessEntry32W>() as u32,
            cnt_usage: 0,
            th32_process_id: 0,
            th32_default_heap_id: 0,
            th32_module_id: 0,
            cnt_threads: 0,
            th32_parent_process_id: 0,
            pc_pri_class_base: 0,
            dw_flags: 0,
            sz_exe_file: [0; 260],
        };
        let mut found = false;
        unsafe {
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let end = entry
                        .sz_exe_file
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.sz_exe_file.len());
                    let name = String::from_utf16_lossy(&entry.sz_exe_file[..end]);
                    if is_meeting_process_name(&name) {
                        found = true;
                        break;
                    }
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap as *mut c_void as isize);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_known_meeting_and_streaming_processes() {
        assert!(is_meeting_process_name("Zoom.exe"));
        assert!(is_meeting_process_name("ms-teams.exe"));
        assert!(is_meeting_process_name("TEAMS.EXE"));
        assert!(is_meeting_process_name("CiscoCollabHost.exe"));
        assert!(is_meeting_process_name("obs64.exe"));
        assert!(!is_meeting_process_name("chrome.exe"));
        assert!(!is_meeting_process_name("code.exe"));
        assert!(!is_meeting_process_name(""));
    }
}

//! Zero-dependency native Windows dialogs and safe shell launchers.

use std::path::{Path, PathBuf};

const ALLOWED_GITHUB_PREFIX: &str = "https://github.com/ahmetbasmaci/TasbeehPlus";

pub fn pick_save_db_path(default_filename: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        win_impl::pick_file(
            default_filename,
            true,
            "TasbeehPlus Backup (*.db)\0*.db\0All Files (*.*)\0*.*\0\0",
            "db",
            "حفظ نسخة احتياطية",
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = default_filename;
        None
    }
}

pub fn pick_open_db_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        win_impl::pick_file(
            "",
            false,
            "TasbeehPlus Backup (*.db)\0*.db\0All Files (*.*)\0*.*\0\0",
            "db",
            "اختيار ملف النسخة الاحتياطية",
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn pick_save_json_path(default_filename: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        win_impl::pick_file(
            default_filename,
            true,
            "TasbeehPlus Sync Bundle (*.json)\0*.json\0All Files (*.*)\0*.*\0\0",
            "json",
            "تصدير حزمة المزامنة",
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = default_filename;
        None
    }
}

pub fn pick_open_json_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        win_impl::pick_file(
            "",
            false,
            "TasbeehPlus Sync Bundle (*.json)\0*.json\0All Files (*.*)\0*.*\0\0",
            "json",
            "استيراد حزمة المزامنة",
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn pick_save_png_path(default_filename: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        win_impl::pick_file(
            default_filename,
            true,
            "PNG Image (*.png)\0*.png\0All Files (*.*)\0*.*\0\0",
            "png",
            "حفظ بطاقة الإنجاز",
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = default_filename;
        None
    }
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| format!("تعذر فتح المجلد: {e}"))?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map_err(|e| format!("تعذر فتح المجلد: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("غير مدعوم على هذا النظام".to_string())
    }
}

pub fn open_github_url(url: &str) -> Result<(), String> {
    if !url.starts_with(ALLOWED_GITHUB_PREFIX) {
        return Err("رابط غير مسموح به.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        win_impl::open_url(url)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("غير مدعوم على هذا النظام".to_string())
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::PathBuf;
    use std::ptr;

    const MAX_PATH_BUF: usize = 32768;
    const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_EXPLORER: u32 = 0x0008_0000;
    const SW_SHOWNORMAL: i32 = 1;

    #[repr(C)]
    pub(super) struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetSaveFileNameW(lpofn: *mut OpenFileNameW) -> i32;
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    fn to_wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn pick_file(
        default_filename: &str,
        save: bool,
        filter_spec: &str,
        default_ext: &str,
        dialog_title: &str,
    ) -> Option<PathBuf> {
        let mut buf = vec![0u16; MAX_PATH_BUF];
        let initial = default_filename.encode_utf16().collect::<Vec<u16>>();
        let copy_len = initial.len().min(MAX_PATH_BUF - 1);
        buf[..copy_len].copy_from_slice(&initial[..copy_len]);

        let filter: Vec<u16> = filter_spec.encode_utf16().collect();
        let def_ext = to_wide(default_ext);
        let title = to_wide(dialog_title);
        let flags = if save {
            OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR
        } else {
            OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR
        };

        let mut ofn = OpenFileNameW {
            l_struct_size: size_of::<OpenFileNameW>() as u32,
            hwnd_owner: ptr::null_mut(),
            h_instance: ptr::null_mut(),
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: buf.as_mut_ptr(),
            n_max_file: buf.len() as u32,
            lpstr_file_title: ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: ptr::null(),
            lpstr_title: title.as_ptr(),
            flags,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: def_ext.as_ptr(),
            l_cust_data: 0,
            lpfn_hook: ptr::null(),
            lp_template_name: ptr::null(),
            pv_reserved: ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };

        let ok = unsafe {
            if save {
                GetSaveFileNameW(&mut ofn)
            } else {
                GetOpenFileNameW(&mut ofn)
            }
        };
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let selected = String::from_utf16_lossy(&buf[..end]);
        if selected.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(selected))
        }
    }

    pub fn open_url(url: &str) -> Result<(), String> {
        let op = to_wide("open");
        let wide_url = to_wide(url);
        let rc = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                op.as_ptr(),
                wide_url.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if rc <= 32 {
            return Err(format!("تعذر فتح الرابط ({rc})"));
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn open_file_name_struct_has_expected_x64_size() {
        if size_of::<*mut c_void>() == 8 {
            assert_eq!(size_of::<OpenFileNameW>(), 152);
        }
    }
}

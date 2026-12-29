//! Registers or removes the Windows login Run entry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`)
//! for installed copies of TasbeehPlus so the app starts automatically when Windows boots.

use std::path::Path;

use crate::config::is_installed_copy;

#[cfg(target_os = "windows")]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(target_os = "windows")]
const META_KEY: &str = r"Software\TasbeehPlus\TasbeehPlus";
#[cfg(target_os = "windows")]
const RUN_VALUE_NAME: &str = "TasbeehPlus";
#[cfg(target_os = "windows")]
const CONFIGURED_VALUE_NAME: &str = "AutoStartConfigured";

/// Formats the quoted executable command line stored in the Windows Run registry key.
pub fn format_run_command(exe_path: &Path) -> String {
    format!("\"{}\" --autostart", exe_path.display())
}

/// Synchronizes Windows startup registration with the saved setting for installed copies only.
/// Dev builds and tests have no `uninstall.exe` beside the binary and never modify the registry.
pub fn sync(enabled: bool) -> Result<(), String> {
    if !is_installed_copy() {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| format!("تعذر تحديد مسار البرنامج: {e}"))?;
    apply(enabled, &exe)
}

#[cfg(target_os = "windows")]
fn apply(enabled: bool, exe_path: &Path) -> Result<(), String> {
    if enabled {
        let cmd = format_run_command(exe_path);
        win_reg::set_string(RUN_KEY, RUN_VALUE_NAME, &cmd)?;
    } else {
        win_reg::delete_value(RUN_KEY, RUN_VALUE_NAME)?;
    }
    win_reg::set_string(META_KEY, CONFIGURED_VALUE_NAME, "1")?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn apply(_enabled: bool, _exe_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
mod win_reg {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr;

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const REG_OPTION_NON_VOLATILE: u32 = 0;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegCreateKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const c_void,
            phk_result: *mut isize,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegOpenKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegSetValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(h_key: isize, lp_value_name: *const u16) -> i32;
        fn RegCloseKey(h_key: isize) -> i32;
    }

    struct RegKey(isize);

    impl Drop for RegKey {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    RegCloseKey(self.0);
                }
            }
        }
    }

    fn to_wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn set_string(sub_key: &str, name: &str, data: &str) -> Result<(), String> {
        let wide_key = to_wide(sub_key);
        let wide_name = to_wide(name);
        let wide_data = to_wide(data);
        let mut handle: isize = 0;

        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide_key.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                ptr::null(),
                &mut handle,
                ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!("تعذر فتح مفتاح بدء التشغيل ({rc})"));
        }
        let _guard = RegKey(handle);

        let byte_len = (wide_data.len() * size_of::<u16>()) as u32;
        let rc = unsafe {
            RegSetValueExW(
                handle,
                wide_name.as_ptr(),
                0,
                REG_SZ,
                wide_data.as_ptr() as *const u8,
                byte_len,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!("تعذر حفظ إعداد بدء التشغيل ({rc})"));
        }
        Ok(())
    }

    pub fn delete_value(sub_key: &str, name: &str) -> Result<(), String> {
        let wide_key = to_wide(sub_key);
        let wide_name = to_wide(name);
        let mut handle: isize = 0;

        let rc = unsafe {
            RegOpenKeyExW(HKEY_CURRENT_USER, wide_key.as_ptr(), 0, KEY_SET_VALUE, &mut handle)
        };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if rc != ERROR_SUCCESS {
            return Err(format!("تعذر فتح مفتاح بدء التشغيل ({rc})"));
        }
        let _guard = RegKey(handle);

        let rc = unsafe { RegDeleteValueW(handle, wide_name.as_ptr()) };
        if rc != ERROR_SUCCESS && rc != ERROR_FILE_NOT_FOUND {
            return Err(format!("تعذر إزالة إعداد بدء التشغيل ({rc})"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_quotes_executable_path() {
        let cmd = format_run_command(Path::new(
            r"C:\Users\Ahmet Basmaci\AppData\Local\TasbeehPlus\tasbeehplus-desktop.exe",
        ));
        assert_eq!(
            cmd,
            r#""C:\Users\Ahmet Basmaci\AppData\Local\TasbeehPlus\tasbeehplus-desktop.exe" --autostart"#
        );
    }

    /// Settings saved by an older version have no such field: startup launches on by default.
    #[test]
    fn launch_on_startup_is_on_unless_turned_off() {
        let read = |json: &str| {
            serde_json::from_str::<crate::domain::AppSettings>(json)
                .unwrap()
                .launch_on_startup
        };
        assert!(read("{}"));
        assert!(!read(r#"{"launchOnStartup":false}"#));
    }
}

//! "Start with Windows" via the per-user Run key (no admin, no plugin).
use crate::win32::*;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "claude-taskbar";

pub fn is_enabled() -> bool {
    let (sub, val) = (wide(RUN), wide(NAME));
    let (mut ty, mut len) = (0u32, 0u32);
    // RRF_RT_REG_SZ = 0x2; null data pointer just asks for the size
    unsafe { RegGetValueW(HKCU, sub.as_ptr(), val.as_ptr(), 0x2, &mut ty, std::ptr::null_mut(), &mut len) == 0 }
}

pub fn set(enabled: bool) -> Result<(), String> {
    let (sub, val) = (wide(RUN), wide(NAME));
    unsafe {
        let mut key = 0isize;
        // KEY_SET_VALUE = 0x2
        let rc = RegCreateKeyExW(HKCU, sub.as_ptr(), 0, std::ptr::null(), 0, 0x2, std::ptr::null(), &mut key, std::ptr::null_mut());
        if rc != 0 { return Err(format!("registry error {rc}")); }
        let rc = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let data = wide(&format!("\"{}\"", exe.display()));
            RegSetValueExW(key, val.as_ptr(), 0, 1, data.as_ptr() as *const u8, (data.len() * 2) as u32) // REG_SZ
        } else {
            let rc = RegDeleteValueW(key, val.as_ptr());
            if rc == 2 { 0 } else { rc } // already absent is fine
        };
        RegCloseKey(key);
        if rc == 0 { Ok(()) } else { Err(format!("registry error {rc}")) }
    }
}

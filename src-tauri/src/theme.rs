//! Taskbar light/dark theme (HKCU Personalize\SystemUsesLightTheme; 0 = dark, 1 = light).
//! This is the taskbar's setting, not the app theme that `prefers-color-scheme` reports.
use crate::win32::*;

pub fn taskbar_is_light() -> bool {
    let (sub, val) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("SystemUsesLightTheme"));
    let (mut data, mut len, mut ty) = (0u32, 4u32, 0u32);
    // HKEY_CURRENT_USER = 0x80000001, RRF_RT_REG_DWORD = 0x10
    let rc = unsafe { RegGetValueW(0x8000_0001u32 as i32 as isize, sub.as_ptr(), val.as_ptr(), 0x10, &mut ty, &mut data as *mut u32 as *mut u8, &mut len) };
    rc == 0 && data == 1
}

//! Measures where the centred taskbar buttons start, so the strip never covers them.
//! UI Automation, on its own thread; the result is read through `left_px()`.
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::time::Duration;
use windows::Win32::{Foundation::HWND, System::Com::*, UI::Accessibility::*};

static LEFT: AtomicI32 = AtomicI32::new(-1);

/// Left edge (physical px) of the left-most taskbar button (Start, search, app buttons), if measured.
pub fn left_px() -> Option<i32> { let v = LEFT.load(SeqCst); (v >= 0).then_some(v) }

fn measure(uia: &IUIAutomation, taskbar: isize) -> Option<i32> {
    unsafe {
        let root = uia.ElementFromHandle(HWND(taskbar as *mut _)).ok()?;
        let all = root.FindAll(TreeScope_Descendants, &uia.CreateTrueCondition().ok()?).ok()?;
        let mut left: Option<i32> = None;
        for i in 0..all.Length().ok()? {
            let Ok(e) = all.GetElement(i) else { continue };
            if e.CurrentControlType().ok()? != UIA_ButtonControlTypeId { continue; }
            if e.CurrentClassName().ok()?.to_string().starts_with("SystemTray") { continue; }
            let r = e.CurrentBoundingRectangle().ok()?;
            if r.right > r.left { left = Some(left.map_or(r.left, |l| l.min(r.left))); }
        }
        left
    }
}

pub fn spawn() {
    std::thread::spawn(|| unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() { return; }
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return };
        loop {
            let tb = crate::win32::taskbar();
            if tb != 0 { LEFT.store(measure(&uia, tb).unwrap_or(-1), SeqCst); }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

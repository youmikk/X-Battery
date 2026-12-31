//! Read the real Windows 10 task-button edge on the background layout thread.
use std::ptr;
use winapi::{
    shared::{
        minwindef::{BOOL, LPARAM},
        windef::HWND as RawWindow,
    },
    um::winuser::{EnumChildWindows, GetClassNameW, GetWindowRect, IsWindowVisible},
};
use windows::{
    core::Interface,
    Win32::{
        Foundation::HWND,
        System::Variant::VARIANT,
        UI::Accessibility::{AccessibleObjectFromWindow, IAccessible},
    },
};

pub(super) fn measure(taskbar: RawWindow) -> Option<i32> {
    unsafe extern "system" fn find(window: RawWindow, data: LPARAM) -> BOOL {
        let mut name = [0u16; 64];
        let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
        if len > 0 && String::from_utf16_lossy(&name[..len as usize]) == "MSTaskListWClass" {
            unsafe {
                *(data as *mut RawWindow) = window;
            }
            return 0;
        }
        1
    }
    unsafe {
        let mut list: RawWindow = ptr::null_mut();
        EnumChildWindows(taskbar, Some(find), (&mut list as *mut RawWindow) as LPARAM);
        if list.is_null() || IsWindowVisible(list) == 0 {
            return None;
        }
        let mut rect = std::mem::zeroed();
        if GetWindowRect(list, &mut rect) == 0 {
            return None;
        }
        let mut raw = ptr::null_mut();
        AccessibleObjectFromWindow(
            HWND(list.cast()),
            (-4i32) as u32,
            &IAccessible::IID,
            &mut raw,
        )
        .ok()?;
        if raw.is_null() {
            return None;
        }
        let accessible = IAccessible::from_raw(raw);
        let count = accessible.accChildCount().ok()?;
        if !(0..=256).contains(&count) {
            return None;
        }
        let mut right = rect.left;
        for index in 1..=count {
            let id = VARIANT::from(index);
            let (object, child) = if let Ok(dispatch) = accessible.get_accChild(&id) {
                (dispatch.cast::<IAccessible>().ok()?, VARIANT::from(0i32))
            } else {
                (accessible.clone(), id)
            };
            let state = object
                .get_accState(&child)
                .ok()
                .and_then(|value| i32::try_from(&value).ok())
                .unwrap_or(0);
            let role = object
                .get_accRole(&child)
                .ok()
                .and_then(|value| i32::try_from(&value).ok());
            if !occupies_button_space(role) {
                continue;
            }
            if state & (0x8000 | 0x10000) != 0 {
                continue;
            }
            let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
            object
                .accLocation(&mut x, &mut y, &mut w, &mut h, &child)
                .ok()?;
            if w > 0
                && h > 0
                && x >= rect.left
                && x + w <= rect.right + 2
                && y < rect.bottom
                && y + h > rect.top
            {
                right = right.max(x + w);
            }
        }
        Some(right)
    }
}

fn occupies_button_space(role: Option<i32>) -> bool {
    // ROLE_SYSTEM_WHITESPACE (0x3b): Explorer exposes an extra empty slot after
    // its last button. It has a valid rectangle and no invisible flag.
    role != Some(0x3b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explorer_trailing_whitespace_is_not_an_application_button() {
        assert!(!occupies_button_space(Some(0x3b)));
        assert!(occupies_button_space(Some(0x2b))); // push button
        assert!(occupies_button_space(Some(0x39))); // grouped applications
        assert!(occupies_button_space(None)); // preserve conservative fallback
    }
}

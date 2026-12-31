//! Fullscreen/transition guard shared by the passive taskbar and desktop surfaces.
//! Geometry is measured from the client area, as in the supplied reference band.
//! Reference-derived fullscreen checks retain PolyForm Noncommercial;
//! see assets/taskbar-icons/LICENSE and NOTICE.

use crate::win32::{Handle, Rect};
use winapi::um::winuser as wu;

/// No foreground owner is a display/desktop transition: leave the passive
/// surfaces alone until Windows has assigned an owner, rather than raising them.
pub(super) fn foreground_unsettled() -> bool {
    unsafe { wu::GetForegroundWindow().is_null() }
}

pub(super) fn surface_paused(bounds: Rect) -> bool {
    unsafe {
        let foreground = wu::GetForegroundWindow();
        if foreground.is_null() { return true; }
        let mut process = 0;
        wu::GetWindowThreadProcessId(foreground, &mut process);
        if process == super::GetCurrentProcessId() || desktop_window(foreground as _) {
            return false;
        }
        if wu::IsWindowVisible(foreground) == 0 || wu::IsIconic(foreground) != 0 {
            return false;
        }
        if client_covers(foreground as _, bounds) { return true; }
        let rect = winapi::shared::windef::RECT {
            left: bounds.left, top: bounds.top, right: bounds.right, bottom: bounds.bottom,
        };
        let monitor = wu::MonitorFromRect(&rect, wu::MONITOR_DEFAULTTONEAREST);
        let same_monitor = !monitor.is_null()
            && wu::MonitorFromWindow(foreground, wu::MONITOR_DEFAULTTONULL) == monitor;
        // Exclusive D3D may have a small/hidden render client. The Shell signal
        // belongs only to the foreground monitor, not every connected display.
        same_monitor && exclusive_fullscreen(true,
            windows::Win32::UI::Shell::SHQueryUserNotificationState().ok())
    }
}

fn exclusive_fullscreen(same_monitor: bool,
    state: Option<windows::Win32::UI::Shell::QUERY_USER_NOTIFICATION_STATE>) -> bool {
    same_monitor && state == Some(windows::Win32::UI::Shell::QUNS_RUNNING_D3D_FULL_SCREEN)
}

fn desktop_window(window: Handle) -> bool {
    unsafe {
        let root = wu::GetAncestor(window as _, wu::GA_ROOT);
        if root.is_null() { return false; }
        root == wu::GetShellWindow() || root == wu::GetDesktopWindow()
            || super::is_desktop_host(&super::window_class_name(root as _))
    }
}

fn client_covers(window: Handle, bounds: Rect) -> bool {
    unsafe {
        let window = window as _;
        let style = wu::GetWindowLongW(window, wu::GWL_STYLE) as u32;
        if wu::IsZoomed(window) != 0 && style & wu::WS_CAPTION == wu::WS_CAPTION {
            return false;
        }
        let mut rect: winapi::shared::windef::RECT = std::mem::zeroed();
        if wu::GetClientRect(window, &mut rect) == 0 { return false; }
        let mut top = winapi::shared::windef::POINT { x: rect.left, y: rect.top };
        let mut bottom = winapi::shared::windef::POINT { x: rect.right, y: rect.bottom };
        if wu::ClientToScreen(window, &mut top) == 0 || wu::ClientToScreen(window, &mut bottom) == 0 {
            return false;
        }
        client_bounds_cover(Rect::new(top.x.min(bottom.x), top.y, top.x.max(bottom.x), bottom.y), bounds)
    }
}

fn client_bounds_cover(client: Rect, monitor: Rect) -> bool {
    monitor.right > monitor.left && monitor.bottom > monitor.top
        && client.left <= monitor.left + 1 && client.top <= monitor.top + 1
        && client.right >= monitor.right - 1 && client.bottom >= monitor.bottom - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win10_desktop_icon_children_are_not_mistaken_for_fullscreen_games() {
        unsafe {
            let module = crate::win32::GetModuleHandleW(std::ptr::null()) as _;
            for class in ["WorkerW", "Progman"] {
                let name = crate::win32::to_wide(class);
                let mut wc: wu::WNDCLASSW = std::mem::zeroed();
                wc.lpfnWndProc = Some(wu::DefWindowProcW);
                wc.hInstance = module;
                wc.lpszClassName = name.as_ptr();
                let registered = wu::RegisterClassW(&wc) != 0;
                let root = wu::CreateWindowExW(wu::WS_EX_NOACTIVATE, name.as_ptr(), std::ptr::null(),
                    wu::WS_POPUP, -10000, -10000, 1920, 1080, std::ptr::null_mut(), std::ptr::null_mut(),
                    module, std::ptr::null_mut());
                assert!(!root.is_null());
                let child = wu::CreateWindowExW(0, crate::win32::to_wide("STATIC").as_ptr(),
                    std::ptr::null(), wu::WS_CHILD, 0, 0, 1920, 1080,
                    root, std::ptr::null_mut(), module, std::ptr::null_mut());
                assert!(!child.is_null());
                assert!(desktop_window(root as _));
                assert!(desktop_window(child as _));
                wu::DestroyWindow(root);
                if registered { wu::UnregisterClassW(name.as_ptr(), module); }
            }
        }
    }

    #[test]
    fn exclusive_d3d_signal_is_limited_to_the_foreground_monitor() {
        use windows::Win32::UI::Shell::*;
        assert!(exclusive_fullscreen(true, Some(QUNS_RUNNING_D3D_FULL_SCREEN)));
        assert!(!exclusive_fullscreen(false, Some(QUNS_RUNNING_D3D_FULL_SCREEN)));
        assert!(!exclusive_fullscreen(true, Some(QUNS_ACCEPTS_NOTIFICATIONS)));
        assert!(!exclusive_fullscreen(true, None));
    }

    #[test]
    fn client_bounds_allow_dpi_rounding_but_not_a_windowed_game_or_other_display() {
        let display = Rect::new(-1920, 0, 0, 1080);
        assert!(client_bounds_cover(display, display));
        assert!(client_bounds_cover(Rect::new(-1919, 1, -1, 1079), display));
        assert!(!client_bounds_cover(Rect::new(-1900, 20, -20, 1060), display));
        assert!(!client_bounds_cover(Rect::new(0, 0, 1920, 1080), display));
        assert!(!client_bounds_cover(display, Rect::default()));
    }

    #[test]
    fn native_fullscreen_test_measures_client_instead_of_decorated_outer_bounds() {
        unsafe {
            let class = crate::win32::to_wide("STATIC");
            let window = wu::CreateWindowExW(wu::WS_EX_NOACTIVATE | wu::WS_EX_TOOLWINDOW,
                class.as_ptr(), std::ptr::null(), wu::WS_POPUP, -10000, -10000, 800, 600,
                std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            assert!(!window.is_null());
            struct Owned(winapi::shared::windef::HWND);
            impl Drop for Owned { fn drop(&mut self) { unsafe { wu::DestroyWindow(self.0); } } }
            let _owned = Owned(window);
            let bounds = Rect::new(-10000, -10000, -9200, -9400);
            assert!(client_covers(window as _, bounds));
            wu::SetWindowLongW(window, wu::GWL_STYLE, (wu::WS_OVERLAPPEDWINDOW) as i32);
            wu::SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0,
                wu::SWP_NOMOVE | wu::SWP_NOSIZE | wu::SWP_NOZORDER | wu::SWP_NOACTIVATE | wu::SWP_FRAMECHANGED);
            assert!(!client_covers(window as _, bounds));
        }
    }
}

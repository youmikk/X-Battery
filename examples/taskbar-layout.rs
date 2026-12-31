#[path = "../src/taskbar_widget/legacy_layout.rs"]
mod legacy_layout;
fn main() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    unsafe {
        winapi::um::winuser::SetProcessDPIAware();
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let name: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let bar = winapi::um::winuser::FindWindowW(name.as_ptr(), std::ptr::null());
        println!("taskbar={bar:p} task_button_right={:?}", legacy_layout::measure(bar));
        if initialized { CoUninitialize(); }
    }
}

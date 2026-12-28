use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

fn borderless(index: i32, style: u32) -> u32 {
    match index {
        GWL_STYLE => (style & !WS_CAPTION) | WS_POPUP,
        GWL_EXSTYLE => style & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE),
        _ => style,
    }
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    unsafe {
        match msg {
            WM_STYLECHANGING if l != 0 && matches!(w as i32, GWL_STYLE | GWL_EXSTYLE) => {
                let style = &mut *(l as *mut STYLESTRUCT);
                style.styleNew = borderless(w as i32, style.styleNew);
            }
            WM_NCPAINT => return 0,
            WM_ERASEBKGND => return 1,
            WM_NCACTIVATE => return DefSubclassProc(hwnd, msg, w, -1),
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(frame_proc), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub fn install(window: &Window) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return;
    };
    let hwnd = raw.hwnd.get() as HWND;
    unsafe {
        SetWindowSubclass(hwnd, Some(frame_proc), 1, 0);
        for index in [GWL_STYLE, GWL_EXSTYLE] {
            let style = GetWindowLongW(hwnd, index) as u32;
            let new = borderless(index, style);
            if style != new {
                SetWindowLongW(hwnd, index, new as i32);
            }
        }
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED
                | SWP_NOACTIVATE
                | SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOOWNERZORDER,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caption_stays_off_without_losing_resize_or_maximize() {
        let base = WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME | WS_VISIBLE;
        for extra in [0, WS_MINIMIZE, WS_MAXIMIZE, WS_DISABLED] {
            let style = borderless(GWL_STYLE, base | extra | WS_CAPTION);
            assert_eq!(style, base | extra | WS_POPUP);
            assert_eq!(borderless(GWL_STYLE, style | WS_CAPTION), style);
        }
        let ext = WS_EX_TOPMOST | WS_EX_APPWINDOW;
        assert_eq!(borderless(GWL_EXSTYLE, ext | WS_EX_WINDOWEDGE), ext);
    }
}

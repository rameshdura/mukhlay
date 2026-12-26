/// Returns the best screen position (in physical pixels) just below the active text caret,
/// falling back to the mouse cursor or foreground window bottom-center.
#[cfg(windows)]
pub fn get_pill_anchor_physical(pill_w_px: i32, pill_h_px: i32) -> (i32, i32) {
    win_impl::get_pill_anchor_physical(pill_w_px, pill_h_px)
}

#[cfg(not(windows))]
pub fn get_pill_anchor_physical(_pill_w_px: i32, _pill_h_px: i32) -> (i32, i32) {
    // TODO(macos): Query AXUIElement focused caret bounds or CGEvent mouse location.
    (400, 400)
}

#[cfg(windows)]
mod win_impl {
    use std::mem::size_of;
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect, GUITHREADINFO,
    };

    pub fn get_pill_anchor_physical(pill_w_px: i32, pill_h_px: i32) -> (i32, i32) {
        let raw_pt = try_caret_bottom_left()
            .or_else(try_mouse_pos)
            .or_else(try_foreground_bottom_center)
            .unwrap_or((400, 400));

        let x = raw_pt.0 - pill_w_px / 2;
        let y = raw_pt.1 + 10;
        clamp_to_monitor(x, y, pill_w_px, pill_h_px)
    }

    fn try_caret_bottom_left() -> Option<(i32, i32)> {
        unsafe {
            let mut gui = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(0, &mut gui).is_ok() && !gui.hwndCaret.0.is_null() {
                let rc = gui.rcCaret;
                if rc.right > rc.left || rc.bottom > rc.top {
                    let mut pt = POINT {
                        x: (rc.left + rc.right) / 2,
                        y: rc.bottom,
                    };
                    if ClientToScreen(gui.hwndCaret, &mut pt).as_bool() {
                        return Some((pt.x, pt.y));
                    }
                }
            }
        }
        None
    }

    fn try_mouse_pos() -> Option<(i32, i32)> {
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                return Some((pt.x, pt.y + 12));
            }
        }
        None
    }

    fn try_foreground_bottom_center() -> Option<(i32, i32)> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if !hwnd.0.is_null() {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_ok() {
                    return Some(((rect.left + rect.right) / 2, rect.bottom - 80));
                }
            }
        }
        None
    }

    fn clamp_to_monitor(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
        unsafe {
            let pt = POINT { x, y };
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut info).as_bool() {
                let work = info.rcWork;
                let cx = x.clamp(work.left + 8, (work.right - w - 8).max(work.left + 8));
                let cy = y.clamp(work.top + 8, (work.bottom - h - 8).max(work.top + 8));
                return (cx, cy);
            }
        }
        (x, y)
    }
}

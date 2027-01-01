use crate::model::{MonitorInfo, SourceList, WindowInfo};

#[derive(Debug, Clone)]
pub struct MonitorEntry {
    pub hmon: isize,
    pub info: MonitorInfo,
}

#[cfg(not(windows))]
pub fn enumerate_monitors() -> Vec<MonitorEntry> {
    Vec::new()
}

#[cfg(windows)]
pub fn enumerate_monitors() -> Vec<MonitorEntry> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT, TRUE};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };

    struct Ctx {
        list: Vec<MonitorEntry>,
    }
    let mut ctx = Ctx { list: Vec::new() };

    unsafe extern "system" fn cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let ctx = &mut *(data.0 as *mut Ctx);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let ok = GetMonitorInfoW(hmon, &mut mi.monitorInfo as *mut _).as_bool();
        let mut device = String::new();
        if ok {
            let end = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
            device = String::from_utf16_lossy(&mi.szDevice[..end]);
        }
        let rc = mi.monitorInfo.rcMonitor;
        let idx = ctx.list.len() as u32 + 1;
        let primary = (mi.monitorInfo.dwFlags & 1) != 0;
        ctx.list.push(MonitorEntry {
            hmon: hmon.0 as isize,
            info: MonitorInfo {
                index: idx,
                name: format!("显示器 {}", idx),
                device,
                width: rc.right - rc.left,
                height: rc.bottom - rc.top,
                x: rc.left,
                y: rc.top,
                primary,
            },
        });
        TRUE
    }

    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.list
}

#[cfg(windows)]
fn process_name(pid: u32) -> String {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => h,
            Err(_) => return String::new(),
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if res.is_ok() {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
        } else {
            String::new()
        }
    }
}

#[cfg(windows)]
pub fn enumerate_windows() -> Vec<WindowInfo> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    struct Ctx {
        list: Vec<WindowInfo>,
    }
    let mut ctx = Ctx { list: Vec::new() };

    unsafe extern "system" fn cb(hwnd: HWND, data: LPARAM) -> windows::core::BOOL {
        let ctx = &mut *(data.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() {
            return true.into();
        }
        if IsIconic(hwnd).as_bool() {
            return true.into();
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW.0 as u32) != 0 {
            return true.into();
        }
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return true.into();
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return true.into();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let n = GetWindowTextW(hwnd, &mut buf);
        if n <= 0 {
            return true.into();
        }
        let title = String::from_utf16_lossy(&buf[..n as usize]).trim().to_string();
        if title.is_empty()
            || title == "Program Manager"
            || title == "Windows 输入体验"
            || title == "Windows Input Experience"
        {
            return true.into();
        }
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err() {
            return true.into();
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < 160 || h < 120 {
            return true.into();
        }
        if ctx.list.len() >= 60 {
            return true.into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let short_title: String = title.chars().take(70).collect();
        ctx.list.push(WindowInfo {
            hwnd: hwnd.0 as i64,
            title: short_title,
            process: if pid != 0 { process_name(pid) } else { String::new() },
            width: w,
            height: h,
        });
        true.into()
    }

    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.list
}

#[cfg(windows)]
pub fn list_sources() -> SourceList {
    let monitors = enumerate_monitors().into_iter().map(|m| m.info).collect();
    let windows = enumerate_windows();
    SourceList { monitors, windows }
}

#[cfg(not(windows))]
pub fn list_sources() -> SourceList {
    SourceList { monitors: vec![], windows: vec![] }
}

/// 返回窗口的屏幕矩形 (x, y, width, height)，单位为物理像素。
#[cfg(windows)]
pub fn window_rect(hwnd: i64) -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    unsafe {
        let h = HWND(hwnd as *mut std::ffi::c_void);
        let mut rc = RECT::default();
        GetWindowRect(h, &mut rc).ok()?;
        let w = rc.right - rc.left;
        let hgt = rc.bottom - rc.top;
        if w <= 0 || hgt <= 0 {
            return None;
        }
        Some((rc.left, rc.top, w, hgt))
    }
}

#[cfg(not(windows))]
pub fn window_rect(_hwnd: i64) -> Option<(i32, i32, i32, i32)> {
    None
}
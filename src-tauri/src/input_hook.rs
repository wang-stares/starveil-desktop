use crate::model::{ClickEvent, Marker, RecordingEvent};
use parking_lot::Mutex;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub struct HookData {
    pub region: (f64, f64, f64, f64),
    pub start: Instant,
    pub pause_acc: Duration,
    pub pause_started: Option<Instant>,
    pub clicks: Vec<ClickEvent>,
    pub markers: Vec<Marker>,
}

impl HookData {
    pub fn new(region: (f64, f64, f64, f64)) -> Self {
        Self {
            region,
            start: Instant::now(),
            pause_acc: Duration::ZERO,
            pause_started: None,
            clicks: Vec::new(),
            markers: Vec::new(),
        }
    }

    /// 录制进行中的有效时间（暂停期间不计时）。
    pub fn active_t(&self) -> f64 {
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.start);
        let mut paused = self.pause_acc;
        if let Some(ps) = self.pause_started {
            paused += now.saturating_duration_since(ps);
        }
        elapsed.saturating_sub(paused).as_secs_f64()
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused {
            if self.pause_started.is_none() {
                self.pause_started = Some(Instant::now());
            }
        } else if let Some(ps) = self.pause_started.take() {
            self.pause_acc += Instant::now().saturating_duration_since(ps);
        }
    }
}

struct HookCtx {
    data: Arc<Mutex<HookData>>,
    app: AppHandle,
}

static HOOK_CTX: OnceLock<std::sync::Mutex<Option<HookCtx>>> = OnceLock::new();

fn ctx_cell() -> &'static std::sync::Mutex<Option<HookCtx>> {
    HOOK_CTX.get_or_init(|| std::sync::Mutex::new(None))
}

pub struct HookHandle {
    data: Arc<Mutex<HookData>>,
    thread_id: Option<u32>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl HookHandle {
    pub fn data(&self) -> Arc<Mutex<HookData>> {
        self.data.clone()
    }

    pub fn stop(mut self) {
        if let Some(cell) = HOOK_CTX.get() {
            if let Ok(mut guard) = cell.lock() {
                *guard = None;
            }
        }
        #[cfg(windows)]
        if let Some(tid) = self.thread_id.take() {
            unsafe {
                
                use windows::Win32::Foundation::{LPARAM, WPARAM};
                use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// 安装低级鼠标钩子，记录点击（屏幕坐标归一化到捕获区域）。
#[cfg(windows)]
pub fn install(app: &AppHandle, data: Arc<Mutex<HookData>>) -> Result<HookHandle, String> {
    
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
        MSG, WH_MOUSE_LL,
    };

    {
        let mut guard = ctx_cell().lock().map_err(|_| "hook state poisoned".to_string())?;
        *guard = Some(HookCtx { data: data.clone(), app: app.clone() });
    }

    let (tx, rx) = std::sync::mpsc::channel::<Result<u32, String>>();
    let join = std::thread::Builder::new()
        .name("starveil-mouse-hook".into())
        .spawn(move || unsafe {
            let hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(ll_proc), None, 0) {
                Ok(h) => h,
                Err(e) => {
                    let _ = tx.send(Err(format!("无法安装鼠标钩子: {e}")));
                    return;
                }
            };
            let _ = tx.send(Ok(GetCurrentThreadId()));
            let mut msg = MSG::default();
            loop {
                let r = GetMessageW(&mut msg, None, 0, 0).0;
                if r <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
        })
        .map_err(|e| format!("无法启动钩子线程: {e}"))?;

    match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(tid)) => Ok(HookHandle { data, thread_id: Some(tid), join: Some(join) }),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("鼠标钩子启动超时".into()),
    }
}

#[cfg(windows)]
unsafe extern "system" fn ll_proc(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, MSLLHOOKSTRUCT, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN,
    };
    if code >= 0 {
        let msg = wparam.0 as u32;
        let button = match msg {
            WM_LBUTTONDOWN => Some("left"),
            WM_RBUTTONDOWN => Some("right"),
            WM_MBUTTONDOWN => Some("middle"),
            _ => None,
        };
        if let Some(btn) = button {
            if let Ok(cell) = ctx_cell().lock() {
                let ctx = cell.as_ref().map(|c| (c.data.clone(), c.app.clone()));
                drop(cell);
                if let Some((data, app)) = ctx {
                    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                    let px = info.pt.x as f64;
                    let py = info.pt.y as f64;
                    let mut d = data.lock();
                    if d.pause_started.is_none() {
                        let (rx, ry, rw, rh) = d.region;
                        let nx = ((px - rx) / rw.max(1.0)).clamp(0.0, 1.0);
                        let ny = ((py - ry) / rh.max(1.0)).clamp(0.0, 1.0);
                        let t = d.active_t().max(0.0);
                        d.clicks.push(ClickEvent {
                            id: format!("clk_{}", uuid::Uuid::new_v4().simple()),
                            t,
                            x: nx,
                            y: ny,
                            button: btn.to_string(),
                            enabled: true,
                            asset_index: 0,
                        });
                        let count = d.clicks.len();
                        drop(d);
                        let _ = app.emit(
                            "recording:event",
                            RecordingEvent {
                                kind: "click".into(),
                                count: Some(count),
                                t: Some(t),
                                message: None,
                                paused: None,
                            },
                        );
                    }
                }
            }
        }
    }
    let _ = WM_LBUTTONDOWN;
    let _ = WM_RBUTTONDOWN;
    let _ = WM_MBUTTONDOWN;
    CallNextHookEx(None, code, wparam, lparam)
}

#[cfg(not(windows))]
pub fn install(_app: &AppHandle, data: Arc<Mutex<HookData>>) -> Result<HookHandle, String> {
    Ok(HookHandle { data, thread_id: None, join: None })
}

/// 在录制中打一个标记。
pub fn add_marker(data: &Arc<Mutex<HookData>>, app: &AppHandle) {
    let mut d = data.lock();
    let t = if d.pause_started.is_some() {
        // 暂停时按暂停时刻计时
        let paused_at = d.pause_started.unwrap();
        let elapsed = paused_at.saturating_duration_since(d.start);
        elapsed.saturating_sub(d.pause_acc).as_secs_f64()
    } else {
        d.active_t()
    };
    let t = t.max(0.0);
    d.markers.push(Marker { id: format!("mrk_{}", uuid::Uuid::new_v4().simple()), t, label: None });
    drop(d);
    let _ = app.emit(
        "recording:event",
        RecordingEvent { kind: "marker".into(), count: None, t: Some(t), message: None, paused: None },
    );
}

pub fn notify_paused(app: &AppHandle, paused: bool, t: Option<f64>) {
    let _ = app.emit(
        "recording:event",
        RecordingEvent { kind: "paused".into(), count: None, t, message: None, paused: Some(paused) },
    );
}

pub fn notify_error(app: &AppHandle, message: String) {
    let _ = app.emit(
        "recording:event",
        RecordingEvent { kind: "error".into(), count: None, t: None, message: Some(message), paused: None },
    );
}

pub fn notify_state(app: &AppHandle, message: &str) {
    let _ = app.emit(
        "recording:event",
        RecordingEvent { kind: "state".into(), count: None, t: None, message: Some(message.into()), paused: None },
    );
}

#[allow(dead_code)]
pub type ClickList = Vec<ClickEvent>;
#[allow(dead_code)]
pub type MarkerList = Vec<Marker>;
#[allow(dead_code)]
pub type LResult = windows::Win32::Foundation::LRESULT;
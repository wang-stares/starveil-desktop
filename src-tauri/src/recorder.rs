use crate::audio::AudioSession;
use crate::ffmpeg::{command, ffmpeg_or_err};
use crate::input_hook::{self, HookData, HookHandle};
use crate::model::*;
use parking_lot::Mutex;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(windows)]
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
#[cfg(windows)]
use windows_capture::capture::CaptureControl;
#[cfg(windows)]
use windows_capture::frame::Frame;
#[cfg(windows)]
use windows_capture::graphics_capture_api::InternalCaptureControl;
#[cfg(windows)]
use windows_capture::monitor::Monitor;
#[cfg(windows)]
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
#[cfg(windows)]
use windows_capture::window::Window;

#[cfg(windows)]
mod win_timer {
    #[link(name = "winmm")]
    extern "system" {
        fn timeBeginPeriod(period: u32) -> u32;
        fn timeEndPeriod(period: u32) -> u32;
    }

    /// 录制期间把 Windows 定时器精度降到 1ms，让 120/240 fps 的定速线程不被默认 15.6ms 粒度拖慢。
    pub struct TimerResolution;

    impl TimerResolution {
        pub fn begin() -> Self {
            unsafe {
                timeBeginPeriod(1);
            }
            Self
        }
    }

    impl Drop for TimerResolution {
        fn drop(&mut self) {
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
}

/// 等到下一个写帧时刻：先粗睡，最后不到 0.5ms 用自旋对齐，避免高帧率下 sleep 过冲丢节奏。
fn wait_until(deadline: Instant) {
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let remain = deadline - now;
        if remain > Duration::from_micros(500) {
            thread::sleep(remain - Duration::from_micros(500));
        } else {
            std::hint::spin_loop();
        }
    }
}

pub struct FrameData {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

pub struct FrameSink {
    latest: Mutex<Option<FrameData>>,
    pub stopping: AtomicBool,
    pub closed: AtomicBool,
    pub frames_written: AtomicU64,
    pub dims: Mutex<(u32, u32)>,
}

impl FrameSink {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            latest: Mutex::new(None),
            stopping: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            frames_written: AtomicU64::new(0),
            dims: Mutex::new((0, 0)),
        })
    }
}

#[cfg(windows)]
pub type RecorderError = Box<dyn std::error::Error + Send + Sync>;

#[cfg(windows)]
pub struct Recorder {
    sink: Arc<FrameSink>,
    scratch: Vec<u8>,
}

#[cfg(windows)]
impl GraphicsCaptureApiHandler for Recorder {
    type Flags = Arc<FrameSink>;
    type Error = RecorderError;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self { sink: ctx.flags, scratch: Vec::new() })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let w = frame.width();
        let h = frame.height();
        if w == 0 || h == 0 {
            return Ok(());
        }
        let buffer = frame.buffer()?;
        let pixels = buffer.as_nopadding_buffer(&mut self.scratch);
        let mut latest = self.sink.latest.lock();
        *latest = Some(FrameData { w, h, data: pixels.to_vec() });
        *self.sink.dims.lock() = (w, h);
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        self.sink.closed.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(windows)]
type CaptureHandle = CaptureControl<Recorder, RecorderError>;
#[cfg(not(windows))]
type CaptureHandle = ();

pub struct RecordingSession {
    pub project_id: String,
    pub dir: PathBuf,
    pub title: String,
    pub target_label: String,
    pub res_label: String,
    pub fps: u32,
    pub mic: bool,
    pub system_audio: bool,
    pub crf: u32,
    pub paused: Arc<AtomicBool>,
    sink: Arc<FrameSink>,
    pacer: Option<JoinHandle<()>>,
    capture: Option<CaptureHandle>,
    #[cfg(windows)]
    _timer: win_timer::TimerResolution,
    hook: Option<HookHandle>,
    data: Arc<Mutex<HookData>>,
    audio: Option<AudioSession>,
    ffmpeg: PathBuf,
}

fn project_dir(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let base = app.path().app_data_dir().map_err(|e| format!("无法定位数据目录: {e}"))?;
    Ok(base.join("projects").join(id))
}

/// 启动一次录制：WGC 抓帧 → 定速写入 FFmpeg → raw.mp4；同时录制音频、安装鼠标钩子。
pub fn start_recording(app: &AppHandle, req: &RecordRequest) -> Result<RecordingSession, String> {
    let ffmpeg = ffmpeg_or_err(app)?;
    #[cfg(windows)]
    let timer = win_timer::TimerResolution::begin();
    let id = format!("prj_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let dir = project_dir(app, &id)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建工程目录: {e}"))?;

    let fps = req.fps.clamp(15, 240);
    let x264_preset = if fps >= 180 {
        "ultrafast"
    } else if fps >= 100 {
        "superfast"
    } else {
        "veryfast"
    };
    let crf = req.crf.clamp(10, 32);

    // 计算捕获区域（物理像素）
    let region: (i32, i32, i32, i32);
    #[cfg(windows)]
    let mut monitor_item: Option<Monitor> = None;
    #[cfg(windows)]
    let mut window_item: Option<Window> = None;

    if req.kind == "window" {
        let hwnd = req.hwnd.ok_or_else(|| "没有选择要录制的窗口".to_string())?;
        let r = crate::sources::window_rect(hwnd).ok_or_else(|| "目标窗口当前不可用".to_string())?;
        region = r;
        #[cfg(windows)]
        {
            window_item = Some(Window::from_raw_hwnd(hwnd as *mut std::ffi::c_void));
        }
    } else {
        let monitors = crate::sources::enumerate_monitors();
        let want = req.monitor_index.unwrap_or(1);
        let entry = monitors
            .iter()
            .find(|m| m.info.index == want)
            .or_else(|| monitors.first())
            .ok_or_else(|| "没有检测到可录制的显示器".to_string())?;
        region = (entry.info.x, entry.info.y, entry.info.width, entry.info.height);
        #[cfg(windows)]
        {
            monitor_item = Some(Monitor::from_raw_hmonitor(entry.hmon as *mut std::ffi::c_void));
        }
    }

    let paused = Arc::new(AtomicBool::new(false));
    let sink = FrameSink::new();
    let raw_path = dir.join("raw.mp4");

    // 定速写入线程：按 fps 取最新一帧写入 ffmpeg 管道，静止画面自动重复上一帧
    let pacer = {
        let sink = sink.clone();
        let paused = paused.clone();
        let raw_path = raw_path.clone();
        let ffmpeg = ffmpeg.clone();
        thread::Builder::new()
            .name("starveil-pacer".into())
            .spawn(move || {
                let mut child: Option<Child> = None;
                let mut last_frame: Option<FrameData> = None;
                let interval = Duration::from_secs_f64(1.0 / fps as f64);
                let mut next_tick = Instant::now();
                loop {
                    if let Some(f) = sink.latest.lock().take() {
                        last_frame = Some(f);
                    }
                    if child.is_none() {
                        if let Some(f) = last_frame.as_ref() {
                            let mut cmd = command(&ffmpeg);
                            cmd.args([
                                "-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt",
                                "rgba", "-s", &format!("{}x{}", f.w, f.h), "-r", &fps.to_string(), "-i",
                                "pipe:0", "-an", "-c:v", "libx264", "-preset", x264_preset, "-crf",
                                &crf.to_string(), "-pix_fmt", "yuv420p", "-movflags", "+faststart",
                            ])
                            .arg(&raw_path)
                            .stdin(Stdio::piped())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null());
                            match cmd.spawn() {
                                Ok(c) => child = Some(c),
                                Err(e) => eprintln!("[starveil] 启动编码器失败: {e}"),
                            }
                        }
                    }
                    if let (Some(ch), Some(f)) = (child.as_mut(), last_frame.as_ref()) {
                        if !paused.load(Ordering::Relaxed) {
                            if let Some(stdin) = ch.stdin.as_mut() {
                                if stdin.write_all(&f.data).is_ok() {
                                    sink.frames_written.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }
                    }
                    if sink.stopping.load(Ordering::Relaxed) {
                        break;
                    }
                    next_tick += interval;
                    let now = Instant::now();
                    if next_tick > now {
                        wait_until(next_tick);
                    } else if now.saturating_duration_since(next_tick) > Duration::from_millis(400) {
                        next_tick = now;
                    }
                }
                if let Some(mut ch) = child {
                    drop(ch.stdin.take());
                    let _ = ch.wait();
                }
            })
            .map_err(|e| format!("无法启动录制线程: {e}"))?
    };

    // 启动 WGC 捕获
    #[cfg(windows)]
    let capture = {
        // 捕获更新间隔按半帧设置并至少 1ms；240 fps 时为 2ms，不会被旧的 6ms 下限压回约 166 fps。
        let interval = Duration::from_millis(((500 / fps.max(1)) as u64).max(1));
        let res: Result<CaptureHandle, String> = if let Some(mon) = monitor_item.take() {
            let settings = Settings::new(
                mon,
                CursorCaptureSettings::Default,
                DrawBorderSettings::WithoutBorder,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Custom(interval),
                DirtyRegionSettings::Default,
                ColorFormat::Rgba8,
                sink.clone(),
            );
            Recorder::start_free_threaded(settings)
                .map_err(|e| format!("无法开始屏幕捕获: {e}"))
        } else if let Some(win) = window_item.take() {
            let settings = Settings::new(
                win,
                CursorCaptureSettings::Default,
                DrawBorderSettings::WithoutBorder,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Custom(interval),
                DirtyRegionSettings::Default,
                ColorFormat::Rgba8,
                sink.clone(),
            );
            Recorder::start_free_threaded(settings)
                .map_err(|e| format!("无法开始窗口捕获: {e}"))
        } else {
            Err("没有可捕获的目标".into())
        };
        match res {
            Ok(c) => Some(c),
            Err(e) => {
                sink.stopping.store(true, Ordering::SeqCst);
                let _ = pacer.join();
                let _ = std::fs::remove_dir_all(&dir);
                return Err(e);
            }
        }
    };
    #[cfg(not(windows))]
    let capture: Option<CaptureHandle> = {
        let _ = &pacer;
        return Err("录制仅支持 Windows".into());
    };

    let audio = if req.mic || req.system_audio {
        Some(AudioSession::start(&dir, req.mic, req.system_audio))
    } else {
        None
    };

    let data = Arc::new(Mutex::new(HookData::new((
        region.0 as f64,
        region.1 as f64,
        region.2 as f64,
        region.3 as f64,
    ))));
    let hook = if req.clicks {
        match input_hook::install(app, data.clone()) {
            Ok(h) => Some(h),
            Err(e) => {
                input_hook::notify_error(app, format!("点击记录不可用：{e}"));
                None
            }
        }
    } else {
        None
    };

    input_hook::notify_state(app, "recording");

    Ok(RecordingSession {
        project_id: id,
        dir,
        title: req.title.clone(),
        target_label: req.target_label.clone(),
        res_label: req.res_label.clone(),
        fps,
        mic: req.mic,
        system_audio: req.system_audio,
        crf,
        paused,
        sink,
        pacer: Some(pacer),
        capture,
        #[cfg(windows)]
        _timer: timer,
        hook,
        data,
        audio,
        ffmpeg,
    })
}

/// 当前录制状态快照：以录制线程与点击钩子的真实数据为准，供悬浮岛轮询。
pub fn snapshot(session: &RecordingSession) -> RecordingSnapshot {
    let d = session.data.lock();
    RecordingSnapshot {
        elapsed: d.active_t().max(0.0),
        paused: session.paused.load(Ordering::Relaxed),
        clicks: d.clicks.len(),
        markers: d.markers.len(),
        title: session.title.clone(),
        target_label: session.target_label.clone(),
        res_label: session.res_label.clone(),
        fps: session.fps,
        mic: session.mic,
        system_audio: session.system_audio,
    }
}

pub fn pause_recording(app: &AppHandle, session: &RecordingSession, paused: bool) {
    session.paused.store(paused, Ordering::SeqCst);
    let t = {
        let mut d = session.data.lock();
        d.set_paused(paused);
        d.active_t()
    };
    input_hook::notify_paused(app, paused, Some(t));
}

pub fn add_marker(app: &AppHandle, session: &RecordingSession) {
    input_hook::add_marker(&session.data, app);
}

/// 结束录制并合成最终工程：等待画面、合并音频、写入 project.json。
pub fn stop_recording(app: &AppHandle, mut session: RecordingSession) -> Result<Project, String> {
    if let Some(hook) = session.hook.take() {
        // 先把钩子的数据取出来再卸载
        let _ = hook.data();
        hook.stop();
    }
    #[cfg(windows)]
    if let Some(ctrl) = session.capture.take() {
        let _ = ctrl.stop();
    }
    session.sink.stopping.store(true, Ordering::SeqCst);
    if let Some(p) = session.pacer.take() {
        let _ = p.join();
    }

    let frames = session.sink.frames_written.load(Ordering::Relaxed);
    let (cw, ch) = *session.sink.dims.lock();
    let duration = (frames as f64 / session.fps as f64).max(0.05);

    let raw_path = session.dir.join("raw.mp4");
    if frames < 2 || !raw_path.is_file() {
        let audio = session.audio.take();
        if let Some(a) = audio {
            a.abort();
        }
        let _ = std::fs::remove_dir_all(&session.dir);
        return Err("没有捕获到任何画面，录制已取消。请尝试改用显示器录制，或确认窗口未被最小化。".into());
    }

    let audio_files = match session.audio.take() {
        Some(a) => a.finish(),
        None => Default::default(),
    };

    let final_path = session.dir.join("video.mp4");
    let mut has_audio = false;
    let audio_inputs: Vec<&PathBuf> = [audio_files.mic.as_ref(), audio_files.system.as_ref()]
        .into_iter()
        .flatten()
        .collect();

    if audio_inputs.is_empty() {
        std::fs::rename(&raw_path, &final_path).map_err(|e| format!("无法保存视频: {e}"))?;
    } else {
        let mut cmd = command(&session.ffmpeg);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"]).arg(&raw_path);
        for a in &audio_inputs {
            cmd.arg("-i").arg(a);
        }
        if audio_inputs.len() >= 2 {
            cmd.args(["-filter_complex", "[1:a][2:a]amix=inputs=2:duration=longest:normalize=0[a]", "-map", "0:v", "-map", "[a]"]);
        } else {
            cmd.args(["-map", "0:v", "-map", "1:a"]);
        }
        cmd.args(["-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-shortest", "-movflags", "+faststart"])
            .arg(&final_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = cmd.status().map_err(|e| format!("合并音频失败: {e}"))?;
        if status.success() && final_path.is_file() {
            has_audio = true;
            let _ = std::fs::remove_file(&raw_path);
        } else {
            // 音频合并失败时退回无声视频，保证录制内容不丢
            std::fs::rename(&raw_path, &final_path).map_err(|e| format!("无法保存视频: {e}"))?;
        }
        for a in &audio_inputs {
            let _ = std::fs::remove_file(a);
        }
    }

    let (clicks, markers) = {
        let d = session.data.lock();
        let clicks: Vec<ClickEvent> = d
            .clicks
            .iter()
            .filter(|c| c.t <= duration + 0.05)
            .cloned()
            .collect();
        let markers: Vec<Marker> = d
            .markers
            .iter()
            .filter(|m| m.t <= duration + 0.05)
            .cloned()
            .collect();
        (clicks, markers)
    };

    let now = now_iso();
    let title = if session.title.trim().is_empty() {
        "星幕录制".to_string()
    } else {
        session.title.trim().to_string()
    };
    let asset = Asset {
        file: "video.mp4".into(),
        name: title.clone(),
        width: cw.max(2),
        height: ch.max(2),
        duration,
        fps: session.fps as f64,
        has_audio,
    };
    let project = Project {
        id: session.project_id.clone(),
        name: title.clone(),
        created_at: now.clone(),
        updated_at: now,
        asset: asset.clone(),
        assets: vec![asset],
        clicks,
        segments: vec![Segment {
            id: format!("seg_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]),
            start: 0.0,
            end: duration,
            ..Default::default()
        }],
        captions: vec![],
        titles: vec![],
        markers,
        scene: Scene::default(),
        zoom: ZoomStyle::default(),
        audio_mute: false,
        original_volume: 100.0,
        music: None,
    };

    let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
    std::fs::write(session.dir.join("project.json"), json).map_err(|e| format!("无法保存工程: {e}"))?;
    input_hook::notify_state(app, "stopped");
    let _ = app.emit("recording:event", RecordingEvent { kind: "state".into(), count: None, t: Some(duration), message: Some("stopped".into()), paused: None });
    Ok(project)
}

/// 放弃录制：停止所有采集并删除工程目录。
pub fn cancel_recording(mut session: RecordingSession) {
    if let Some(hook) = session.hook.take() {
        hook.stop();
    }
    #[cfg(windows)]
    if let Some(ctrl) = session.capture.take() {
        let _ = ctrl.stop();
    }
    session.sink.stopping.store(true, Ordering::SeqCst);
    if let Some(p) = session.pacer.take() {
        let _ = p.join();
    }
    if let Some(a) = session.audio.take() {
        a.abort();
    }
    let _ = std::fs::remove_dir_all(&session.dir);
}
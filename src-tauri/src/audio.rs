use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const SAMPLE_RATE: u32 = 48_000;

pub struct WavWriter {
    file: File,
    data_bytes: u64,
}

impl WavWriter {
    pub fn create(path: &Path) -> std::io::Result<Self> {
        let mut file = File::create(path)?;
        file.write_all(&[0u8; 44])?;
        Ok(Self { file, data_bytes: 0 })
    }

    pub fn write_i16(&mut self, samples: &[i16]) -> std::io::Result<()> {
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        self.file.write_all(&bytes)?;
        self.data_bytes += bytes.len() as u64;
        Ok(())
    }

    pub fn finish(mut self) {
        let _ = self.patch_header();
    }

    fn patch_header(&mut self) -> std::io::Result<()> {
        let data_len = self.data_bytes.min(u32::MAX as u64 - 36) as u32;
        let riff_len = data_len + 36;
        let byte_rate = SAMPLE_RATE * 2 * 2; // 16-bit stereo
        let mut header = Vec::with_capacity(44);
        header.extend_from_slice(b"RIFF");
        header.extend_from_slice(&riff_len.to_le_bytes());
        header.extend_from_slice(b"WAVE");
        header.extend_from_slice(b"fmt ");
        header.extend_from_slice(&16u32.to_le_bytes());
        header.extend_from_slice(&1u16.to_le_bytes()); // PCM
        header.extend_from_slice(&2u16.to_le_bytes()); // stereo
        header.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
        header.extend_from_slice(&byte_rate.to_le_bytes());
        header.extend_from_slice(&4u16.to_le_bytes()); // block align
        header.extend_from_slice(&16u16.to_le_bytes()); // bits
        header.extend_from_slice(b"data");
        header.extend_from_slice(&data_len.to_le_bytes());
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&header)?;
        self.file.flush()?;
        Ok(())
    }
}

fn wav_is_valid(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(m) => m.len() > 44 + 4800, // 至少 0.05 秒有效音频
        Err(_) => false,
    }
}

#[derive(Debug, Clone, Default)]
pub struct AudioFiles {
    pub mic: Option<PathBuf>,
    pub system: Option<PathBuf>,
}

pub struct AudioSession {
    mic_stop: Arc<AtomicBool>,
    mic_join: Option<JoinHandle<()>>,
    sys_stop: Arc<AtomicBool>,
    sys_join: Option<JoinHandle<()>>,
    mic_path: Option<PathBuf>,
    sys_path: Option<PathBuf>,
}

impl AudioSession {
    pub fn start(dir: &Path, mic: bool, system: bool) -> Self {
        let mic_path = if mic { Some(dir.join("mic.wav")) } else { None };
        let sys_path = if system { Some(dir.join("sys.wav")) } else { None };

        let mic_stop = Arc::new(AtomicBool::new(false));
        let mut mic_join = None;
        if let Some(p) = mic_path.clone() {
            let stop = mic_stop.clone();
            let _ = std::fs::remove_file(&p);
            mic_join = Some(thread::spawn(move || {
                if let Err(e) = run_mic(&p, stop) {
                    eprintln!("[starveil] 麦克风录制不可用: {e}");
                }
            }));
        }

        let sys_stop = Arc::new(AtomicBool::new(false));
        let mut sys_join = None;
        if let Some(p) = sys_path.clone() {
            let stop = sys_stop.clone();
            let _ = std::fs::remove_file(&p);
            sys_join = Some(thread::spawn(move || {
                if let Err(e) = run_system_audio(&p, stop) {
                    eprintln!("[starveil] 系统声音录制不可用: {e}");
                }
            }));
        }

        Self {
            mic_stop,
            mic_join,
            sys_stop,
            sys_join,
            mic_path,
            sys_path,
        }
    }

    pub fn finish(mut self) -> AudioFiles {
        self.mic_stop.store(true, Ordering::Relaxed);
        self.sys_stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.mic_join.take() {
            let _ = j.join();
        }
        if let Some(j) = self.sys_join.take() {
            let _ = j.join();
        }
        let mic = self.mic_path.filter(|p| wav_is_valid(p));
        let system = self.sys_path.filter(|p| wav_is_valid(p));
        AudioFiles { mic, system }
    }

    pub fn abort(mut self) {
        self.mic_stop.store(true, Ordering::Relaxed);
        self.sys_stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.mic_join.take() {
            let _ = j.join();
        }
        if let Some(j) = self.sys_join.take() {
            let _ = j.join();
        }
        if let Some(p) = &self.mic_path {
            let _ = std::fs::remove_file(p);
        }
        if let Some(p) = &self.sys_path {
            let _ = std::fs::remove_file(p);
        }
    }
}

/* ---------------- 线性重采样到 48k 立体声 i16 ---------------- */

struct Resampler {
    step: f64,
    next_pos: f64,
    idx: i64,
    prev_l: f32,
    prev_r: f32,
    started: bool,
}

impl Resampler {
    fn new(input_rate: f64) -> Self {
        Self {
            step: SAMPLE_RATE as f64 / input_rate.max(1.0),
            next_pos: 0.0,
            idx: -1,
            prev_l: 0.0,
            prev_r: 0.0,
            started: false,
        }
    }

    fn push(&mut self, l: f32, r: f32, out: &mut Vec<i16>) {
        if !self.started {
            self.started = true;
            self.prev_l = l;
            self.prev_r = r;
            self.idx = 0;
            // 第一个采样点
            out.push(to_i16(l));
            out.push(to_i16(r));
            self.next_pos = self.step;
            return;
        }
        self.idx += 1;
        let cur = self.idx;
        while self.next_pos <= cur as f64 {
            let frac = (self.next_pos - (cur as f64 - 1.0)).clamp(0.0, 1.0) as f32;
            let ol = self.prev_l + (l - self.prev_l) * frac;
            let or = self.prev_r + (r - self.prev_r) * frac;
            out.push(to_i16(ol));
            out.push(to_i16(or));
            self.next_pos += self.step;
        }
        self.prev_l = l;
        self.prev_r = r;
    }
}

fn to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0) as i16
}

/* ---------------- 麦克风（cpal） ---------------- */

#[cfg(windows)]
fn run_mic(path: &Path, stop: Arc<AtomicBool>) -> Result<(), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;

    let host = cpal::default_host();
    let device = host.default_input_device().ok_or_else(|| "未找到默认麦克风".to_string())?;
    let default_cfg = device.default_input_config().map_err(|e| e.to_string())?;
    let format = default_cfg.sample_format();
    let config: cpal::StreamConfig = default_cfg.into();
    let channels = config.channels as usize;
    let rate = config.sample_rate as f64;

    let (tx, rx) = std::sync::mpsc::channel::<Vec<i16>>();
    let path_buf = path.to_path_buf();
    let writer = thread::spawn(move || {
        if let Ok(mut w) = WavWriter::create(&path_buf) {
            while let Ok(chunk) = rx.recv() {
                if w.write_i16(&chunk).is_err() {
                    break;
                }
            }
            w.finish();
        }
    });

    let err_fn = |e| eprintln!("[starveil] mic stream error: {e}");
    let stream = match format {
        SampleFormat::F32 => {
            let mut rs = Resampler::new(rate);
            let tx = tx.clone();
            device
                .build_input_stream::<f32, _, _>(
                    config,
                    move |data, _| {
                        let mut out = Vec::with_capacity(data.len() / channels * 2 + 8);
                        for frame in data.chunks(channels) {
                            let l = frame[0];
                            let r = if channels > 1 { frame[1] } else { l };
                            rs.push(l, r, &mut out);
                        }
                        let _ = tx.send(out);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())?
        }
        SampleFormat::I16 => {
            let mut rs = Resampler::new(rate);
            let tx = tx.clone();
            device
                .build_input_stream::<i16, _, _>(
                    config,
                    move |data, _| {
                        let mut out = Vec::with_capacity(data.len() / channels * 2 + 8);
                        for frame in data.chunks(channels) {
                            let l = frame[0] as f32 / 32768.0;
                            let r = if channels > 1 { frame[1] as f32 / 32768.0 } else { l };
                            rs.push(l, r, &mut out);
                        }
                        let _ = tx.send(out);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())?
        }
        other => {
            drop(tx);
            let _ = writer.join();
            return Err(format!("暂不支持该麦克风采样格式: {other:?}"));
        }
    };
    stream.play().map_err(|e| e.to_string())?;
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(25));
    }
    drop(stream);
    drop(tx);
    let _ = writer.join();
    Ok(())
}

/* ---------------- 系统声音（WASAPI Loopback） ---------------- */

#[cfg(windows)]
fn run_system_audio(path: &Path, stop: Arc<AtomicBool>) -> Result<(), String> {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = (|| -> Result<(), String> {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("音频设备枚举失败: {e}"))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| format!("没有默认播放设备: {e}"))?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("无法打开播放设备: {e}"))?;
            let fmt_ptr = client.GetMixFormat().map_err(|e| format!("无法获取混音格式: {e}"))?;
            if fmt_ptr.is_null() {
                return Err("混音格式为空".into());
            }
            let fmt = &*fmt_ptr;
            let channels = fmt.nChannels as usize;
            let rate = fmt.nSamplesPerSec as f64;
            let bits = fmt.wBitsPerSample as usize;
            let is_float = fmt.wFormatTag == 3; // WAVE_FORMAT_IEEE_FLOAT
            client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 10_000_000, 0, fmt_ptr, None)
                .map_err(|e| format!("初始化回环采集失败: {e}"))?;
            let capture: IAudioCaptureClient = client
                .GetService()
                .map_err(|e| format!("无法获取采集客户端: {e}"))?;
            client.Start().map_err(|e| format!("无法开始采集: {e}"))?;

            let mut writer = WavWriter::create(path).map_err(|e| e.to_string())?;
            let mut rs = Resampler::new(rate);
            let mut chunk: Vec<i16> = Vec::with_capacity(8192);
            while !stop.load(Ordering::Relaxed) {
                let mut packet_frames = capture.GetNextPacketSize().map_err(|e| e.to_string())?;
                if packet_frames == 0 {
                    thread::sleep(Duration::from_millis(4));
                    continue;
                }
                while packet_frames > 0 {
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames: u32 = 0;
                    let mut flags: u32 = 0;
                    capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                        .map_err(|e| e.to_string())?;
                    let silent = flags & 0x2 != 0; // AUDCLNT_BUFFERFLAGS_SILENT
                    if frames > 0 && !data.is_null() && !silent {
                        chunk.clear();
                        let count = frames as usize;
                        if bits == 32 && is_float {
                            let slice = std::slice::from_raw_parts(data as *const f32, count * channels);
                            for i in 0..count {
                                let l = slice[i * channels];
                                let r = if channels > 1 { slice[i * channels + 1] } else { l };
                                rs.push(l, r, &mut chunk);
                            }
                        } else if bits == 16 {
                            let slice = std::slice::from_raw_parts(data as *const i16, count * channels);
                            for i in 0..count {
                                let l = slice[i * channels] as f32 / 32768.0;
                                let r = if channels > 1 { slice[i * channels + 1] as f32 / 32768.0 } else { l };
                                rs.push(l, r, &mut chunk);
                            }
                        }
                        if !chunk.is_empty() {
                            let _ = writer.write_i16(&chunk);
                        }
                    }
                    capture.ReleaseBuffer(frames).map_err(|e| e.to_string())?;
                    packet_frames = capture.GetNextPacketSize().map_err(|e| e.to_string())?;
                }
            }
            let _ = client.Stop();
            writer.finish();
            Ok(())
        })();
        CoUninitialize();
        result
    }
}

#[cfg(not(windows))]
fn run_mic(_path: &Path, _stop: Arc<AtomicBool>) -> Result<(), String> {
    Err("仅支持 Windows".into())
}

#[cfg(not(windows))]
fn run_system_audio(_path: &Path, _stop: Arc<AtomicBool>) -> Result<(), String> {
    Err("仅支持 Windows".into())
}

#[allow(dead_code)]
pub fn read_wav_duration(path: &Path) -> f64 {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(_) => return 0.0,
    };
    let mut len = [0u8; 4];
    if f.seek(SeekFrom::End(-4)).is_ok() && f.read_exact(&mut len).is_ok() {
        // 仅作粗略参考
        return u32::from_le_bytes(len) as f64 / (SAMPLE_RATE as f64 * 4.0);
    }
    0.0
}
//! Windows 原生预览引擎：Media Foundation 解码 + Direct3D 11 实时合成。
#![allow(non_snake_case, dead_code)]

use super::super::exporter::{
    self, build_background, build_caption_layer, build_title_raster, canvas_size, compute_layout,
    draw_frame_back, draw_frame_front, draw_shadow, title_anim_state, FontSet, Layout, CAP_PAD,
};
use crate::model::*;
use crate::timeline::{animation_at, effective_source_rect, rotation_cover_scale, sanitize_crop, timeline_hits, TimelineHit};
use crate::timeline;
use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Once;

use windows::core::{s, w, Interface, PCSTR, PCWSTR, GUID};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::VT_I8;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---------------- 着色器源码 ----------------

const SHADER_SRC: &str = r#"
cbuffer VideoCB : register(b0) {
    float4 tex_rect;   // nx, ny, nw, nh
    float4 grade;      // bf, cf, sat, hueCos
    float4 grade2;     // hueSin, vig, grain, unused
    float4 spot;       // nx, ny, fade, strength
    float4 flags;      // alpha, flipH, flipV, seed
    float4 rectinfo;   // lw, lh, radius, animScale
    float4 anim;       // dx, dy, vw, vh
    float4 extra;      // vx, vy, stroke, flipVideoV
    float4 rotv;       // rotScale, cos, sin, gradeActive
    float4 spotmeta;   // unused, unused, unused, unused
};
cbuffer OverlayCB : register(b1) {
    float4 oparams;    // alpha
};
cbuffer TransCB : register(b2) {
    float4 tparams;    // progress, type, unused, unused
};

Texture2D tex0 : register(t0);
Texture2D tex1 : register(t1);
SamplerState samp : register(s0);

struct VSIn { float2 pos : POSITION; float2 uv : TEXCOORD0; };
struct VSOut { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

VSOut VSMain(VSIn i) {
    VSOut o;
    o.pos = float4(i.pos, 0.0, 1.0);
    o.uv = i.uv;
    return o;
}

float4 PSOverlay(VSOut i) : SV_Target {
    float4 c = tex0.Sample(samp, i.uv);
    return c * oparams.x;
}

float sdRoundBox(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float hash21(float2 p) {
    return frac(sin(dot(p, float2(127.1, 311.7))) * 43758.5453);
}

float4 PSVideo(VSOut i) : SV_Target {
    float2 lwh = rectinfo.xy;
    float2 p = i.uv * lwh;
    float radius = rectinfo.z;
    float animScale = max(rectinfo.w, 0.0001);
    float2 halfv = lwh * 0.5;
    float d = sdRoundBox(p - halfv, halfv, radius);
    float cov = clamp(0.5 - d, 0.0, 1.0);
    float alpha = flags.x;
    if (cov <= 0.0001 || alpha <= 0.0001) discard;

    // 动画反解
    float2 u = (p - halfv - anim.xy) / animScale + halfv;
    float2 u1 = u - halfv;
    if (flags.y > 0.5) u1.x = -u1.x;
    if (flags.z > 0.5) u1.y = -u1.y;
    float rotScale = max(rotv.x, 0.0001);
    float2 rxy;
    rxy.x = halfv.x + (u1.x * rotv.y + u1.y * rotv.z) / rotScale;
    rxy.y = halfv.y + (-u1.x * rotv.z + u1.y * rotv.y) / rotScale;

    float4 matte = float4(11.0, 9.0, 19.0, 255.0) / 255.0;
    float4 col = matte;
    float2 vx = extra.xy;
    float2 vw = anim.zw;
    float inside = 0.0;
    if (rxy.x >= vx.x && rxy.x < vx.x + vw.x && rxy.y >= vx.y && rxy.y < vx.y + vw.y) {
        float nx = tex_rect.x + ((rxy.x - vx.x) / max(vw.x, 0.0001)) * tex_rect.z;
        float ny = tex_rect.y + ((rxy.y - vx.y) / max(vw.y, 0.0001)) * tex_rect.w;
        float sy = ny;
        if (extra.w > 0.5) sy = 1.0 - ny;
        float3 c = tex0.Sample(samp, float2(nx, sy)).rgb * 255.0;
        if (rotv.w > 0.5) {
            float bf = grade.x;
            float cf = grade.y;
            float sat = grade.z;
            float hc = grade.w;
            float hs = grade2.x;
            float3 v = c * bf;
            v = (v - 127.5) * cf + 127.5;
            float3 nr = float3(
                (0.213 + 0.787 * sat) * v.r + (0.715 - 0.715 * sat) * v.g + (0.072 - 0.072 * sat) * v.b,
                (0.213 - 0.213 * sat) * v.r + (0.715 + 0.285 * sat) * v.g + (0.072 - 0.072 * sat) * v.b,
                (0.213 - 0.213 * sat) * v.r + (0.715 - 0.715 * sat) * v.g + (0.072 + 0.928 * sat) * v.b);
            float3 hr;
            hr.r = (0.213 + hc * 0.787 - hs * 0.213) * nr.r + (0.715 - hc * 0.715 - hs * 0.715) * nr.g + (0.072 - hc * 0.072 + hs * 0.928) * nr.b;
            hr.g = (0.213 - hc * 0.213 + hs * 0.143) * nr.r + (0.715 + hc * 0.285 + hs * 0.140) * nr.g + (0.072 - hc * 0.072 - hs * 0.283) * nr.b;
            hr.b = (0.213 - hc * 0.213 - hs * 0.787) * nr.r + (0.715 - hc * 0.715 + hs * 0.715) * nr.g + (0.072 + hc * 0.928 + hs * 0.072) * nr.b;
            c = clamp(hr, 0.0, 255.0);
        }
        float vig = grade2.y;
        float grain = grade2.z;
        if (vig > 0.0 || grain > 0.0 || spot.w > 0.0) {
            float mul = 1.0;
            if (vig > 0.0) {
                float2 nv = (u - halfv) / max(halfv, float2(1.0, 1.0));
                float rr = length(nv);
                float t = saturate((rr - 0.35) / (1.25 - 0.35));
                float k = (t * t * (3.0 - 2.0 * t)) * vig * 0.72;
                mul *= (1.0 - k);
            }
            if (spot.w > 0.0 && spot.z > 0.001) {
                float2 s0 = spot.xy * lwh;
                float2 sxy = halfv + (s0 - halfv) * animScale + anim.xy;
                float dist = length(p - sxy);
                float radius = min(lwh.x, lwh.y) * 0.34;
                float tt = saturate((dist - radius) / radius);
                float k = (tt * tt * (3.0 - 2.0 * tt)) * spot.w * 0.68 * spot.z;
                mul *= (1.0 - k);
            }
            c *= mul;
            if (grain > 0.0) {
                float n = hash21(floor(p) + float2(flags.w, flags.w * 1.37)) * 2.0 - 1.0;
                c += n * grain * 22.0;
                c = clamp(c, 0.0, 255.0);
            }
        }
        col = float4(c / 255.0, 1.0);
        inside = 1.0;
    }

    // 玻璃描边
    float stroke = extra.z;
    if (stroke > 0.0) {
        float band = clamp(stroke * 0.5 + 0.5 - abs(d + stroke * 0.5), 0.0, 1.0);
        if (band > 0.0) {
            col.rgb = col.rgb * (1.0 - 0.10 * band * alpha) + float3(1.0, 1.0, 1.0) * (0.10 * band * alpha);
            if (inside < 0.5) col.a = max(col.a, 0.10 * band);
        }
    }
    float outA = cov * alpha;
    return float4(col.rgb * outA, outA);
}

float4 PSTransition(VSOut i) : SV_Target {
    float p = saturate(tparams.x);
    int ty = (int)(tparams.y + 0.5);
    if (ty == 1) {
        float4 a = tex0.Sample(samp, i.uv);
        float4 b = tex1.Sample(samp, i.uv);
        return lerp(a, b, p);
    }
    if (ty == 2 || ty == 3) {
        float4 base = p < 0.5 ? tex0.Sample(samp, i.uv) : tex1.Sample(samp, i.uv);
        float c = ty == 2 ? 0.0 : 1.0;
        float al = p < 0.5 ? p * 2.0 : (1.0 - p) * 2.0;
        return float4(lerp(base.rgb, float3(c, c, c), al), 1.0);
    }
    if (ty == 4) {
        if (i.uv.x <= 1.0 - p) return tex0.Sample(samp, float2(i.uv.x + p, i.uv.y));
        return tex1.Sample(samp, float2(i.uv.x - (1.0 - p), i.uv.y));
    }
    if (ty == 5) {
        if (i.uv.x >= p) return tex0.Sample(samp, float2(i.uv.x - p, i.uv.y));
        return tex1.Sample(samp, float2(i.uv.x + (1.0 - p), i.uv.y));
    }
    return tex1.Sample(samp, i.uv);
}
"#;

// ---------------- D3D 基础封装 ----------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vertex {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
}

struct Texture {
    texture: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    w: u32,
    h: u32,
}

struct Offscreen {
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    srv: ID3D11ShaderResourceView,
    w: u32,
    h: u32,
}

static CLASS_REGISTERED: Once = Once::new();
static MF_INIT: Once = Once::new();

unsafe extern "system" fn preview_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // 让鼠标事件穿透到父窗口（egui），这样「拾取焦点」、悬停提示等交互仍然落在主窗口上。
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn ensure_window_class() -> windows::core::Result<HINSTANCE> {
    let mut hinst = HINSTANCE::default();
    CLASS_REGISTERED.call_once(|| unsafe {
        let hm = GetModuleHandleW(None).unwrap_or_default();
        hinst = HINSTANCE(hm.0);
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(preview_wnd_proc),
            hInstance: hinst,
            lpszClassName: w!("StarVeilPreviewChild"),
            ..Default::default()
        };
        RegisterClassW(&wc);
    });
    if hinst.0.is_null() {
        unsafe {
            let hm = GetModuleHandleW(None)?;
            return Ok(HINSTANCE(hm.0));
        }
    }
    Ok(hinst)
}

fn compile_shader(src: &str, entry: PCSTR, target: PCSTR) -> Result<ID3DBlob, String> {
    use windows::Win32::Graphics::Direct3D::ID3DInclude;
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        let mut errs: Option<ID3DBlob> = None;
        let res = D3DCompile(
            src.as_ptr() as *const c_void,
            src.len(),
            PCSTR::null(),
            None,
            None::<&ID3DInclude>,
            entry,
            target,
            0,
            0,
            &mut blob,
            Some(&mut errs),
        );
        if let Err(e) = res {
            let msg = errs
                .as_ref()
                .map(|b| {
                    let p = b.GetBufferPointer() as *const u8;
                    let len = b.GetBufferSize();
                    String::from_utf8_lossy(std::slice::from_raw_parts(p, len)).to_string()
                })
                .unwrap_or_else(|| e.message());
            return Err(format!("着色器编译失败：{msg}"));
        }
        blob.ok_or_else(|| "着色器编译未返回字节码".to_string())
    }
}

fn widestring(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

impl Vertex {
    fn ndc_quad(x0: f32, y0: f32, x1: f32, y1: f32, cw: u32, ch: u32) -> [Vertex; 6] {
        let nx0 = x0 / cw as f32 * 2.0 - 1.0;
        let nx1 = x1 / cw as f32 * 2.0 - 1.0;
        let ny0 = 1.0 - y0 / ch as f32 * 2.0;
        let ny1 = 1.0 - y1 / ch as f32 * 2.0;
        [
            Vertex { x: nx0, y: ny0, u: 0.0, v: 0.0 },
            Vertex { x: nx1, y: ny0, u: 1.0, v: 0.0 },
            Vertex { x: nx0, y: ny1, u: 0.0, v: 1.0 },
            Vertex { x: nx1, y: ny0, u: 1.0, v: 0.0 },
            Vertex { x: nx1, y: ny1, u: 1.0, v: 1.0 },
            Vertex { x: nx0, y: ny1, u: 0.0, v: 1.0 },
        ]
    }
}

// ---------------- Media Foundation 解码 ----------------

struct VideoSource {
    reader: IMFSourceReader,
    w: u32,
    h: u32,
    texture: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    last_target: f64,
    last_ts: f64,
    has_frame: bool,
    flip_v: bool,
    seeked_once: bool,
}

impl VideoSource {
    fn open(path: &Path, device: &ID3D11Device) -> Result<Self, String> {
        MF_INIT.call_once(|| unsafe {
            let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        });
        unsafe {
            let wpath = widestring(path);
            let mut attrs: Option<IMFAttributes> = None;
            let _ = MFCreateAttributes(&mut attrs, 1);
            if let Some(a) = &attrs {
                let _ = a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
            }
            let reader = MFCreateSourceReaderFromURL(PCWSTR(wpath.as_ptr()), attrs.as_ref())
                .map_err(|e| format!("无法打开视频解码器：{}", e.message()))?;
            let mt = MFCreateMediaType().map_err(|e| e.message().to_string())?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.message().to_string())?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.message().to_string())?;
            reader
                .SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &mt)
                .map_err(|e| format!("视频不支持 RGB32 解码输出：{}", e.message()))?;
            let cur = reader
                .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
                .map_err(|e| e.message().to_string())?;
            let size = cur.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
            let mut w = (size >> 32) as u32;
            let mut h = (size & 0xFFFF_FFFF) as u32;
            if w == 0 || h == 0 || w > 8192 || h > 8192 {
                w = 1920;
                h = 1080;
            }
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
            };
            let mut texture: Option<ID3D11Texture2D> = None;
            device
                .CreateTexture2D(&desc, None, Some(&mut texture))
                .map_err(|e| format!("创建预览纹理失败：{}", e.message()))?;
            let texture = texture.ok_or_else(|| "创建预览纹理失败".to_string())?;
            let mut srv: Option<ID3D11ShaderResourceView> = None;
            device
                .CreateShaderResourceView(&texture, None, Some(&mut srv))
                .map_err(|e| format!("创建预览纹理视图失败：{}", e.message()))?;
            let srv = srv.ok_or_else(|| "创建预览纹理视图失败".to_string())?;
            Ok(Self {
                reader,
                w,
                h,
                texture,
                srv,
                last_target: f64::NAN,
                last_ts: -1.0,
                has_frame: false,
                flip_v: false,
                seeked_once: false,
            })
        }
    }

    fn seek(&mut self, t: f64) {
        unsafe {
            let ts = (t.max(0.0) * 1.0e7).round() as i64;
            let mut pv = PROPVARIANT::default();
            {
                let inner: *mut windows::Win32::System::Com::StructuredStorage::PROPVARIANT_0_0 =
                    &mut *pv.Anonymous.Anonymous;
                (*inner).vt = VT_I8;
                (*inner).Anonymous.hVal = ts;
            }
            let _ = self.reader.SetCurrentPosition(&GUID::zeroed(), &pv);
            self.last_ts = -1.0;
            self.has_frame = false;
        }
    }

    /// 获取 src_t 处最接近的一帧并上传到纹理；返回是否得到有效画面。
    fn frame_at(&mut self, ctx: &ID3D11DeviceContext, src_t: f64) -> bool {
        let target = src_t.max(0.0);
        if self.has_frame && self.last_target.is_finite() && (target - self.last_target).abs() < 0.0005 {
            return true;
        }
        unsafe {
            let need_seek = !self.seeked_once
                && target <= 0.02
                || (self.last_target.is_finite()
                    && (target < self.last_target - 0.04 || target > self.last_target + 1.25));
            if need_seek {
                self.seek((target - 0.06).max(0.0));
                self.seeked_once = true;
            } else if !self.seeked_once {
                self.seeked_once = true;
            }
            let target_ts = (target * 1.0e7).round() as i64;
            let mut got: Option<IMFSample> = None;
            let mut got_ts = 0i64;
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            for _ in 0..2400 {
                let mut actual = 0u32;
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut sample: Option<IMFSample> = None;
                let res = self.reader.ReadSample(
                    stream,
                    0,
                    Some(&mut actual),
                    Some(&mut flags),
                    Some(&mut ts),
                    Some(&mut sample),
                );
                if res.is_err() {
                    break;
                }
                if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                    break;
                }
                if let Some(s) = sample {
                    got = Some(s);
                    got_ts = ts;
                    if ts + 4000 >= target_ts {
                        break;
                    }
                }
            }
            self.last_target = target;
            if let Some(sample) = got {
                if self.upload_sample(ctx, &sample) {
                    self.last_ts = got_ts as f64 / 1.0e7;
                    self.has_frame = true;
                }
            }
            self.has_frame
        }
    }

    unsafe fn upload_sample(&mut self, ctx: &ID3D11DeviceContext, sample: &IMFSample) -> bool {
        let Ok(buffer) = sample.ConvertToContiguousBuffer() else { return false };
        let mut data_ptr: *mut u8 = std::ptr::null_mut();
        let mut pitch: i32 = 0;
        let mut buf2d: Option<IMF2DBuffer> = None;
        let mut lock_ptr: *mut u8 = std::ptr::null_mut();
        let mut lock_len: u32 = 0;
        let mut locked1d = false;

        if let Ok(b2) = buffer.cast::<IMF2DBuffer>() {
            if b2.Lock2D(&mut data_ptr, &mut pitch).is_ok() {
                buf2d = Some(b2);
            }
        }
        if buf2d.is_none() {
            if buffer.Lock(&mut lock_ptr, None, Some(&mut lock_len)).is_ok() {
                locked1d = true;
                data_ptr = lock_ptr;
            }
        }
        if buf2d.is_none() && !locked1d {
            return false;
        }
        let row_bytes = self.w as usize * 4;
        let flip = buf2d.is_some() && pitch < 0;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let ok = ctx
            .Map(&self.texture, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
            .is_ok();
        if ok {
            let dst_base = mapped.pData as *mut u8;
            let dst_pitch = mapped.RowPitch as usize;
            for y in 0..self.h as usize {
                let dst = dst_base.add(y * dst_pitch);
                let (src, len) = if buf2d.is_some() {
                    let s = data_ptr.offset(y as isize * pitch as isize);
                    (s, row_bytes)
                } else {
                    (data_ptr.add(y * row_bytes), row_bytes.min(lock_len as usize))
                };
                if len > 0 && len <= row_bytes {
                    std::ptr::copy_nonoverlapping(src, dst, len);
                }
            }
            ctx.Unmap(&self.texture, 0);
            self.flip_v = flip;
        }
        if let Some(b2) = buf2d {
            let _ = b2.Unlock2D();
        }
        if locked1d {
            let _ = buffer.Unlock();
        }
        ok
    }
}

fn create_rtv(device: &ID3D11Device, tex: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView, String> {
    unsafe {
        let mut out: Option<ID3D11RenderTargetView> = None;
        device
            .CreateRenderTargetView(tex, None, Some(&mut out))
            .map_err(|e| e.message().to_string())?;
        out.ok_or_else(|| "创建渲染目标失败".to_string())
    }
}

fn create_srv(device: &ID3D11Device, tex: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView, String> {
    unsafe {
        let mut out: Option<ID3D11ShaderResourceView> = None;
        device
            .CreateShaderResourceView(tex, None, Some(&mut out))
            .map_err(|e| e.message().to_string())?;
        out.ok_or_else(|| "创建着色器资源失败".to_string())
    }
}

// ---------------- 预览引擎 ----------------

struct CapEntry {
    key: String,
    tex: Texture,
    box_w: f32,
    box_h: f32,
}

struct TitleEntry {
    key: String,
    tex: Texture,
    box_w: f32,
    box_h: f32,
    fs: f32,
}

pub struct Engine {
    parent: HWND,
    hwnd: HWND,
    width: i32,
    height: i32,
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    vs: ID3D11VertexShader,
    ps_video: ID3D11PixelShader,
    ps_overlay: ID3D11PixelShader,
    ps_trans: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    sampler: ID3D11SamplerState,
    blend_alpha: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    vbuf: ID3D11Buffer,
    cb_video: ID3D11Buffer,
    cb_overlay: ID3D11Buffer,
    cb_trans: ID3D11Buffer,
    canvas_w: u32,
    canvas_h: u32,
    base_key: String,
    bases: Vec<Texture>,
    fronts: Vec<Texture>,
    layouts: Vec<Layout>,
    overlay_key: String,
    fonts: Option<FontSet>,
    captions: HashMap<String, CapEntry>,
    titles: HashMap<String, TitleEntry>,
    sources: HashMap<usize, (PathBuf, VideoSource)>,
    rt_a: Option<Offscreen>,
    rt_b: Option<Offscreen>,
    last_error: Option<String>,
}

impl Engine {
    pub fn new(parent_raw: isize) -> Result<Self, String> {
        unsafe {
            let parent = HWND(parent_raw as *mut c_void);
            let hinst = ensure_window_class().map_err(|e| e.message().to_string())?;
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("StarVeilPreviewChild"),
                w!(""),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                16,
                16,
                Some(parent),
                None,
                Some(hinst),
                None,
            )
            .map_err(|e| format!("无法创建预览窗口：{}", e.message()))?;

            let levels = [D3D_FEATURE_LEVEL_11_0];
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            let mut level = D3D_FEATURE_LEVEL_11_0;
            let mut created = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut level),
                Some(&mut context),
            );
            if created.is_err() {
                created = D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    windows::Win32::Foundation::HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    Some(&mut level),
                    Some(&mut context),
                );
            }
            created.map_err(|e| format!("无法初始化 Direct3D 11：{}", e.message()))?;
            let device = device.ok_or_else(|| "没有可用的 Direct3D 设备".to_string())?;
            let ctx = context.ok_or_else(|| "没有可用的 Direct3D 上下文".to_string())?;

            let factory: IDXGIFactory2 = CreateDXGIFactory1().map_err(|e| e.message().to_string())?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 16,
                Height: 16,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: windows::Win32::Graphics::Dxgi::DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: windows::Win32::Graphics::Dxgi::Common::DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
            };
            let swap = factory
                .CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)
                .map_err(|e| format!("无法创建预览交换链：{}", e.message()))?;

            let vs_blob = compile_shader(SHADER_SRC, s!("VSMain"), s!("vs_5_0"))?;
            let ps_v_blob = compile_shader(SHADER_SRC, s!("PSVideo"), s!("ps_5_0"))?;
            let ps_o_blob = compile_shader(SHADER_SRC, s!("PSOverlay"), s!("ps_5_0"))?;
            let ps_t_blob = compile_shader(SHADER_SRC, s!("PSTransition"), s!("ps_5_0"))?;
            let blob_slice = |b: &ID3DBlob| -> &[u8] {
                unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize() as usize) }
            };
            let mk_vs = |blob: &ID3DBlob| -> Result<ID3D11VertexShader, String> {
                let mut out: Option<ID3D11VertexShader> = None;
                device
                    .CreateVertexShader(blob_slice(blob), None, Some(&mut out))
                    .map_err(|e| e.message().to_string())?;
                out.ok_or_else(|| "创建顶点着色器失败".to_string())
            };
            let mk_ps = |blob: &ID3DBlob| -> Result<ID3D11PixelShader, String> {
                let mut out: Option<ID3D11PixelShader> = None;
                device
                    .CreatePixelShader(blob_slice(blob), None, Some(&mut out))
                    .map_err(|e| e.message().to_string())?;
                out.ok_or_else(|| "创建像素着色器失败".to_string())
            };
            let vs = mk_vs(&vs_blob)?;
            let ps_video = mk_ps(&ps_v_blob)?;
            let ps_overlay = mk_ps(&ps_o_blob)?;
            let ps_trans = mk_ps(&ps_t_blob)?;

            let elems = [
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: s!("POSITION"),
                    SemanticIndex: 0,
                    Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32G32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: 0,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: s!("TEXCOORD"),
                    SemanticIndex: 0,
                    Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32G32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: 8,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
            ];
            let mut input_layout_opt: Option<ID3D11InputLayout> = None;
            device
                .CreateInputLayout(&elems, blob_slice(&vs_blob), Some(&mut input_layout_opt))
                .map_err(|e| e.message().to_string())?;
            let input_layout = input_layout_opt.ok_or_else(|| "创建输入布局失败".to_string())?;

            let sampler_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_ALWAYS,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler_opt: Option<ID3D11SamplerState> = None;
            device
                .CreateSamplerState(&sampler_desc, Some(&mut sampler_opt))
                .map_err(|e| e.message().to_string())?;
            let sampler = sampler_opt.ok_or_else(|| "创建采样器失败".to_string())?;

            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0].BlendEnable = true.into();
            blend_desc.RenderTarget[0].SrcBlend = D3D11_BLEND_ONE;
            blend_desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
            blend_desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
            blend_desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
            blend_desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
            blend_desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
            blend_desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
            let mut blend_opt: Option<ID3D11BlendState> = None;
            device
                .CreateBlendState(&blend_desc, Some(&mut blend_opt))
                .map_err(|e| e.message().to_string())?;
            let blend_alpha = blend_opt.ok_or_else(|| "创建混合状态失败".to_string())?;

            let raster_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ScissorEnable: false.into(),
                ..Default::default()
            };
            let mut raster_opt: Option<ID3D11RasterizerState> = None;
            device
                .CreateRasterizerState(&raster_desc, Some(&mut raster_opt))
                .map_err(|e| e.message().to_string())?;
            let raster = raster_opt.ok_or_else(|| "创建光栅状态失败".to_string())?;

            let vbuf_desc = D3D11_BUFFER_DESC {
                ByteWidth: (std::mem::size_of::<Vertex>() * 6) as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut vbuf: Option<ID3D11Buffer> = None;
            device.CreateBuffer(&vbuf_desc, None, Some(&mut vbuf)).map_err(|e| e.message().to_string())?;
            let vbuf = vbuf.ok_or_else(|| "创建顶点缓冲失败".to_string())?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: 256,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mk_cb = |device: &ID3D11Device| -> Result<ID3D11Buffer, String> {
                let mut b: Option<ID3D11Buffer> = None;
                device.CreateBuffer(&cb_desc, None, Some(&mut b)).map_err(|e| e.message().to_string())?;
                b.ok_or_else(|| "创建常量缓冲失败".to_string())
            };
            let cb_video = mk_cb(&device)?;
            let cb_overlay = mk_cb(&device)?;
            let cb_trans = mk_cb(&device)?;

            let mut e = Self {
                parent,
                hwnd,
                width: 16,
                height: 16,
                device,
                ctx,
                swap,
                rtv: None,
                vs,
                ps_video,
                ps_overlay,
                ps_trans,
                input_layout,
                sampler,
                blend_alpha,
                raster,
                vbuf,
                cb_video,
                cb_overlay,
                cb_trans,
                canvas_w: 0,
                canvas_h: 0,
                base_key: String::new(),
                bases: Vec::new(),
                fronts: Vec::new(),
                layouts: Vec::new(),
                overlay_key: String::new(),
                fonts: None,
                captions: HashMap::new(),
                titles: HashMap::new(),
                sources: HashMap::new(),
                rt_a: None,
                rt_b: None,
                last_error: None,
            };
            e.recreate_targets()?;
            Ok(e)
        }
    }

    fn recreate_targets(&mut self) -> Result<(), String> {
        unsafe {
            self.rtv = None;
            let w = self.width.max(1);
            let h = self.height.max(1);
            self.swap.ResizeBuffers(0, w as u32, h as u32, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)).ok();
            let back: ID3D11Texture2D = self.swap.GetBuffer(0).map_err(|e| e.message().to_string())?;
            let rtv = create_rtv(&self.device, &back)?;
            self.rtv = Some(rtv);
        }
        Ok(())
    }

    pub fn show_rect(&mut self, x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                x,
                y,
                w.max(1),
                h.max(1),
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        if w != self.width || h != self.height {
            self.width = w.max(1);
            self.height = h.max(1);
            self.recreate_targets()?;
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn ensure_offscreen(&mut self, slot: u8, w: u32, h: u32) -> Result<(), String> {
        let exists = match slot {
            0 => self.rt_a.as_ref().map(|o| o.w == w && o.h == h).unwrap_or(false),
            _ => self.rt_b.as_ref().map(|o| o.w == w && o.h == h).unwrap_or(false),
        };
        if exists {
            return Ok(());
        }
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex: Option<ID3D11Texture2D> = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut tex)).map_err(|e| e.message().to_string())?;
            let tex = tex.ok_or_else(|| "创建离屏纹理失败".to_string())?;
            let rtv = create_rtv(&self.device, &tex)?;
            let srv = create_srv(&self.device, &tex)?;
            let off = Offscreen { tex, rtv, srv, w, h };
            if slot == 0 { self.rt_a = Some(off); } else { self.rt_b = Some(off); }
        }
        Ok(())
    }

    pub fn set_project(&mut self, project: &Project, asset_paths: &[PathBuf]) -> Result<(), String> {
        let (cw, ch) = canvas_size(&project.scene.ratio, 720);
        let path_sig: String = asset_paths
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("|");
        let bg_sig = project
            .scene
            .bg_image
            .as_str();
        let bg_mtime = if bg_sig.is_empty() {
            String::new()
        } else {
            let dir = crate::paths::AppPaths::discover().project_dir(&project.id);
            std::fs::metadata(dir.join(bg_sig))
                .ok()
                .and_then(|m| m.modified().ok())
                .map(|t| format!("{:?}", t))
                .unwrap_or_default()
        };
        let base_key = format!(
            "{:?}|{}|{}|{}x{}|{}|{}",
            project.scene,
            serde_json::to_string(&project.asset_list().iter().map(|a| (a.file.clone(), a.width, a.height, a.duration)).collect::<Vec<_>>()).unwrap_or_default(),
            path_sig,
            cw,
            ch,
            bg_mtime,
            project.id
        );
        if base_key != self.base_key {
            self.canvas_w = cw;
            self.canvas_h = ch;
            self.rebuild_bases(project, asset_paths)?;
            self.base_key = base_key;
            self.overlay_key.clear();
        }
        let overlay_key = format!(
            "{:?}|{:?}|{:?}|{}x{}|{}",
            project.scene,
            project.captions,
            project.titles,
            cw,
            ch,
            project.id
        );
        if overlay_key != self.overlay_key {
            self.captions.clear();
            self.titles.clear();
            self.overlay_key = overlay_key;
        }
        // 介质源按素材索引缓存；路径变化时重新打开
        let assets = project.asset_list();
        self.sources.retain(|idx, _| *idx < assets.len());
        for (i, p) in asset_paths.iter().enumerate() {
            let changed = self.sources.get(&i).map(|(old, _)| old != p).unwrap_or(true);
            if changed {
                self.sources.remove(&i);
                if let Ok(vs) = VideoSource::open(p, &self.device) {
                    self.sources.insert(i, (p.clone(), vs));
                }
            }
        }
        Ok(())
    }

    fn rebuild_bases(&mut self, project: &Project, _asset_paths: &[PathBuf]) -> Result<(), String> {
        self.bases.clear();
        self.fronts.clear();
        self.layouts.clear();
        let (w, h) = (self.canvas_w.max(2), self.canvas_h.max(2));
        let dir = Some(crate::paths::AppPaths::discover().project_dir(&project.id));
        let bg = build_background(w, h, &project.scene, dir.as_deref());
        let assets = project.asset_list();
        let list = if assets.is_empty() { vec![Asset::default()] } else { assets };
        for asset in &list {
            let aw = asset.width.max(1) as f64;
            let ah = asset.height.max(1) as f64;
            let layout = compute_layout(w, h, &project.scene, aw / ah);
            let mut img = bg.clone();
            draw_shadow(&mut img, w, h, &layout);
            draw_frame_back(&mut img, w, h, &layout);
            let base_tex = self.upload_rgb(&img, w, h)?;
            let mut front = img.clone();
            draw_frame_front(&mut front, w, h, &layout);
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for i in 0..(w * h) as usize {
                let a = i * 3;
                let b = i * 4;
                if front[a] != img[a] || front[a + 1] != img[a + 1] || front[a + 2] != img[a + 2] {
                    rgba[b] = front[a];
                    rgba[b + 1] = front[a + 1];
                    rgba[b + 2] = front[a + 2];
                    rgba[b + 3] = 255;
                }
            }
            let front_tex = self.upload_rgba(&rgba, w, h)?;
            self.bases.push(base_tex);
            self.fronts.push(front_tex);
            self.layouts.push(layout);
        }
        self.ensure_offscreen(0, w, h)?;
        self.ensure_offscreen(1, w, h)?;
        Ok(())
    }

    fn upload_rgb(&self, rgb: &[u8], w: u32, h: u32) -> Result<Texture, String> {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            let a = i * 3;
            let b = i * 4;
            if a + 2 < rgb.len() {
                rgba[b] = rgb[a];
                rgba[b + 1] = rgb[a + 1];
                rgba[b + 2] = rgb[a + 2];
                rgba[b + 3] = 255;
            }
        }
        self.upload_rgba(&rgba, w, h)
    }

    fn upload_rgba(&self, rgba: &[u8], w: u32, h: u32) -> Result<Texture, String> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let init = D3D11_SUBRESOURCE_DATA {
                pSysMem: rgba.as_ptr() as *const c_void,
                SysMemPitch: w * 4,
                SysMemSlicePitch: 0,
            };
            let mut tex: Option<ID3D11Texture2D> = None;
            self.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
                .map_err(|e| format!("上传预览贴图失败：{}", e.message()))?;
            let tex = tex.ok_or_else(|| "上传预览贴图失败".to_string())?;
            let mut srv: Option<ID3D11ShaderResourceView> = None;
            self.device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| e.message().to_string())?;
            let srv = srv.ok_or_else(|| "创建贴图视图失败".to_string())?;
            Ok(Texture { texture: tex, srv, w, h })
        }
    }

    fn update_cb(&self, cb: &ID3D11Buffer, bytes: &[u8]) -> bool {
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self.ctx.Map(cb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_err() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.pData as *mut u8, bytes.len().min(256));
            self.ctx.Unmap(cb, 0);
            true
        }
    }

    fn draw_quad(&self, verts: &[Vertex; 6]) {
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self.ctx.Map(&self.vbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_err() {
                return;
            }
            std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, mapped.pData as *mut u8, std::mem::size_of::<[Vertex; 6]>());
            self.ctx.Unmap(&self.vbuf, 0);
            let vb_opt = Some(self.vbuf.clone());
            let stride = std::mem::size_of::<Vertex>() as u32;
            let offset = 0u32;
            self.ctx.IASetVertexBuffers(0, 1, Some(&vb_opt), Some(&stride), Some(&offset));
            self.ctx.Draw(6, 0);
        }
    }

    fn set_pipeline(&self) {
        unsafe {
            let ctx = &self.ctx;
            ctx.IASetInputLayout(&self.input_layout);
            ctx.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.ps_overlay, None);
            let s = self.sampler.clone();
            ctx.PSSetSamplers(0, Some(&[Some(s)]));
            ctx.OMSetBlendState(&self.blend_alpha, None, 0xFFFFFFFF);
            ctx.RSSetState(&self.raster);
        }
    }

    fn set_viewport(&self, x: f32, y: f32, w: f32, h: f32) {
        let vp = D3D11_VIEWPORT {
            TopLeftX: x,
            TopLeftY: y,
            Width: w.max(1.0),
            Height: h.max(1.0),
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        unsafe {
            self.ctx.RSSetViewports(Some(&[vp]));
        }
    }

    fn bind_rtv(&self, rtv: &ID3D11RenderTargetView) {
        unsafe {
            self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        }
    }

    fn draw_texture_quad(&self, tex: &Texture, x0: f32, y0: f32, x1: f32, y1: f32, alpha: f32) {
        unsafe {
            self.set_pipeline();
            self.ctx.PSSetShader(&self.ps_overlay, None);
            let srvs = [Some(tex.srv.clone()), None];
            self.ctx.PSSetShaderResources(0, Some(&srvs));
            let cb = [alpha, 0.0, 0.0, 0.0f32];
            let mut bytes = [0u8; 256];
            for (i, v) in cb.iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            self.update_cb(&self.cb_overlay, &bytes);
            let cbs = self.cb_overlay.clone();
            self.ctx.PSSetConstantBuffers(1, Some(&[Some(cbs)]));
            let verts = Vertex::ndc_quad(x0, y0, x1, y1, self.canvas_w, self.canvas_h);
            self.draw_quad(&verts);
        }
    }

    pub fn render(&mut self, project: &Project, time: f64, _playing: bool) -> Result<(), String> {
        let Some(back_rtv) = self.rtv.clone() else { return Ok(()); };
        let win_w = self.width.max(1);
        let win_h = self.height.max(1);
        let cw = self.canvas_w.max(2);
        let ch = self.canvas_h.max(2);
        let scale = (win_w as f32 / cw as f32).min(win_h as f32 / ch as f32);
        let disp_w = cw as f32 * scale;
        let disp_h = ch as f32 * scale;
        let ox = (win_w as f32 - disp_w) * 0.5;
        let oy = (win_h as f32 - disp_h) * 0.5;

        unsafe {
            self.ctx.ClearRenderTargetView(&back_rtv, &[0.055, 0.06, 0.07, 1.0]);
            self.ctx.OMSetRenderTargets(Some(&[Some(back_rtv.clone())]), None);
            self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: ox,
                TopLeftY: oy,
                Width: disp_w,
                Height: disp_h,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            // 在 backbuffer 上绘制：坐标按画布尺寸映射，视口把画布等比放进窗口。
            let hits = timeline_hits(&project.segments, time);
            if hits.hits.is_empty() {
                self.draw_texture_quad(self.bases.first().ok_or("没有可预览的底图")?, 0.0, 0.0, cw as f32, ch as f32, 1.0);
            } else if let (Some(t), Some(h0), Some(h1)) = (&hits.transition, hits.hits.first(), hits.hits.last()) {
                if hits.hits.len() >= 2 {
                    self.render_transition(project, time, h0, h1, &t.r#type, t.progress, &back_rtv, ox, oy, disp_w, disp_h)?;
                } else {
                    self.render_clip(project, &back_rtv, h0, time, 0.0, 0.0, cw as f32, ch as f32)?;
                }
            } else if let Some(hit) = hits.hits.last() {
                self.render_clip(project, &back_rtv, hit, time, 0.0, 0.0, cw as f32, ch as f32)?;
            }
            // 字幕与标题（始终在最终画布上绘制一次）
            self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: ox,
                TopLeftY: oy,
                Width: disp_w,
                Height: disp_h,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            self.draw_overlays(project, time)?;
            let _ = self.swap.Present(1, DXGI_PRESENT(0));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn render_transition(
        &mut self,
        project: &Project,
        time: f64,
        prev: &TimelineHit,
        next: &TimelineHit,
        ty: &str,
        progress: f64,
        back_rtv: &ID3D11RenderTargetView,
        ox: f32,
        oy: f32,
        dw: f32,
        dh: f32,
    ) -> Result<(), String> {
        let cw = self.canvas_w;
        let ch = self.canvas_h;
        unsafe {
            // A
            let rtv_a = self.rt_a.as_ref().ok_or("缺少转场离屏目标")?.rtv.clone();
            self.bind_rtv(&rtv_a);
            self.set_viewport(0.0, 0.0, cw as f32, ch as f32);
            self.ctx.ClearRenderTargetView(&rtv_a, &[0.055, 0.06, 0.07, 1.0]);
            self.render_clip(project, &rtv_a, prev, time, 0.0, 0.0, cw as f32, ch as f32)?;
            // B
            let rtv_b = self.rt_b.as_ref().ok_or("缺少转场离屏目标")?.rtv.clone();
            self.bind_rtv(&rtv_b);
            self.set_viewport(0.0, 0.0, cw as f32, ch as f32);
            self.ctx.ClearRenderTargetView(&rtv_b, &[0.055, 0.06, 0.07, 1.0]);
            self.render_clip(project, &rtv_b, next, time, 0.0, 0.0, cw as f32, ch as f32)?;

            // 合成到 backbuffer
            self.bind_rtv(back_rtv);
            self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: ox,
                TopLeftY: oy,
                Width: dw,
                Height: dh,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            self.set_pipeline();
            self.ctx.PSSetShader(&self.ps_trans, None);
            let sa = self.rt_a.as_ref().unwrap().srv.clone();
            let sb = self.rt_b.as_ref().unwrap().srv.clone();
            self.ctx.PSSetShaderResources(0, Some(&[Some(sa), Some(sb)]));
            let ty_code: f32 = match ty {
                "dissolve" => 1.0,
                "black" => 2.0,
                "white" => 3.0,
                "push-left" => 4.0,
                "push-right" => 5.0,
                _ => 0.0,
            };
            let mut bytes = [0u8; 256];
            let params = [progress.clamp(0.0, 1.0) as f32, ty_code, 0.0, 0.0f32];
            for (i, v) in params.iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            self.update_cb(&self.cb_trans, &bytes);
            let cb = self.cb_trans.clone();
            self.ctx.PSSetConstantBuffers(2, Some(&[Some(cb)]));
            let verts = Vertex::ndc_quad(0.0, 0.0, cw as f32, ch as f32, cw, ch);
            self.draw_quad(&verts);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn render_clip(
        &mut self,
        project: &Project,
        rtv: &ID3D11RenderTargetView,
        hit: &TimelineHit,
        timeline_t: f64,
        _ox: f32,
        _oy: f32,
        _dw: f32,
        _dh: f32,
    ) -> Result<(), String> {
        let cw = self.canvas_w;
        let ch = self.canvas_h;
        let assets = project.asset_list();
        let ai = hit.asset_index.min(assets.len().saturating_sub(1));
        let seg = match project.segments.get(hit.index) {
            Some(s) => s,
            None => return Ok(()),
        };
        let Some(layout) = self.layouts.get(ai).cloned() else { return Ok(()); };

        unsafe {
            self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: cw as f32,
                Height: ch as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
        }
        // 底图
        if let Some(base) = self.bases.get(ai) {
            self.draw_texture_quad(base, 0.0, 0.0, cw as f32, ch as f32, 1.0);
        }

        // 视频帧
        let frame_srv = if let Some((_, src)) = self.sources.get_mut(&ai) {
            let ctx = self.ctx.clone();
            if src.frame_at(&ctx, hit.source_t) {
                Some((src.srv.clone(), src.flip_v, src.w, src.h))
            } else {
                None
            }
        } else {
            None
        };

        if let Some((srv, flip_v, vw_src, vh_src)) = frame_srv {
            let dur = timeline::timeline_duration(project);
            let sample = exporter::zoom_at_for_asset(
                hit.source_t,
                &project.clicks,
                &project.zoom,
                timeline_t,
                dur,
                Some(seg.asset_index),
            );
            let vis = exporter::visible_rect(sample);
            let crop = sanitize_crop(&seg.crop);
            let eff = effective_source_rect(&crop, vis);
            let sw = vw_src.max(16) as f64;
            let sh = vh_src.max(16) as f64;
            let crop_aspect = ((eff.2 * sw).max(1.0)) / ((eff.3 * sh).max(1.0));
            let mut vw = layout.w;
            let mut vh = layout.w / crop_aspect;
            if vh > layout.h {
                vh = layout.h;
                vw = layout.h * crop_aspect;
            }
            let vx = layout.x + (layout.w - vw) / 2.0;
            let vy = layout.y + (layout.h - vh) / 2.0;
            let anim = animation_at(seg, hit.local_out, cw as f64, ch as f64);
            let rad = seg.rotation.to_radians();
            let rot_scale = if seg.rotation.abs() > 1e-6 { rotation_cover_scale(seg.rotation, crop_aspect) } else { 1.0 };
            let grade_bf = (1.0 + project.scene.brightness.clamp(-100.0, 100.0) / 100.0) as f32;
            let grade_cf = (1.0 + project.scene.contrast.clamp(-100.0, 100.0) / 100.0) as f32;
            let grade_sat = (1.0 + project.scene.saturation.clamp(-100.0, 100.0) / 100.0) as f32;
            let hue = project.scene.hue.clamp(-180.0, 180.0).to_radians() as f32;
            let grade_active = if project.scene.brightness != 0.0
                || project.scene.contrast != 0.0
                || project.scene.saturation != 0.0
                || project.scene.hue != 0.0
            {
                1.0f32
            } else {
                0.0f32
            };
            let vig = (project.scene.vignette / 100.0).clamp(0.0, 1.0) * 0.72;
            let grain = (project.scene.grain / 100.0).clamp(0.0, 1.0);
            let spot_strength = (project.scene.spotlight / 100.0).clamp(0.0, 1.0);
            let mut spot = [0.0f32; 4];
            spot[3] = spot_strength as f32;
            if spot_strength > 0.0 {
                let mut best: Option<(&ClickEvent, f64)> = None;
                for c in &project.clicks {
                    if !c.enabled || c.asset_index != seg.asset_index {
                        continue;
                    }
                    let dt = hit.source_t - c.t;
                    if !(0.0..=1.2).contains(&dt) {
                        continue;
                    }
                    if best.map_or(true, |(bc, _)| c.t > bc.t) {
                        best = Some((c, dt));
                    }
                }
                if let Some((c, dt)) = best {
                    let s = |a: f64, b: f64, x: f64| if b <= a { if x >= b { 1.0 } else { 0.0 } } else { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
                    let fade = s(0.0, 0.12, dt) * (1.0 - s(0.75, 1.2, dt));
                    if fade > 0.002 {
                        let nx = ((c.x - eff.0) / eff.2.max(1e-4)) as f32;
                        let ny = ((c.y - eff.1) / eff.3.max(1e-4)) as f32;
                        spot = [nx, ny, fade as f32, spot_strength as f32];
                    }
                }
            }
            let stroke = ((cw as f64 * 0.0012) as f32).max(1.0);
            let mut cb = [0f32; 64];
            // tex_rect (0..3)
            cb[0] = eff.0 as f32;
            cb[1] = eff.1 as f32;
            cb[2] = eff.2 as f32;
            cb[3] = eff.3 as f32;
            // grade (4..7)
            cb[4] = grade_bf;
            cb[5] = grade_cf;
            cb[6] = grade_sat;
            cb[7] = hue.cos();
            // grade2 (8..11)
            cb[8] = hue.sin();
            cb[9] = vig as f32;
            cb[10] = grain as f32;
            cb[11] = 0.0;
            // spot (12..15)
            cb[12..16].copy_from_slice(&spot);
            // flags (16..19)
            cb[16] = anim.alpha;
            cb[17] = project.scene.flip_h as u8 as f32;
            cb[18] = project.scene.flip_v as u8 as f32;
            cb[19] = (timeline_t * 1000.0).round() as f32;
            // rectinfo (20..23)
            cb[20] = layout.w as f32;
            cb[21] = layout.h as f32;
            cb[22] = layout.radius as f32;
            cb[23] = anim.scale;
            // anim (24..27) dx, dy, vw, vh
            cb[24] = anim.dx;
            cb[25] = anim.dy;
            cb[26] = vw as f32;
            cb[27] = vh as f32;
            // extra (28..31) vx(local), vy(local), stroke, flipVideoV
            cb[28] = (vx - layout.x) as f32;
            cb[29] = (vy - layout.y) as f32;
            cb[30] = stroke;
            cb[31] = flip_v as u8 as f32;
            // rotv (32..35)
            cb[32] = rot_scale as f32;
            cb[33] = rad.cos() as f32;
            cb[34] = rad.sin() as f32;
            cb[35] = grade_active;

            let mut bytes = [0u8; 256];
            for (i, v) in cb.iter().enumerate() {
                if i * 4 + 4 <= 256 {
                    bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
                }
            }
            unsafe {
                self.set_pipeline();
                self.ctx.PSSetShader(&self.ps_video, None);
                self.ctx.PSSetShaderResources(0, Some(&[Some(srv), None]));
                self.update_cb(&self.cb_video, &bytes);
                let cbuf = self.cb_video.clone();
                self.ctx.PSSetConstantBuffers(0, Some(&[Some(cbuf)]));
                let verts = Vertex::ndc_quad(
                    layout.x as f32,
                    layout.y as f32,
                    (layout.x + layout.w) as f32,
                    (layout.y + layout.h) as f32,
                    cw,
                    ch,
                );
                self.draw_quad(&verts);
            }
        }

        // 样机前框 / 顶栏
        if let Some(front) = self.fronts.get(ai) {
            self.draw_texture_quad(front, 0.0, 0.0, cw as f32, ch as f32, 1.0);
        }
        Ok(())
    }

    fn ensure_fonts(&mut self) {
        if self.fonts.is_none() {
            self.fonts = Some(FontSet::load());
        }
    }

    fn draw_overlays(&mut self, project: &Project, time: f64) -> Result<(), String> {
        let w = self.canvas_w;
        let h = self.canvas_h;
        let wf = w as f64;
        let hf = h as f64;
        let scene = project.scene.clone();
        let smooth = |a: f64, b: f64, x: f64| -> f64 {
            if b <= a {
                return if x >= b { 1.0 } else { 0.0 };
            }
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        // 字幕
        for cap in &project.captions {
            if time < cap.start || time > cap.end {
                continue;
            }
            let enter = smooth(cap.start, cap.start + 0.18, time);
            let exit = 1.0 - smooth(cap.end - 0.16, cap.end, time);
            let alpha = (enter * exit).clamp(0.0, 1.0) as f32;
            if alpha <= 0.001 {
                continue;
            }
            let key = format!(
                "{}|{:?}|{}|{}",
                cap.id,
                scene,
                cap.text,
                cap.text2.as_deref().unwrap_or("")
            );
            let need_build = self.captions.get(&cap.id).map(|e| e.key != key).unwrap_or(true);
            if need_build {
                self.ensure_fonts();
                let layer = {
                    let fonts = self.fonts.as_ref().unwrap();
                    build_caption_layer(wf, hf, &cap.text, cap.text2.as_deref(), &scene, fonts)
                };
                let rgba = premultiplied_rgba(&layer.data);
                let tex = self.upload_rgba(&rgba, layer.lw as u32, layer.lh as u32)?;
                self.captions.insert(
                    cap.id.clone(),
                    CapEntry { key, tex, box_w: layer.box_w, box_h: layer.box_h },
                );
            }
            let Some(entry) = self.captions.get(&cap.id) else { continue };
            let offset_y = (1.0 - enter) * hf * 0.012;
            let bottom = hf * (scene.caption_bottom / 100.0);
            let x = (wf / 2.0 - entry.box_w as f64 / 2.0).round() as f32 - CAP_PAD as f32;
            let y = ((bottom - entry.box_h as f64 + offset_y).round() as f32) - CAP_PAD as f32;
            let x1 = x + entry.tex.w as f32;
            let y1 = y + entry.tex.h as f32;
            self.draw_texture_quad(&entry.tex, x, y, x1, y1, alpha);
        }
        // 标题
        for title in &project.titles {
            let Some(anim) = title_anim_state(title, time) else { continue };
            if title.text.trim().is_empty() && title.subtext.trim().is_empty() {
                continue;
            }
            let key = format!(
                "{}|{:?}|{:?}",
                title.id,
                scene,
                serde_json::to_string(title).unwrap_or_default()
            );
            let need_build = self.titles.get(&title.id).map(|e| e.key != key).unwrap_or(true);
            if need_build {
                self.ensure_fonts();
                let raster = {
                    let fonts = self.fonts.as_ref().unwrap();
                    build_title_raster(wf, hf, title, fonts)
                };
                if let Some(raster) = raster {
                    let rgba = premultiplied_rgba(&raster.data);
                    let tex = self.upload_rgba(&rgba, raster.lw as u32, raster.lh as u32)?;
                    self.titles.insert(
                        title.id.clone(),
                        TitleEntry {
                            key,
                            tex,
                            box_w: raster.box_w,
                            box_h: raster.box_h,
                            fs: raster.fs,
                        },
                    );
                }
            }
            let Some(entry) = self.titles.get(&title.id) else { continue };
            let sc = anim.scale.max(0.05) as f32;
            let cx = (wf * title.x.clamp(0.0, 100.0) / 100.0) as f32;
            let cy = (hf * title.y.clamp(0.0, 100.0) / 100.0) as f32 + anim.dy_em as f32 * entry.fs;
            let tw = entry.tex.w as f32 * sc;
            let th = entry.tex.h as f32 * sc;
            let x = (cx - tw * 0.5).round();
            let y = (cy - th * 0.5).round();
            self.draw_texture_quad(&entry.tex, x, y, x + tw, y + th, anim.alpha.clamp(0.0, 1.0));
        }
        Ok(())
    }
}

fn premultiplied_rgba(layer: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(layer.len());
    for v in layer {
        out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    out
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

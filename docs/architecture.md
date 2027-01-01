# 星幕 StarVeil · 架构说明

## 1. 总览

```
┌──────────────────────────── 前端 React + TypeScript ────────────────────────────┐
│  HomeView      RecordView        EditorView                                    │
│  项目列表       来源/参数/倒计时     LeftPanel · Monitor(WebGL2) · Timeline    │
│                                   Inspector · ExportDialog                     │
│         Zustand store: app / editor(撤销重做) / media                          │
│         lib: scene compose composeGl zoom srt edit presets color thumbs …      │
│         lib/__tests__: vitest 单测（131 项）                                     │
└───────────────────────────────┬─────────────────────────────────────────────────┘
                   invoke / event │ tauri.ts（同时提供浏览器演示模式）
┌───────────────────────────────┴─────────────────────────────────────────────────┐
│                             Rust 后端（Tauri 2）                                 │
│  commands.rs  工程 CRUD、导入、录制命令、导出命令、文本读写                         │
│  recorder.rs  WGC 抓帧 → FrameSink → pacer 定速 → ffmpeg stdin → raw.mp4         │
│  input_hook.rs WH_MOUSE_LL 低级钩子 → ClickEvent（归一化） / Marker               │
│  audio.rs     cpal 麦克风 + WASAPI loopback → mic.wav / sys.wav → 混音             │
│  sources.rs   显示器 / 窗口枚举                                                    │
│  exporter.rs  逐帧合成器（背景→阴影→运镜→描边→涟漪→字幕→标题）→ ffmpeg 编码        │
│  ffmpeg.rs    定位 ffmpeg、无窗口子进程、探测视频元数据                              │
└──────────────────────────────────────────────────────────────────────────────────┘
```

**设计原则**

1. **原始素材与成片分离**：录制只保存一份 H.264 原始画面（`video.mp4`）和一份 `project.json`；运镜、场景、字幕都是「非破坏性」参数，仅在预览和导出时合成。
2. **同一套几何，两处实现**：前端 `scene.ts / zoom.ts / compose.ts / composeGl.ts` 负责实时预览，Rust `exporter.rs` 负责离线导出，公式逐项对齐（见 §5）。
3. **预览即真相**：首页 Hero 与剪辑台预览都用 `<video>` 取当前时间帧，在 Canvas 上用同一套 `renderStage` 实时合成，所见即所得。v0.18.8 起剪辑台大屏默认由 WebGL2 合成器（`composeGl.ts`）在 GPU 上画画面与外框，文字 / 涟漪叠在独立 2D 画布上；不支持 WebGL2 时回退 Canvas 2D `renderStage`。
4. **预览播放不按墙钟强推**（v0.10.3）：预览时间线由主视频真实 `currentTime` 反推，seek 单飞且只保留最新目标；下一片段提前预载到备用轨，切镜换轨、转场双轨淡化，视频缓冲时时间线原地等待并保留上一帧，绝不把舞台刷成「等待画面」。

## 2. 录制管线

```
WGC (windows-capture 2.0.1, 自由线程)
      │  on_frame_arrived(RGBA8)             MinimumUpdateInterval ≈ 帧间隔/2
      ▼
 FrameSink.latest: Mutex<Option<FrameData>>   ← 只保留最新一帧（覆盖式）
      │
 pacer 线程（固定节拍 1/fps，Instant 累加）
      │  取最新帧；静止时复用 last_frame；暂停时跳过写入
      ▼
 ffmpeg.exe -f rawvideo -pix_fmt rgba -s WxH -r fps -i pipe:0 -c:v libx264 -crf …
      ▼
 raw.mp4（恒定帧率，不会掉帧导致时间线错位）
```

同时进行的旁路：

- **音频**：`AudioSession::start` 在录制目录写 `mic.wav`（cpal，重采样到 48 kHz 立体声 16-bit）与 `sys.wav`（WASAPI loopback，混音格式直接拷贝 / 转 i16）。结束时 `AudioFiles` 只返回有效（> 0.1 s）的轨道。
- **点击**：`input_hook.rs` 的低级鼠标钩子把屏幕物理坐标按捕获区域（显示器或窗口外接矩形）归一化到 `[0,1]`，时间取「排除暂停」的有效时间；每次点击 emit `recording:event { kind:"click", count, t }`。未启用「点击自动运镜」时不安装钩子。
- **暂停**：`paused` 原子量控制 pacer 不写帧；`HookData.set_paused` 把暂停时长从点击时间中扣除。

**结束录制** `stop_recording`：

1. 卸钩子（`PostThreadMessage(WM_QUIT)` + join）→ 停 WGC（`CaptureControl::stop`）→ `stopping=true` 并 join pacer，pacer 关闭 ffmpeg stdin 等待其落盘。
2. 若有音频：`ffmpeg -i raw.mp4 -i mic.wav [-i sys.wav] [-filter_complex "[1:a][2:a]amix=…"] -c:v copy -c:a aac -b:a 160k -shortest video.mp4`；失败时退回无声 `raw.mp4 → video.mp4`，保证内容不丢。
3. 组装 `Project`：`asset.duration = frames_written / fps`，`segments=[0,duration]`，`clicks / markers` 过滤到时长内，默认 `Scene` 与 `ZoomStyle`，写 `project.json`，清理临时文件。

> 为什么不用 `MinimumUpdateInterval` 直接控帧率？WGC 只在画面变化时回调，静止时没有帧。用 pacer 按真实时间重发最新帧，才能得到严格恒定帧率的素材，后续预览与导出才能把「点击时间」准确对上画面。

## 3. 工程数据模型（`project.json`，camelCase）

```jsonc
{
  "id": "prj_ab12cd34ef", "name": "星幕 · 三分钟上手",
  "createdAt": "…", "updatedAt": "…",
  "asset": { "file": "video.mp4", "name": "开场", "width": 1920, "height": 1080, "duration": 42.0, "fps": 30, "hasAudio": true },
  "assets": [                                                     // 同一工程的多条素材；asset 始终等于 assets[0]
    { "file": "video.mp4", "name": "开场", "width": 1920, "height": 1080, "duration": 42.0, "fps": 30, "hasAudio": true },
    { "file": "source_2.mp4", "name": "演示", "width": 1920, "height": 1080, "duration": 12.0, "fps": 30, "hasAudio": false }
  ],
  "clicks":   [{ "id": "clk_…", "t": 2.2, "x": 0.12, "y": 0.3, "button": "left", "enabled": true, "assetIndex": 0 }],
  "segments": [{ "id": "seg_…", "start": 0, "end": 42.0, "assetIndex": 0 }],     // 时间线顺序 = 源时间拼接顺序；assetIndex 指向所属素材
  "captions": [{ "id": "cap_…", "start": 1.0, "end": 4.0, "text": "主行", "text2": "Second line" }],
  "titles": [{ "id": "ttl_…", "text": "主标题", "subtext": "副标题", "start": 1.0, "end": 4.2,
               "x": 50, "y": 40, "size": 8.4, "color": "#FFFFFF", "bgColor": "#0B1220", "bgOpacity": 0,
               "bold": true, "align": "center", "enter": "rise", "exit": "fade", "animDuration": 0.45 }],
  "markers":  [{ "id": "mrk_…", "t": 12.3, "label": "口误" }],
  "scene":  { "ratio": "16:9", "bgFrom": "#22397D", "bgTo": "#080D1F", "bgAngle": 160,
              "padding": 3.2, "radius": 2.2, "shadow": 45, "showClicks": true,
              "captionSize": 4.4, "captionBg": 73, "captionBottom": 88.5, "captionColor": "#FFFFFF" },
  "zoom":   { "enabled": true, "mode": "classic", "scale": 1.9, "dwell": 2.4, "easing": "silky" }
}
```

- **时间线模型**：`segments` 是一组连续拼接的源区间；每条片段通过 `assetIndex` 指向 `assets` 中的源素材（缺省 0，旧工程只有 `asset` 时自动归一为一条素材）；时间线时间 `T → 源时间 S` 由 `timelineToSource` 计算。预览播放器按播放头所在片段切换到对应素材源并 seek，导出按素材逐段解码。
  - `edit.ts` 的非破坏编辑会同步平移 / 截断 / 移除受影响的字幕与标记：向内修剪裁掉越界部分，向外扩回先插回空白再顺延，删除区间 / 分割片段同理；每次操作都可整体撤销。
  - 字幕条可按住平移（最短 0.2 s），选中后拖两端手柄改入出点，距播放头 8 px 内自动吸附并显示毫秒提示；整段手势只记一步撤销。
- **运镜**基于**源时间**触发（点击的 `t` 是源时间），所以切掉口误不会让运镜错位。
- **字幕**基于**时间线时间**（字幕属于成片节奏）。
- Rust 侧 `model.rs` 用 `#[serde(rename_all="camelCase")]` 完整镜像；字段均有 `#[serde(default)]` 以便向前兼容。

## 4. 命令与事件

| 命令 | 参数 | 返回 |
| --- | --- | --- |
| `list_sources` | — | `{ monitors[], windows[] }` |
| `get_ffmpeg` | — | `{ ok, path, version }` |
| `list_projects` | — | `Project[]`（按 `updatedAt` 降序） |
| `save_project` | `{ project }` | `()` |
| `delete_project` | `{ id }` | `()` |
| `import_video` | `{ srcPath }` | `Project`（复制到工程目录并探测元数据） |
| `add_video_asset` | `{ projectId, srcPath }` | `Asset`（追加素材：原始文件直接收进工程，同盘硬链接优先、否则跨盘复制，存为 `source_N.<原扩展名>`，不改 `project.json`，由前端追加并保存） |
| `ensure_asset_preview` | `{ projectId, assetIndex }` | `PreviewPrep`（确保追加素材有可预览文件：轻量兼容原文件直接播，否则生成 `preview_2.mp4`… 轻量代理并缓存） |
| `inspect_import_videos` | `{ paths }` | `ImportVideoCandidate[]`（探测待导入视频的元数据，用 FFmpeg 抽帧生成封面缓存并暂放行本地预览） |
| `asset_poster` | `{ projectId, assetIndex }` | `string`（工程素材的 FFmpeg 封面缓存路径，供素材列表在 WebView 无法解码时兜底显示） |
| `asset_thumbs` | `{ projectId, assetIndex, count? }` | `string[]`（工程素材的 12 张时间线胶片条缓存路径，最多 4 路并发抽帧） |
| `cancel_asset_thumbs` | — | `()`（开始播放时取消正在后台运行的时间线抽帧，暂停后由前端重试补齐） |
| `get_autostart` | — | `boolean`（当前用户注册表 Run 项是否存在星幕自启动项） |
| `set_autostart` | `{ enabled }` | `()`（写入 / 移除 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `StarVeil` 项；写入命令带 `--autostart`） |
| `start_recording` | `{ req: RecordRequest }` | `{ projectId }` |
| `pause_recording` | `{ paused }` | `()` |
| `add_recording_marker` | — | `()` |
| `stop_recording` | — | `Project`（同时隐藏悬浮岛、唤回主窗口并广播 `recording:finished`） |
| `cancel_recording` | — | `()`（同时隐藏悬浮岛、唤回主窗口并广播 `recording:cancelled`） |
| `recording_status` | — | `RecordingSnapshot \| null`（悬浮岛轮询当前计时 / 暂停 / 点击 / 标记数） |
| `begin_recording_presentation` | `{ monitorX, monitorY, monitorWidth, monitorHeight, position }` | 显示录制悬浮岛并隐藏主窗口 |
| `exit_recording_presentation` | — | 隐藏悬浮岛并恢复主窗口 |
| `export_project` | `{ project, options }` | `{ ok, path }` |
| `cancel_export` | — | `()` |
| `read_text_file` / `write_text_file` | `{ path[, content] }` | `string` / `()` |

耗时命令（`import_video`、`start/stop/cancel_recording`、`export_project`、文件读写）都在 `spawn_blocking` 线程执行，避免阻塞主线程。

| 事件 | 负载 |
| --- | --- |
| `recording:event` | `{ kind: "click" \| "marker" \| "error" \| "state" \| "paused", count?, t?, message?, paused? }` |
| `recording:finished` | `Project`（主窗口收到后打开新工程） |
| `recording:cancelled` | `()`（主窗口收到后回到录制设置页） |
| `recording:island-shown` / `recording:island-hidden` | `()`（悬浮岛据此重置 / 开始或停止轮询） |
| `export:progress` | `{ percent: 0–100, stage, message? }` |

## 5. 合成规范（预览与导出逐项对齐）

常量单位：画布 `(W,H)`，源尺寸 `(sw,sh)`，`srcAspect = sw/sh`，`minSide = min(W,H)`。

1. **画布尺寸** `canvasSize(ratio, height)`：以 **1080p 基准表**为准等比缩放，宽高一律偶数：16:9→1920×1080、9:16→1080×1920、1:1→1080×1080、4:3→1440×1080、21:9→2520×1080；720p 取 2/3（9:16→720×1280、21:9→1680×720），2160p 翻倍。前端预览、Rust 导出与 Android 端共用这张表（v0.3.0 修复：旧版前端把 9:16 1080p 显示成 1080×1920，导出却只有 608×1080）。
2. **内容框** `computeLayout`：
   - `pad = padding/100 · minSide`，盒 = `[pad, W-pad] × [pad, H-pad]`；
   - 画面在盒内 contain 居中得 `(x, y, w, h)`；
   - `radius = radius/100 · min(w,h)`；
   - `strength = shadow/100`：`shadowBlur = strength·minSide·0.075`，`shadowOffsetY = strength·minSide·0.028`，`shadowAlpha = strength·0.62`。
3. **背景**：把 `bgAngle` 转成方向向量，全画布投影得到线性渐变 `bgFrom→bgTo`（区间 `±0.62·max(W,H)`），再叠两处径向光晕（§设计系统 2.4）。
4. **取景** `zoomAt(t)`：
   - 启用且 `enabled` 的点击按 `t` 排序；相邻间隔 `≤ dwell + zoomOut·0.55` 合并为一个会话；
   - 会话 `start=first.t`，`holdEnd=last.t+dwell`，`end=holdEnd+zoomOut`；
   - `k = smootherstep(start, start+zoomIn, t) × (1 − smootherstep(holdEnd, end, t))`，`z = 1 + (scale−1)·k`；
   - 焦点先取第一次点击，然后对会话内后续点击按 `smootherstep(c.t−pan·0.35, c.t+pan·0.65, t)` 逐次 lerp；
   - 不在任何会话内时 `z=1, fx=fy=0.5`；
   - **连续（flow）模式**：在 `z` 基础上叠加少量随平移增强的推近——`panBoost = max(smootherstep(c.t−pan·0.35, c.t+pan·0.65, t))`（多个连续点击取最大），`z_eff = min(3.2, z + 0.08 · panBoost)`。单次点击没有平移时与经典模式一致（v0.3.0 修复：旧版 `min(scale+0.08, z)` 实际恒等于 `z`，连续模式没有效果）。
   - `visibleRect`：`w=h=1/z`，`x=clamp(fx−w/2, 0, 1−w)`，`y` 同理。预览直接把源帧按 `vis` 归一化矩形绘制到内容框；导出先整数裁剪再 CatmullRom 缩放。
5. **圆角与阴影**：导出用圆角矩形有向距离场（SDF）做抗锯齿裁剪；阴影 = 偏移后的同形状 SDF，`smoothstep` 衰减范围 `1.75·blur`。预览对应 CSS `box-shadow` / canvas 阴影。
6. **玻璃描边**：沿内容边界 1px 内描 `rgba(255,255,255,0.10)`，线宽 `max(1, 0.0012·W)`。
7. **点击涟漪**（`srcT` 基准，显示在内容框内并随圆角裁剪）：`dt = srcT − c.t ∈ [0, 0.72]`，`p = dt/0.72`，`ringR = (0.014 + 0.05·(1−(1−p)³))·unit`（`unit = w/srcAspect > h ? h : w/srcAspect`）；外环 `rgba(232,220,255, 0.85·(1−p)^1.4)`，线宽 `max(1.5, unit·0.0075)`；内圈柔光半径 `0.55·ringR`，`rgba(190,168,255, 0.14·alpha)`；中心星点半径 `0.011·unit`，`rgba(255,250,240, 0.95·alpha)`。点击坐标须落在当前可见矩形内。
8. **帧率**：录制（`recorder.rs`「`req.fps.clamp(15, 240)`」）、导出（`exporter.rs::clamp_out_fps`）与前端滑杆统一 15–240 fps 整数步进；前端 `fps.ts` 负责夹取与按素材帧率取默认（常用 24 / 30 / 50 / 60 / 90 / 120 / 144 / 165 / 180 / 185 / 240），Rust 两端对越界值兜底，`ffmpeg.rs::parse_fps_token` 接受 1–240 fps 的探针结果。
9. **字幕**（时间线时间基准）：进入 `smoothstep(start, start+0.18, T)`，退出 `1 − smoothstep(end−0.16, end, T)`，`offsetY = (1−enter)·0.012·H`；`fs = round(H·captionSize/100)`，副行 `0.68·fs`；`padX=0.55fs, padY=0.30fs, lineH1=1.22fs, lineH2=1.35fs`；底框宽 `min(0.92W, max(w1,w2)+2padX)`、高 `2padY+lineH1(+0.92·lineH2)`，圆角 `0.26fs`，底色 `rgba(9,7,18, captionBg/100)`，描边 `rgba(255,255,255,0.08)`；副行透明度 ×0.82；超宽时按比例缩小字号。

**音轨**：每个 segment 用 `atrim=start:end,asetpts=PTS-STARTPTS,apad=whole_dur=<该段成片时长>` 后 `concat=n=N:v=0:a=1` 得到 `[aout]`，与视频共用 `-shortest`。`apad` 补齐解码尾帧可能少出的几毫秒，避免多段拼接时音画逐渐漂移；M4A 导出走同一组滤镜，因此也可取消。

## 6. 导出管线（Rust）

```
export_project(options)
 ├─ 仅音频（format="m4a"）→ ffmpeg -filter_complex atrim/concat -c:a aac → .m4a
 └─ 视频
     ├─ 一次预计算：画布尺寸 / layout / 背景+阴影合成底图 base（逐帧 clone，不再重画模糊）/ 字体句柄
     ├─ timeline_offsets(segments, fps)：每段按「输出帧数 / fps」累计成片起点 out_offsets[i]
     ├─ 启动编码器 ffmpeg：rawvideo rgb24 stdin → libx264 → out.mp4（带音频滤镜输入 video.mp4）
     ├─ 对每个 segment i：
     │    ├─ 段长 out_len = seg_out_frames(len, fps) = round(len · fps)
     │    ├─ Decoder：ffmpeg -ss (seg.start-0.4) -i video.mp4 -f rawvideo rgb24 pipe stdout
     │    └─ 对每个输出帧 j（0 ≤ j < out_len）：
     │         localT = j / out_fps，srcT = min(seg.start + localT, seg.end)
     │         timelineT = out_offsets[i] + localT        ← 成片时间，供字幕/涟漪定位
     │         targetIdx = floor(srcT · src_fps)；顺序丢帧直到对齐（高帧率输出复用当前帧）
     │         源解码到 EOF 时回退到最后一帧（不再跳过该段），保证输出时长与音轨一致
     │         Composer::render(srcT, timelineT, frame) → RGB24 字节
     │         write_all 到编码器 stdin
     │         每 ~2% emit export:progress
     ├─ 关闭 stdin → 等待编码器 → 校验输出文件
     └─ 取消：cancel 原子量 → kill 解码器/编码器、删除半成品、Err("已取消导出")
```

- **字幕图层缓存**：每张字幕按其 `id` 渲成预乘 alpha 的 RGBA f32 图层（含底框与描边），逐帧按 `enter/exit/offsetY` 整层合成，避免每帧重复排版。
- **标题图层（v0.18.0）**：独立 `titles` 数组按时间线时间叠加，渲染顺序在字幕之后；布局几何在 `src/lib/titles.ts` / `compose.ts drawTitleLayer`、`src-tauri/src/exporter.rs build_title_raster / composite_title` 与 `FrameRenderer.drawTitles` 三端一致：`fs = max(10, H·size/100)`，超宽按 `0.86W` 等比缩小，行高 1.18fs、副标题 0.46fs 与 1.35 行高，内边距 `(0.62fs, 0.34fs)`，圆角 `min(0.34·boxH, 0.42fs)`；带固定偏移轻投影。动画 `title_anim_state`：入场用 `easeOutCubic`（淡入按线性进度；上浮 +0.55em；缩放 0.86→1），出场用剩余比例做 `easeInCubic`（淡出 / 上浮 −0.35em / 缩放 1→0.86）。Rust 导出器按标题 `id` 缓存预乘 RGBA f32 图层，静止帧 1:1 直贴，动画帧用双线性缩放合成。
- **字体**：`C:\Windows\Fonts\msyhbd.ttc`（主行）/ `msyh.ttc`（副行，回退 `simhei.ttf` / `simsun.ttc`），加载失败时跳过字幕但不中断导出。
- **成片时间对齐**：v0.3.0 修复——旧版 `timelineT` 直接用源时间 `seg.start + j/fps`，剪掉片头或删除片段后字幕动画整体错位；现在统一用 `timeline_offsets` 的段起点 + 段内局部时间，与 `edit.ts` 的 `sourceToTimeline` 一致。
- **性能**：2 核环境下以 1080p 输出约 8–15 fps 合成速度（取决于源分辨率与字幕数）；预计算背景+阴影底图 `base` 与布局，帧循环内只做裁剪 / 缩放 / 局部混合。
- **原子写盘**：`save_project` 与 `import_video` 写 `project.json` 先写 `.tmp` 再 `rename`，写一半断电或崩溃不会破坏原工程。

## 7. 前端状态与撤销重做

- `store/app.ts`：视图路由（home / record / editor）、弹窗、全局 Toast、FFmpeg 状态。
- `store/editor.ts`：`project`、`t`、播放状态、选中对象与 `pickingFocus`（在预览画面拾取焦点模式）；`mutate(draft => …)` 作为唯一修改入口，自动压入历史栈（上限 80 步）；拖拽等连续手势用 `gesture` 标记合并为一步撤销，`endGesture()` 收尾；`undo()/redo()` 按快照恢复并用 `sanitizedSelection` 修正已失效的选中项；`updateProject` 去抖后自动保存。
- **预览拾取焦点**：Monitor 的「拾取焦点」把画布点击按当前 `zoomAt(t)/visibleRect` 反算成源画面归一化坐标，直接写入点击记录，所见即所得。
- **取色器**：`ColorPickerDialog` + `lib/color.ts`（HSV ↔ HEX、亮度计算，与 Android `ColorMath` 同算法），用于渐变起止色与字幕颜色；替代原生 `<input type="color">`。
- `store/media.ts`：预览用的 `<video>` 元数据与当前帧抓取（`requestVideoFrameCallback` 优先）。
- 浏览器直接打开时 `tauri.ts` 自动进入 **演示模式**：使用内置 `DEMO_PROJECT` 与 `public/demo/demo.webm`，无需后端也能体验完整编辑与模拟导出；在 Tauri WebView 里则调用真实命令。

## 8. 线程模型（Rust）

| 线程 | 职责 | 结束方式 |
| --- | --- | --- |
| WGC 捕获线程（windows-capture 内部） | 回调 `on_frame_arrived` 写 `FrameSink.latest` | `CaptureControl::stop` |
| `starveil-pacer` | 定速取帧写 ffmpeg | `stopping=true` + join |
| `starveil-mouse-hook` | `SetWindowsHookEx(WH_MOUSE_LL)` + 消息循环 | `PostThreadMessage(WM_QUIT)` + join |
| mic / sys 音频线程 | 写 WAV 直到 stop 标志 | `AudioSession::finish/abort` |
| `spawn_blocking`（Tokio） | 命令里的文件、录制收尾、导出等阻塞任务 | 任务完成 / cancel 标志 |

共享状态：`AppState { recording: Mutex<Option<RecordingSession>>, cancel_export: Arc<AtomicBool>, exporting: AtomicBool }`。

## 9. 开机自启动（v0.17.0）

- `src-tauri/src/autostart.rs`：通过当前用户的 Windows `Run` 注册表项管理开机自启动，默认开启；偏好保存在前端 `localStorage`，启动时同步到系统，用户关闭后不会再次写回。由自启动拉起时进程带 `--autostart` 参数，`lib.rs` 的 setup 会创建托盘并隐藏主窗口驻留后台。浏览器演示模式为无操作桩。

## 10. 三条设计与工程原则

1. **点击是最好的镜头语言**：把光标轨迹当剪辑素材，而不是事后手动打关键帧——产品提供两种运镜风格 + 三档节奏预设，并在剪辑台可视化每一次运镜。
2. **画布是一块「舞台」**：录屏内容放在带圆角、阴影与渐变背景的画布上，立刻有了发布质感——用 Rust 离线 SDF 合成，支持 4K 与逐帧涟漪。
3. **原始素材不动**：所有效果是参数化的、可撤销的——StarVeil 的 `project.json` 完全独立于画面，录制原片与导入素材统一进同一模型。
## 11. 自动化测试与 CI

| 位置 | 内容 | 数量 |
| --- | --- | --- |
| `src/lib/__tests__/*.test.ts`（Vitest） | `color`（HEX/HSV 往返、亮度）、`edit`（修剪/扩回/删区间/移动字幕的涟漪语义）、`zoom`（会话、连续模式 panBoost）、`srt`（解析/序列化往返）、`format`（毫秒取整、`safeFileName`）、`presets`（校验/重名序号/容量上限）、`scene`（画布基准表、布局）、`fps`（15–240 夹取、素材帧率取默认、120 / 165 / 185 / 240 常用预设）、`update`（字节/速度格式化、发布说明清理、进度百分比）、`preview`（预览引擎 seek 单飞 / 缓冲等待 / 切镜 / 转场 / 变速 / 播放拒绝 / 片尾 / 时间线签名）、`titles`（预设 / 限幅 / 动画 / 时间线联动）、`composeGl`（WebGL 调色矩阵顺序、叠加层活跃判断）、`version`（开发阶段 0.x 版本约束） | 19 个文件 / 131 项，随 `npm test` |
| `src-tauri/src/exporter.rs` `#[cfg(test)]` | `zoom_at`（恒等/单次/连续 boost）、`visible_rect`、`canvas_size` 基准表、`compute_layout`、`hex_rgb`、`build_audio_filter`（含 `apad`）、`timeline_offsets`（剪片头/多段）、段帧数取整、导出帧率夹取 15–240、高帧率 x264 预设选择、`updater`（SemVer 比较与 1.0.0 上限、Release JSON / Releases 列表解析与 1.x/预发布过滤、下载源 URL 白名单、SHA-256 digest 解析、安装包名校验、防缓存接口地址） | 随 `cargo test --lib` |
| `src-tauri/src/ffmpeg.rs` `#[cfg(test)]` | 探测输出解析（普通 / NTSC 分数帧率 / 无音频 / 错误与 NaN 时长 / 帧率范围校验）、编码与像素格式解析、WebView 预览兼容方案（可直放 / 重封装 / 转码） | 随 `cargo test --lib` |

GitHub Actions `.github/workflows/build.yml` 在 `windows-latest` 上依次执行：`npm ci` → `npm test`（Vitest）→ `npm run build` → `cargo test --lib` → `npm run tauri build` → 上传 `starveil-desktop-windows-x64`（NSIS 安装包）。推 `v*` 标签时自动创建 Release 并附加安装包。

## 12. 版本更新（v0.4.0）

- **后端**：`src-tauri/src/updater.rs`（`check_update` / `download_update` / `cancel_update_download` / `install_update`）+ `winhttp.rs`（原生 WinHTTP：系统代理、HTTPS、手动跟随最多 6 次重定向、连接/接收超时、Range 请求、Content-Type 与 Content-Range 读取）。检查更新在 GitHub API 直连失败时依次走 `gh-proxy.com` / `gh-proxy.org` 兜底；下载按 2 MiB 分块 Range 请求，遇到连接/读取超时、过慢线路、返回 HTML、分段不一致自动换源，失败或取消保留 `.part` 续传，完成校验大小、SHA-256 与 PE `MZ` 头后原子重命名。下载目录为 `%APPDATA%/cn.wangstares.starveil/updates/v<version>/`。
- **前端**：`src/store/update.ts` 维护更新状态机（idle → checking → available → downloading → verifying → ready/error），`UpdateDialog.tsx` 展示版本对比、自动检查/下载开关、更新说明、单条下载进度与浏览器兜底入口；`HomeView` 左下角常驻入口显示进度，就绪时点击即可启动安装。
- **防漏检（v0.10.4）**：打开更新弹窗时若上次结果为「已是最新」或普通失败则重新检查，不再沿用启动时的旧结果；检查同时请求 `releases?per_page=30` 列表与 `releases/latest` 并交叉验证，优先选最高的 0.x 正式版；请求带毫秒时间戳 `_=` 与 `Cache-Control: no-cache`，WinHTTP 请求加 `WINHTTP_FLAG_REFRESH` 绕过本地缓存；过滤 draft、prerelease、标签带预发布后缀与 ≥1.0.0 的版本。GitHub 直连限流时按 `gh-proxy.com` / `gh-proxy.org` 顺序兜底。
- **开发阶段版本闸门（v0.10.4）**：`is_development_version` 与 `is_newer_version` 拒绝任何 ≥1.0.0 的版本；`scripts/check-version.mjs`（`npm run check:version`，CI 在构建前执行）校验 `package.json` / `package-lock.json` / `Cargo.toml` / `Cargo.lock` / `tauri.conf.json` 版本一致、主版本为 0、CHANGELOG 已写当版公告，并校验 `GITHUB_REF_NAME` 的 `v*` 标签等于当前版本且低于 1.0.0。
- **安全**：下载源 URL 必须是以本仓库 Release 资产直链或 4 个内置镜像前缀包裹的链接；版本号 / 资产名仅允许安全字符；安装路径必须经 canonicalize 后位于应用数据目录的 `updates` 内且为 `.exe`。

## 13. 系统托盘（v0.10.2）

- `src-tauri/src/tray.rs`：通过 Tauri 2 `tray-icon` 创建常驻托盘图标，使用默认应用图标与「显示主窗口 / 隐藏到托盘 / 退出星幕」菜单；左键单击或双击调用 `show` / `unminimize` / `set_focus` 唤回主窗口。
- `src-tauri/src/lib.rs`：在 `setup` 注册托盘；`on_window_event` 拦截主窗口的 `CloseRequested` 并 `prevent_close()` + `hide()`，仅托盘「退出星幕」设置退出标记后调用 `app.exit(0)` 真正退出。

## 14. 预览播放引擎与兼容预览（v0.10.3）

- **双轨预览控制器**：`src/lib/preview.ts` 的 `PreviewEngine` 管理主轨与备用轨两个 `<video>`。成片时间只从主轨真实 `currentTime` 按片段变速映射反推，不再用 `requestAnimationFrame` 墙钟推进；视频暂停 / 缓冲时时间线原地等待，不写 `currentTime`。
- **seek 单飞与预载换轨**：每个 `<video>` 同时最多一个 seek 在途，拖动播放头时只保留最新目标；距下一片段 1.4 秒时把下一片段起点预载到备用轨，到边界后交换主轨。硬切暂停旧轨，转场保留旧轨播放尾部并交叉调音量，转场结束暂停旧轨。
- **不刷「等待画面」**：`Monitor.tsx` 在视频 `readyState < 2` 或首帧尚未解码时保留上一帧画布，加载 / 缓冲 / 定位用浮层提示；`play()` 被拒绝、文件缺失或编码无法解码时展示错误面板与「重新加载」。
- **兼容预览链路**：`src-tauri/src/commands.rs` 的 `ensure_project_preview` 与 `preview_file` 负责确认预览文件。`ffmpeg.rs` 的 `preview_plan` 判定：MP4 / M4V 内 H.264 8-bit `yuv420p` + AAC / MP3（或无声）直接播放；MOV 中满足条件的流用 `-c copy` 重封装为 `preview.mp4`；HEVC、10-bit、MKV / WebM / AVI 等转为 H.264 8-bit + AAC 的 `preview.mp4`（`-preset veryfast -crf 19 -g 30`，关键帧间隔 1 秒便于拖动定位）。原素材保持不动，导出仍用原素材；`preview.mp4` 放在工程目录，删除工程时一并清理。
- **测试**：前端新增 `src/lib/__tests__/preview.test.ts` 9 项时序测试；Rust 新增编码 / 像素格式解析与 `preview_plan` 单测。CI 在 `windows-latest` 上运行全部前端与 Rust 单测。

## 15. 高帧率录制与导出（v0.11.0）

- **统一区间**：`src/lib/fps.ts`、`src-tauri/src/recorder.rs`、`src-tauri/src/exporter.rs` 三处帧率上下限统一为 15–240 fps；`FPS_PRESETS` 为 24 / 30 / 50 / 60 / 90 / 120 / 144 / 165 / 180 / 185 / 240，滑杆仍为 1 fps 步进的整数帧率，导出默认帧率沿用 `fpsFromAsset`（300 fps 以上夹到 240）。
- **定速写帧精度**：录制时 `starveil-pacer` 按 `1.0 / fps` 安排下一次写帧时刻；Windows 上通过 `winmm::timeBeginPeriod(1)` 把定时器精度降到 1 ms（`RecordingSession` 持有 RAII 守卫，结束或取消录制自动恢复），`wait_until` 在最后 500 μs 自旋对齐，避免 120 / 240 fps 被 15.6 ms 默认睡眠粒度拖慢。
- **WGC 捕获间隔**：`MinimumUpdateIntervalSettings::Custom` 采用 `max(1 ms, 500 / fps)`（240 fps → 2 ms，120 fps → 4 ms），替代原先的 6 ms 下限，避免高刷屏捕获被压到约 166 fps 以下。
- **编码预设自适应**：录制端与导出端都按帧率选择 x264 预设——低于 100 fps 维持原预设（录制 veryfast / 导出 medium），100–179 fps 用 superfast，180–240 fps 用 ultrafast；CRF 与画质参数不变。高帧率下渲染与编码吞吐不足时，仍以实际写帧数为准计算成片时长。
- **UI**：`FpsPicker` 预设按钮所在行改为可换行（前端 CSS `flex-wrap`），窄面板不会溢出；素材帧率元数据解析保持接受 1–240 fps。


## 16. 独立标题图层（v0.18.0）

- **数据模型**：`Project.titles: TitleLayer[]`（可选，旧工程缺省为空），字段含 `text / subtext / start / end / x / y / size / color / bgColor / bgOpacity / bold / align / enter / exit / animDuration`；`normalizeProject` 负责时间与数值限幅、颜色 / 枚举兜底并丢弃无效时间条目。
- **三端一致的布局与动画**：`titles.ts`、`compose.ts drawTitleLayer`、`exporter.rs build_title_raster / composite_title / title_anim_state` 与 Android `core/Titles.kt` / `FrameRenderer.drawTitles` 共用同一组公式与常量（详见 §5）；桌面预览与 Android 均以标题框中心为锚点做缩放 / 上浮位移。
- **编辑体验**：左侧「标题」页签内联编辑选中标题；时间线新增标题轨（整条拖动、两端手柄改起止、播放头 `8 px/pps` 自动吸附、手势级撤销）；`edit.ts` 的 `remapMarks` 同步重映射字幕、标题与标记。
- **测试**：前端 `titles.test.ts` 11 项（预设 / 限幅 / 动画 / 删除片段与修剪联动），Rust `exporter.rs title_tests` 4 项，Android `TitlesTest.kt` 8 项。
## 17. 时间线预览缩略图（v0.18.2）

- 桌面端新增 Tauri 命令 `asset_thumbs(project_id, asset_index, count)`：读取工程素材，按 `strip_offsets(duration, n)` 在时长内均匀取 `n` 个等宽区块中点（`n` 默认 12、限幅 2–16），逐个用 FFmpeg 输入定位 `-ss` 抽帧缩放到 240px 内并输出 `asset-<preview_key>-n<n>-sXX.jpg` 到 `video-previews` 缓存目录。`preview_key` 由素材路径、大小、修改时间哈希得到，素材更新后自动重取。
- 抽帧函数 `extract_video_frame` 使用每次唯一的临时文件（`.out.<uuid8>.tmp.jpg`），写完后原子改名；若并发请求已写出目标文件则直接复用，避免读到半张图。
- 前端 `Monitor` 载入素材时：桌面端并发请求 `asset_poster` 与 `asset_thumbs`，先以单张封面填充时间线，胶片条就绪后替换；若胶片条失败则保留封面，若仍为空才回退到浏览器 `generateThumbs`。浏览器演示模式继续使用 `<video>` + canvas 抽帧，并在失败时退回演示封面。
- 时间线片段根据成片可见宽度决定显示张数（每约 76px 一张，最多 12 张），并按片段变速后的源时间区间从 12 张中均匀取样，转场重叠与修剪后仍对应真实画面。

## 18. 预览速度优化（v0.18.3）

- **大屏优先**：`Monitor` 载入工程只负责 `ensure_project_preview` 与并行解析各素材预览 URL；封面（`asset_poster`）与胶片条（`asset_thumbs`）统一等 `phase === "ready"` 后延迟 450ms 依次请求。封面先进 `media.postersByAsset` 共享，胶片条生成后进 `thumbsByAsset`；素材面板与时间线不再重复发起封面请求，胶片条未就绪时时间线用共享封面垫底。
- **并行抽帧**：`asset_thumbs` 用 `std::thread::scope` 最多 4 个 worker 并发抽帧，按序号写入各自槽位保持返回顺序；`extract_video_frame` 带 `-noaccurate_seek`，预览图取最近关键帧，省去长视频回解帧。
- **更轻的兼容预览代理**：`ensure_project_preview` 的 Transcode 分支缩放到宽不超过 1280（`scale='min(1280,iw)':-2`），源帧率高于 31fps 时先 `fps=30`，用 `libx264 -preset ultrafast -crf 22` 与 128k AAC 快速生成，关键帧仍保持 `-g 30 -keyint_min 30` 便于拖动播放头；导出继续直接读原素材。

## 19. 预览流畅度优化（v0.18.4）

- **画布静态层缓存**：`compose.ts` 的 `renderStage` 不再每帧重建背景渐变与样机阴影。背景按画布宽高、渐变起止色、角度与背景图对象缓存到离屏画布；样机外框与阴影只缓存包围盒区域（包围盒按 `shadowBlur` 与偏移外扩），每帧整块贴回；胶片颗粒改为 128px 固定瓦片并复用 `CanvasPattern`；点击涟漪先筛出活跃点击，没有就不逐个计算。
- **播放期间零整树重渲染**：`PreviewEngine.onTime` 每帧只写 `editor.t`，`Timeline`、`Monitor`、`Inspector` 根组件不再订阅 `t`。播放头（`TimelinePlayhead`）、总览播放头（`OverviewHead`）、运镜条（`MotionBar`）、时间码（`LiveTimecode`）与进度填充（`LiveScrubFill`）各自订阅 `t`，只重绘自身；字幕检查器改为在点击时才读取当前时间。
- **后台 FFmpeg 让路**：`Monitor` 仅在 `phase === "ready"` 后延迟 450ms 再依次生成封面与胶片条；每次抽帧前调用 `waitIdle()`，播放中暂停等待。`asset_thumbs` 使用 `AppState.thumbs_epoch` 取消代次，`cancel_asset_thumbs` 在开始播放时自增代次，worker 在每帧前比较代次并提前收手；被取消且未产出时返回空数组，暂停后前端重试补齐。单帧 `asset_poster` 在播放开始后由前端等待空闲再发。
- **主轨就绪才撤遮罩**：`<video>` 的 `loadeddata` 只触发重绘，不再直接把 `phase` 置为 `ready`；由 RAF 合成循环在领衔片段 `readyState >= 2 && videoWidth > 0` 时置为 `ready`，避免备用轨先加载导致黑屏闪烁。`preview.ts` 的 `PRIME_AHEAD` 从 1.4 秒提前到 4.0 秒，为多素材切换预留预载时间。
- **兼容预览缓存 v2**：`commands.rs` 在工程目录写入 `preview.meta.json` 标记（`PREVIEW_CACHE_VERSION = 2`，记录素材路径 / 大小 / 修改时间 / 输出文件签名）。`ensure_project_preview` 先查标记；未命中时若存在旧代理，先探测：H.264、长边 ≤1920、帧率 ≤31、时长覆盖源 92% 以上则直接沿用并补写标记，否则把旧代理当作转码输入（省去重新解码 HEVC 源）再按 `preview_scale_filter` 输出长边 ≤1280、宽高偶数、高于 31fps 时先 `fps=30` 的代理。可直接播放的 MP4 / M4V 如果 `mp4_is_faststart` 判定 `moov` 在 `mdat` 之后，则用 `-c copy -movflags +faststart` 无损重封装一次 `preview.mp4` 并缓存；本身兼容且 faststart 的素材继续直接用原文件，不生成代理。

## 20. 导入提速与多画幅素材（v0.18.7）

- **导入不转码**：`add_video_asset` 不再对追加视频做整段 H.264 转码对齐；`copy_into_project` 优先 `std::fs::hard_link`（同盘瞬间完成、删除工程不影响原文件），失败时退回 `std::fs::copy`。`place_and_probe` 并行执行复制与 FFmpeg 探测，`import_video` 与 `add_video_asset` 共用。
- **导入预览并发**：`inspect_import_videos` 先统一放行本地播放权限，再用 4 个 worker 并发执行 `inspect_one_import_video`（探测 + 封面抽取），结果按原选择顺序写回。
- **预览按需代理**：`ensure_project_preview` 与 `ensure_asset_preview` 共用 `ensure_preview_file`；主素材缓存 `preview.mp4`，追加素材缓存 `preview_2.mp4`、`preview_3.mp4`…，各自带 v2 缓存标记。`preview_source_is_light` 判定为轻量兼容的素材直接播放原文件；重视频（长边 >1920、>31fps 或码率 >16Mbps）与不兼容编码才生成一次轻量代理。`projectVideoUrl(assetIndex > 0)` 会先调用 `ensure_asset_preview`。
- **导出多画幅支持**：`Composer` 改为持有每条素材各自的 `bases: Vec<(Layout, Vec<u8>)>`（背景 + 阴影 + 样机背框）与 `asset_sizes`；`render_clip` 按片段 `asset_index` 选择对应布局与底图。`SegmentFeed` 记录所属素材的 `fps` 与原始像素尺寸，`ensure_started` 按该素材帧率计算起点索引，`Decoder` 直接输出素材原生尺寸的 rgb24 帧，不再假设所有素材等于主素材。`build_audio_filter_multi` 的每路原声统一经 `aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo` 再混合。
- **预览拾取焦点**：`Monitor.pickFocus` 按当前命中素材的宽高计算布局，适配不同画幅素材混排。


## 21. 预览 GPU 合成与按帧重绘（v0.18.8）

- **分工**：剪辑台大屏由两层画布组成：底层 `StageGlRenderer`（`src/lib/composeGl.ts`）用 WebGL2 绘制背景、样机外框阴影、视频画面与转场；上层 `.stage-overlay` 2D 画布只画点击涟漪、字幕与独立标题。`hasStageOverlay()` 判断当前时刻是否有叠加内容：没有就跳过整层（变空时清一次），避免每帧清空一张全尺寸透明画布。
- **GPU 层缓存**：背景渐变 / 自定义背景图、样机背框阴影、前景描边与手机灵动岛按场景与布局签名缓存为纹理（外框最多保留 6 组，转场两种画幅不反复重建）；视频帧按 `src/currentSrc + currentTime + 尺寸` 去重上传，同一帧在暂停编辑时不会重复 `texImage2D`。`<video>` 与自定义背景图都显式设置 `crossOrigin="anonymous"`，Tauri 资产协议会返回与窗口同源的 `Access-Control-Allow-Origin`，避免纹理上传触发跨源污染。
- **着色器合成**：圆角内容框用有向距离场（SDF）裁剪并做 1px 抗锯齿；缩放 / 裁剪 / 镜像 / 旋转 / 入场出场动画换算成视频四角坐标，转场沿用文字层的叠化（前段不透明 + 后段按 `progress` 叠上）、闪黑 / 闪白、左右推位移。调色矩阵在 CPU 端按 CSS filter 顺序 brightness → contrast → saturate → hue-rotate 组合为仿射变换（`colorMatrixForScene`），传入片元着色器；暗角与聚光用与 Canvas 2D 相同的分段径向透明度公式，胶片颗粒采样 128px 噪声纹理做 overlay 混合，按 `floor(sourceT*1000) % 128` 平移。
- **按新帧重绘**：`Monitor` 给两路隐藏 `<video>` 注册 `requestVideoFrameCallback`，回调累计帧序号。播放中合成 key 只包含 `revision / 主备轨角色 / 是否转场 / 当前活跃轨帧序号 / 选中项 / 画布尺寸`，因此每个视频帧只合成一次；暂停时用 `revision + t + currentTime + readyState` 组成的 key 精确控制拖动与编辑重绘。`PreviewEngine` 的 `onTime` 只写 `editor.t`，不再递增 `revision`；时间码、播放头、进度条等仍由原 rAF 时钟驱动。WebView 不支持 `requestVideoFrameCallback` 时自动退回基于 `currentTime` 的逐帧 key。
- **分辨率预算**：`Monitor` 合成画布尺寸 = 舞台 CSS 尺寸 × `min(devicePixelRatio, 1.25)`，再按最长边 ≤1280 等比缩小；导出仍走原素材与导出分辨率，不受预览缩放影响。
- **回退与降级**：WebGL2 上下文创建失败、着色器编译失败或运行中 `texImage2D` / 渲染抛错时，`Monitor` 把画布元素换 key 重挂为 2D 画布并改用 `renderStage`（回退路径的暗角也按内容区尺寸缓存成离屏图）；WebGL 触发 `webglcontextlost` 同样切到 2D 回退。旋转 / 转场 / 裁切等几何公式与 `compose.ts`、`exporter.rs` 保持同一套。
- **其他热路径**：`zoomAt` 按 `(clicks, zoom)` 引用缓存每个素材的运镜会话，播放中不再每帧 `filter + sort`；`LeftPanel` 的字幕与标题列表改订阅“当前活跃 id 串”，`Timeline` 运镜条改布尔订阅；`commands.rs` 预览代理转码缩放加 `flags=fast_bilinear`、`-crf 24`（导出画质不受影响）。

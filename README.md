# 星幕 StarVeil · Windows

![StarVeil Desktop](docs/banner.png)

**把屏幕，录成一块星幕。**

星幕 StarVeil 是一款为 Windows 打造的 **录屏 + 自动运镜 + 轻量剪辑** 工作室：录制时悄悄记住每一次鼠标点击与光标轨迹，剪辑时把点击变成从容的推近、平移与回落；再配上场景画布、双语字幕和时间线精剪，普通录屏也能有教程或发布级成片的节奏感。

> 灵感来自开源项目 [DogSC](https://github.com/laogou717/dogsc)（MIT，© 2026 神烦老狗）。StarVeil 是独立的 Windows 实现，不是官方移植，也不包含 DogSC 的代码或美术资源。详见 [CREDITS.md](CREDITS.md)。

[![License: MIT](https://img.shields.io/badge/license-MIT-2e6bff.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-6f8cff)
![Tauri](https://img.shields.io/badge/Tauri-2.x-24c8db)
![React](https://img.shields.io/badge/React-18-61dafb)

---

## 界面一览

| 创作台首页 | 剪辑台 |
| --- | --- |
| ![首页](docs/screenshots/01-home.png) | ![剪辑台](docs/screenshots/02-editor.png) |

| 运镜检查器 | 新建录制 |
| --- | --- |
| ![运镜](docs/screenshots/05-editor-motion.png) | ![录制](docs/screenshots/03-record.png) |

![导出](docs/screenshots/04-export.png)

> 截图取自真实前端界面，演示工程《星幕 · 三分钟上手》中的画面是一款演示用笔记应用的录屏。

---

## 它能做什么

### 录制

- **显示器 / 窗口两种来源**：Windows Graphics Capture 抓取屏幕或任意可见窗口，自动忽略最小化窗口与系统浮层。
- **定速原始素材**：抓帧与时间解耦——即使画面静止也会按设定帧率重复上一帧，成片时间轴不会「忽快忽慢」。默认 30 fps，可选 60 fps；H.264 直存（CRF 可调），剪辑时再从原始素材重新合成，不反复压缩。
- **声音都在本地**：麦克风讲解（cpal）与系统声音内录（WASAPI loopback）分别写入独立音轨，结束时自动对齐混音。
- **点击即运镜**：低级鼠标钩子记录每次左 / 右 / 中键点击的时间与归一化坐标，剪辑台立刻得到「点击记录」。
- **录制现场控制**：开始倒计时、暂停 / 继续（暂停期间不计时、不写帧）、快捷键 `M` 打标记、取消录制自动清理。

### 剪辑

- **自动运镜**：点击时推近到焦点 1.9×（可调），停留后缓缓回落；相邻点击自动合并成一次运镜并平滑移动焦点。
  - 两种风格：**经典**（单次推近）/ **连续**（流式跟随）；三档节奏预设（讲解型 / 教程型 / 快节奏）；三档缓动（丝滑 / 迅捷 / 柔和）。
  - 每一次运镜都可在左侧列表单独开关、删除，或手动添加缩放点。
- **场景画布**：5 种画幅（16:9 / 9:16 / 1:1 / 4:3 / 21:9）、6 套主题预设（星幕默认 · 星夜蓝、极夜影院、月白卡片、竖屏星语、方寸星河、素净教程），可细调渐变背景、角度、边距、圆角、阴影、玻璃描边与点击涟漪。
- **双语字幕**：主行 + 副行双语，逐条设置入出点；支持导入 / 导出 SRT；字幕样式（字号、底色透明度、离底距离、颜色）随场景统一调整。
- **时间线精剪**：分割（`S`）、删除（`D` / `Delete`）、片段左 / 右边缘修剪（`Q` / `W`）、多片段拼接、标记、片段缩略图、缩放轨与字幕轨可视化、撤销 / 重做。

### 导出

- **MP4（H.264 + AAC）**：720p / 1080p / 4K，30 / 60 fps，四档画质；Rust 逐帧合成器重放背景、圆角阴影、运镜、点击涟漪与字幕（fontdue 渲染微软雅黑），再交给 FFmpeg 编码封装，带进度与取消。
- **M4A 纯音频**：只保留时间线对应的声音，适合播客或配音。
- **零额外依赖**：FFmpeg 自动探测（环境变量 `STARVEIL_FFMPEG` → 安装目录内置 → PATH），安装包已内置。

---

## 与 DogSC 的功能对照

| 能力 | DogSC（macOS） | StarVeil Desktop（Windows） |
| --- | --- | --- |
| 平台 | macOS | Windows 10 / 11 x64 |
| 屏幕录制 | 系统录屏 | WGC 显示器 / 窗口录制 ✔ |
| 系统声音内录 | ✔ | WASAPI loopback ✔ |
| 麦克风 | ✔ | cpal 独立音轨 ✔ |
| 点击自动运镜 | ✔ | ✔（经典 / 连续 + 三档节奏 + 三档缓动） |
| 场景画布 / 预设 | ✔ | ✔（5 画幅 · 6 预设 · 自定义渐变） |
| 圆角 / 阴影 / 边距 / 玻璃描边 | ✔ | ✔ |
| 点击涟漪 | ✔ | ✔ |
| 双语字幕 | ✔ | ✔（+ SRT 导入导出） |
| 时间线分割 / 删除 / 修剪 | ✔ | ✔（+ 撤销重做） |
| 标签 / 标记 | ✔ | ✔（录制中 `M` 打点） |
| 导出 MP4 / 仅音频 | ✔ | ✔（+ 4K / 60 fps / 4 档画质） |
| 本地 AI 语音识别字幕 | ✔ | 规划中（Roadmap） |
| AI CLI / MCP 剪辑 | ✔ | 规划中 |
| 摄像头画中画 · 提词器 | ✔ | 规划中 |
| 键盘提示 / 打字声 · 质感滤镜 · 屏幕 3D | ✔ | 规划中 |

完整路线图见下文 [Roadmap](#roadmap)。

---

## 安装与使用

### 下载安装包

前往 [Releases](../../releases) 下载最新 `StarVeil_*_x64-setup.exe`，双击安装即可。安装包已内置 FFmpeg，无需额外配置。

> 系统要求：Windows 10 1903 及以上 / Windows 11，x64。

### 三分钟上手

1. 首页点击 **开始录制**，选择「屏幕」或「窗口」，按需开关麦克风、系统声音与「点击自动运镜」，点击开始（默认 3 秒倒计时）。
2. 录制过程中可以暂停、打标记（`M`），点击结束后面板会回到剪辑台。
3. 在剪辑台：左侧改运镜点、加字幕；右侧「画布 / 运镜」调场景；底部时间线分割、删除、修剪。
4. 右上角 **导出**（`Ctrl + E`），选分辨率、帧率与画质，开始导出。

### 剪辑台快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Space` | 播放 / 暂停预览 |
| `←` / `→` | 逐帧移动播放头（`Shift` 加速 ×10） |
| `S` | 在播放头处分割片段 |
| `D` / `Delete` / `Backspace` | 删除选中的片段、字幕、运镜或标记 |
| `Q` / `W` | 将选中片段的左 / 右边缘修剪到播放头 |
| `M` | 在播放头处添加标记 |
| `Ctrl + Z` / `Ctrl + Shift + Z`（或 `Ctrl + Y`） | 撤销 / 重做 |
| `Ctrl + S` | 保存工程 |
| `Ctrl + E` | 打开导出面板 |
| `Ctrl + /` | 查看快捷键面板 |
| `Esc` | 关闭弹窗 / 取消当前操作 |

---

## 从源码构建

### 前置条件

- Windows 10 / 11 x64
- [Node.js](https://nodejs.org/) 20 或更高（推荐 22）
- [Rust](https://rustup.rs/) stable 工具链（MSVC）
- Microsoft Edge WebView2 Runtime（Windows 11 自带；Windows 10 可由安装器自动引导安装）
- 一个 Windows 版 `ffmpeg.exe`（含 libx264 / libopus，GPL 构建即可），放到 `src-tauri/resources/ffmpeg.exe`

### 开发

```powershell
npm install
npm run tauri dev      # 启动桌面应用（前端热更新）
npm run build          # 仅类型检查 + 前端构建
npm run check:rust     # 仅检查 Rust 后端（x86_64-pc-windows-msvc）
```

### 打包安装包

```powershell
# 1. 准备 FFmpeg（只需一次）
New-Item -ItemType Directory -Force -Path src-tauri/resources | Out-Null
Invoke-WebRequest "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip" -OutFile ffmpeg.zip
Expand-Archive ffmpeg.zip -DestinationPath ffmpeg-dist -Force
Get-ChildItem ffmpeg-dist -Recurse -Filter ffmpeg.exe | Select-Object -First 1 |
  Copy-Item -Destination src-tauri/resources/ffmpeg.exe
Remove-Item ffmpeg.zip, ffmpeg-dist -Recurse -Force

# 2. 构建 NSIS 安装包
npm run tauri build
# 产物：src-tauri/target/release/bundle/nsis/StarVeil_0.2.0_x64-setup.exe
```

也可以直接借助 CI：推送到 `main` 或手动触发 **Actions → Build Windows Installer**，构建完成后在 Artifacts 下载；打 `v*` 标签时会自动创建 GitHub Release 并附加安装包。

---

## 项目结构

```
starveil-desktop/
├─ src/                       # React + TypeScript 前端
│  ├─ components/             #   HomeView / RecordView / EditorView / Timeline / Inspector…
│  ├─ lib/                    #   scene·zoom·compose（合成器几何）、srt、tauri API 封装、演示工程
│  ├─ store/                  #   Zustand：app / editor（撤销重做）/ media
│  └─ styles/app.css          #   设计系统（Miuix 浅色 · 星幕蓝）
├─ src-tauri/                 # Rust 后端（Tauri 2）
│  ├─ src/recorder.rs         #   WGC 抓帧 → 定速写管道 → raw.mp4；录制会话生命周期
│  ├─ src/exporter.rs         #   逐帧合成器：背景 / 阴影 / 运镜 / 涟漪 / 字幕 → x264
│  ├─ src/audio.rs            #   麦克风（cpal）与系统声音（WASAPI loopback）WAV 记录
│  ├─ src/input_hook.rs       #   全局鼠标钩子、点击归一化、标记
│  ├─ src/sources.rs          #   显示器与窗口枚举
│  ├─ src/commands.rs         #   Tauri 命令：工程 / 录制 / 导出 / 文件
│  └─ resources/ffmpeg.exe    #   构建时内置（不入库，由 CI 下载）
├─ docs/                      # 截图、设计系统、架构说明
└─ .github/workflows/build.yml
```

### 数据放在哪

所有工程保存在 `%APPDATA%\cn.wangstares.starveil\projects\<工程ID>\`：

- `project.json`：工程数据（素材信息、点击记录、片段、字幕、标记、场景、运镜）
- `video.mp4` / `source.*`：原始素材（录制原片或导入的视频）

卸载应用不会自动删除该目录；工程完全在本机处理，不上传云端。

### 合成的几何规则（Rust 与前端逐项对齐）

- 画布：`高度 × 宽高比` 取偶；边距、圆角、阴影都按画布短边的百分比计算。
- 取景：`visibleRect(z, fx, fy)` 决定源画面裁剪窗口；点击触发 `zoomAt(t)`，进出用 smootherstep，多击焦点连续插值。
- 涟漪：`dt ∈ [0, 0.72s]`，外环半径 `(0.014 + 0.05·easeOutCubic)·unit`，透明度 `(1 - p)^1.4`，裁剪在圆角内。
- 字幕：主行 700 字重、副行 68% 字号 / 82% 不透明度，进 0.18s、出 0.16s 淡入淡出并伴 1.2% 画布高度的上浮。

更多设计细节见 [docs/design-system.md](docs/design-system.md) 与 [docs/architecture.md](docs/architecture.md)。

---

## 更新记录

- **v0.2.0 · 星幕蓝界面重设计**：整体换成 Miuix 浅色语言——暖白画布 `#f3f4f6`、白色大圆角卡片、细描边、黑体粗标题与星幕蓝 `#2e6bff` 强调色；重绘品牌图标与横幅，场景预设换成「星夜蓝 / 极光青 / 月白 / 靛紫雾」蓝色家族，导出画面的光晕与点击涟漪同步改为蓝色。功能与工程数据格式不变。
- **v0.1.0**：首个可用版本——Windows 录屏、点击自动运镜、场景画布、双语字幕、时间线精剪与 MP4 / M4A 导出。

---

## Roadmap

对标 DogSC 的全量能力，按里程碑推进：

| 状态 | 能力 |
| --- | --- |
| ✅ 已实现 | 屏幕 / 窗口录制、麦克风与系统声音、点击自动运镜（两种风格 / 三档节奏 / 三档缓动）、场景画布与 6 套预设、5 种画幅、圆角阴影与玻璃描边、点击涟漪、双语字幕、SRT 导入导出、时间线分割 / 删除 / 修剪 / 撤销重做、标记、MP4 / M4A 导出（720p–4K、30 / 60 fps、四档画质） |
| 🚧 进行中 | 录制前区域框选、镜头运动曲线可视化编辑、字幕自动换行与样式模板、导出队列与预估时间 |
| 🗓 规划中 | 本地语音识别自动字幕与翻译、AI CLI / MCP 剪辑助手、摄像头画中画、提词器、键盘按键提示与打字声、质感滤镜（CRT / VHS / 景深 / 暗角）、屏幕 3D 演示、设备录制（手机投屏同一 Wi-Fi 录制）、后台预渲染缓存、配乐与旁白（TTS） |

> 当前版本聚焦「录制 → 自动运镜 → 字幕 / 场景 → 导出」核心闭环，并把这套闭环做扎实；后续里程碑会复用同一份工程数据模型平滑加入。

---

## 贡献

欢迎 Issue 与 PR：先开 Issue 描述场景，再提交小而聚焦的改动。

- 前端：`npm run build` 通过
- 后端：`npm run check:rust` 通过（Windows 环境会做完整链接检查）
- 涉及合成几何的改动请同时更新 `src/lib/*.ts` 与 `src-tauri/src/exporter.rs`，并在 `docs/architecture.md` 记录规则变化

---

## 致谢与许可

- 灵感与产品起点：[DogSC](https://github.com/laogou717/dogsc)（MIT，© 2026 神烦老狗）
- StarVeil 前端、Rust 引擎、图标与设计系统：© 2026 wang-stares，以 [MIT License](LICENSE) 发布
- 完整第三方致谢见 [CREDITS.md](CREDITS.md)

星幕不是 DogSC 的官方 Windows 版本，与 DogSC 项目方没有隶属或背书关系。
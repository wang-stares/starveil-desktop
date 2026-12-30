# 星幕 StarVeil · Windows

![StarVeil Desktop](docs/banner.png)

**把屏幕，录成一块星幕。**

星幕 StarVeil 是一款为 Windows 打造的 **录屏 + 自动运镜 + 轻量剪辑** 工作室：录制时悄悄记住每一次鼠标点击与光标轨迹，剪辑时把点击变成从容的推近、平移与回落；再配上场景画布、双语字幕和时间线精剪，普通录屏也能有教程或发布级成片的节奏感。

> 灵感来自开源项目 [DogSC](https://github.com/laogou717/dogsc)（MIT，© 2026 神烦老狗）。StarVeil 是独立的 Windows 实现，不是官方移植，也不包含 DogSC 的代码或美术资源。详见 [CREDITS.md](CREDITS.md)。

[![License: MIT-0](https://img.shields.io/badge/license-MIT--0-2e6bff.svg)](LICENSE)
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
- **定速原始素材**：抓帧与时间解耦——即使画面静止也会按设定帧率重复上一帧，成片时间轴不会「忽快忽慢」。默认 30 fps，15–60 fps 无级可调（1 fps 步进，常用 24 / 30 / 50 / 60 一键切换）；H.264 直存（CRF 可调），剪辑时再从原始素材重新合成，不反复压缩。
- **声音都在本地**：麦克风讲解（cpal）与系统声音内录（WASAPI loopback）分别写入独立音轨，结束时自动对齐混音。
- **点击即运镜**：低级鼠标钩子记录每次左 / 右 / 中键点击的时间与归一化坐标，剪辑台立刻得到「点击记录」。
- **录制现场控制**：开始倒计时、暂停 / 继续（暂停期间不计时、不写帧）、快捷键 `M` 打标记、取消录制自动清理。

### 剪辑

- **自动运镜**：点击时推近到焦点 1.9×（可调），停留后缓缓回落；相邻点击自动合并成一次运镜并平滑移动焦点。
  - 两种风格：**经典**（单次推近）/ **连续**（flow：随着连续点击平移，额外叠加最多 +0.08× 的推近，画面更跟手）；三档节奏预设（讲解型 / 教程型 / 快节奏）；三档缓动（丝滑 / 迅捷 / 柔和）。
  - 每一次运镜都可在左侧列表单独开关、删除，或手动添加缩放点；也可以点 **拾取焦点** 直接在预览画面上点一下，就在当前时刻记下这个焦点（按下 `Esc` 退出）。
- **场景画布**：5 种画幅（16:9 / 9:16 / 1:1 / 4:3 / 21:9）、6 套主题预设（星幕默认 · 星夜蓝、极夜影院、月白卡片、竖屏星语、方寸星河、素净教程），可细调渐变背景、角度、边距、圆角、阴影、玻璃描边与点击涟漪。导出的画布尺寸按 1080p 基准等比缩放（16:9→1920×1080、9:16→1080×1920、1:1→1080×1080、4:3→1440×1080、21:9→2520×1080；720p 取 2/3、4K 翻倍），预览、导出与 Android 端完全一致。
- **双语字幕**：主行 + 副行双语，逐条设置入出点；支持导入 / 导出 SRT；字幕样式（字号、底色透明度、离底距离、颜色）随场景统一调整；渐变色与字幕颜色都带内置取色器（SV 色板 + 色相条 + HEX 输入 + 新旧对比 + 10 色快捷色板）。
- **时间线精剪**：分割（`S`）、删除（`D` / `Delete`）、片段左 / 右边缘修剪（`Q` / `W`）——向内剪会同步截断越界的字幕与标记，向外拖回能接上之前剪掉的内容；字幕条可直接按住左右拖、拖两端手柄改入出点（最短 0.2 秒、靠近播放头 8 px 自动吸附并提示毫秒数），一次手势只算一步撤销；多片段拼接、标记、片段缩略图、缩放轨与字幕轨可视化、撤销 / 重做。

### 导出

- **MP4（H.264 + AAC）**：720p / 1080p / 4K，15–60 fps 无级可调（1 fps 步进，常用 24 / 30 / 50 / 60 一键切换），四档画质；Rust 逐帧合成器重放背景、圆角阴影、运镜、点击涟漪与字幕（fontdue 渲染微软雅黑），再交给 FFmpeg 编码封装，带进度、预计剩余时间与取消。
- **剪完片头也不串位**：导出按时间线段起止重排输出帧，字幕动画、涟漪与音轨使用同一套成片时间；每段音轨补齐 `apad`，多段拼接不漂移。
- **省心的导出细节**：默认文件名自动过滤 Windows 非法字符与保留名（`CON` / `NUL` / `COM1`…），分辨率 / 帧率 / 画质偏好会记住；导出时保持星幕运行、别让电脑休眠即可。
- **M4A 纯音频**：只保留时间线对应的声音，适合播客或配音；同样支持进度显示与取消。
- **零额外依赖**：FFmpeg 自动探测（环境变量 `STARVEIL_FFMPEG` → 安装目录内置 → PATH），安装包已内置。

### 版本更新

- **自动检查 + 手动检查**：启动后按设置静默检查 GitHub 最新 Release；左下角「版本更新」入口、关于弹窗与设置里也都能随时手动检查，不会打断当前编辑。
- **自动下载**：发现新版本后自动测速并下载安装包（默认开启，可在弹窗里分别关闭自动检查 / 自动下载）；下载进度显示在首页左下角，随时可以取消。
- **多下载源测速**：内置 GitHub 官方直连 + 4 个公开加速镜像，下载前并发发 256 KiB Range 探针，按实际读取速度排序，从最快的可用源下载；某个源出错或不完整时自动切换下一源，并支持 Range 续传。
- **完整性校验与安装**：下载完成后核对文件大小与 GitHub Release 的 SHA-256；在弹窗点击「立即安装并退出星幕」即启动 NSIS 安装程序并退出应用，现有工程与素材不会删除。
- **纯系统网络组件**：通过 Windows 自带 WinHTTP 发起 HTTPS 请求，自动使用系统代理，不额外打包 HTTP 运行时。

---

## 与 DogSC 的功能对照

| 能力 | DogSC（macOS） | StarVeil Desktop（Windows） |
| --- | --- | --- |
| 平台 | macOS | Windows 10 / 11 x64 |
| 屏幕录制 | 系统录屏 | WGC 显示器 / 窗口录制 ✔ |
| 系统声音内录 | ✔ | WASAPI loopback ✔ |
| 麦克风 | ✔ | cpal 独立音轨 ✔ |
| 点击自动运镜 | ✔ | ✔（经典 / 连续 + 三档节奏 + 三档缓动） |
| 场景画布 / 预设 | ✔ | ✔（5 画幅 · 6 预设 · 渐变取色器） |
| 圆角 / 阴影 / 边距 / 玻璃描边 | ✔ | ✔ |
| 点击涟漪 | ✔ | ✔ |
| 双语字幕 | ✔ | ✔（+ SRT 导入导出） |
| 时间线分割 / 删除 / 修剪 | ✔ | ✔（+ 字幕拖动 / 手柄改时长 / 一步撤销） |
| 标签 / 标记 | ✔ | ✔（录制中 `M` 打点） |
| 导出 MP4 / 仅音频 | ✔ | ✔（+ 4K / 15–60 fps 无级 / 4 档画质） |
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
3. 在剪辑台：左侧改运镜点、加字幕（可点「拾取焦点」直接在画面上选位置）；右侧「画布 / 运镜 / 字幕」调场景与样式；底部时间线分割、删除、修剪，字幕条可按住拖动、拖两端手柄改起止。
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
| `Esc` | 关闭弹窗 / 取消当前操作 / 退出「拾取焦点」 |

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
npm test               # 前端单元测试（Vitest，60 项）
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
# 产物：src-tauri/target/release/bundle/nsis/StarVeil_0.4.0_x64-setup.exe
```

也可以直接借助 CI：推送到 `main` 或手动触发 **Actions → Build Windows Installer**，构建完成后在 Artifacts 下载；打 `v*` 标签时会自动创建 GitHub Release 并附加安装包。

---

## 项目结构

```
starveil-desktop/
├─ src/                       # React + TypeScript 前端
│  ├─ components/             #   HomeView / RecordView / EditorView / Timeline / Inspector…
│  ├─ lib/                    #   scene·zoom·compose（合成器几何）、color、edit、presets、srt、version、tauri API 封装、演示工程
│  ├─ lib/__tests__/          #   Vitest 单元测试（8 个文件 60 项）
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

- 画布：按 1080p 基准表等比缩放并取偶（16:9→1920×1080、9:16→1080×1920、1:1→1080×1080、4:3→1440×1080、21:9→2520×1080）；边距、圆角、阴影都按画布短边的百分比计算。
- 取景：`visibleRect(z, fx, fy)` 决定源画面裁剪窗口；点击触发 `zoomAt(t)`，进出用 smootherstep，多击焦点连续插值；连续（flow）模式额外叠加 `min(3.2, z + 0.08·panBoost)` 的平移推近。
- 成片时间：导出按 `timeline_offsets` 把每段输出帧映射回成片时间，字幕淡入淡出、涟漪与音轨统一使用时间线时间，剪掉片头或删除片段后不会错位。
- 涟漪：`dt ∈ [0, 0.72s]`，外环半径 `(0.014 + 0.05·easeOutCubic)·unit`，透明度 `(1 - p)^1.4`，裁剪在圆角内。
- 字幕：主行 700 字重、副行 68% 字号 / 82% 不透明度，进 0.18s、出 0.16s 淡入淡出并伴 1.2% 画布高度的上浮。

更多设计细节见 [docs/design-system.md](docs/design-system.md) 与 [docs/architecture.md](docs/architecture.md)。

---

## 更新记录

- **v0.4.0 · 版本更新中心**：
  - 新增版本更新：启动自动识别 GitHub 最新版本、自动下载安装包，支持手动检查 / 重新检查；首页左下角常驻更新入口与进度条
  - 多下载源并发测速（GitHub 官方 + ghproxy.net / gh-proxy.com / gh-proxy.org / ghproxy.cfd），自动从最快可用源下载，失败自动切换下一源并支持 Range 断点续传
  - 下载后校验文件大小与 SHA-256，完成后一键启动安装程序并退出；已下载的安装包重启后可直接复用
  - 新增 Rust `updater.rs` / `winhttp.rs`（WinHTTP，无新增运行时依赖）与 5 项 Rust 单测（共 21 项）；新增 `update.ts` 等前端逻辑与 7 项 Vitest 单测（共 67 项）
- **v0.3.2 · 帧率无级调节与浅色表面修复**：
  - **帧率无级调节**：录制设置与导出对话框的 30 / 60 两档按钮换成 15–60 fps 连续滑杆（1 fps 步进），常用 24 / 30 / 50 / 60 一键切换；录制端、导出端与 Android 统一夹取 15–60，导出默认帧率跟随素材帧率（29.97→30、59.94→60），偏好记忆继续生效
  - **修复灰底控件**：分段选择器（画布 / 运镜 / 字幕切换、屏幕 / 窗口、画质、倒计时、分辨率等）从 30% 深灰底改为浅灰轨道 + 蓝色胶囊；同时修正输入框、时间码、工程名输入、素材预览底、导出预览底、未选中来源圆圈等一批被误设成深灰半透明的表面
  - 新增 `fps.ts` 与 5 项单测（共 60 项），Rust 导出帧率夹取补充 1 项单测（共 16 项）
- **v0.3.1 · 开源协议调整**：项目协议由 MIT 改为 **MIT No Attribution（MIT-0）**——去掉「必须保留版权与许可声明」那条附加条款，其余授权与免责条款不变；关于弹窗、README 与包元数据同步更新。
- **v0.3.0 · 交互与成片质量大修**：
  - **时间线能直接改**：字幕条按住拖动、拖两端手柄改起止（最短 0.2 s，8 px 吸附播放头并显示毫秒提示，整段手势一步撤销）；片段修剪支持向外扩回，修剪 / 扩回自动同步字幕与标记；拆段后自动选中新右段；放大后播放头自动跟随。
  - **预览拾取焦点**：点一下画面即可在当前时刻落一个运镜焦点，按 `Esc` 退出。
  - **内置取色器**：渐变起止色与字幕文字颜色改用 SV 色板 + 色相条 + HEX 输入 + 10 色板的新弹窗，替换系统原生颜色框。
  - **成片 bug 修复**：竖屏 1080p 画布预览与导出尺寸统一为 1080×1920（30/60 fps 对齐）；连续运镜模式真正叠加平移推近；剪片头 / 删片段后导出字幕动画不再按源时间错位；多段音频用 `apad` 补齐防漂移；源解码到 EOF 回退末帧保证段落时长；`fmtTimecode` 修复两位小数浮点截断。
  - **工程更稳**：`project.json` 原子写盘（`.tmp` + rename）；m4a 导出可取消、有进度；首页支持重命名与删除前二次确认；导出记住偏好并预测剩余时间，默认文件名过滤非法字符；有未保存修改或删除工程不再“假成功”。
  - **细节收拾**：补齐 55 项前端 Vitest 单测与 Rust `exporter.rs` / `ffmpeg.rs` 单测，CI 在 Windows 上先跑测试再打包；删除「导入更多素材将在后续版本开放」等占位按钮，改为真实的「在文件夹中显示工程」；版本号统一从 package.json 读取。
- **v0.2.0 · 星幕蓝界面重设计**：整体换成 Miuix 浅色语言——暖白画布 `#f3f4f6`、白色大圆角卡片、细描边、黑体粗标题与星幕蓝 `#2e6bff` 强调色；重绘品牌图标与横幅，场景预设换成「星夜蓝 / 极光青 / 月白 / 靛紫雾」蓝色家族，导出画面的光晕与点击涟漪同步改为蓝色。功能与工程数据格式不变。
- **v0.1.0**：首个可用版本——Windows 录屏、点击自动运镜、场景画布、双语字幕、时间线精剪与 MP4 / M4A 导出。

---

## Roadmap

对标 DogSC 的全量能力，按里程碑推进：

| 状态 | 能力 |
| --- | --- |
| ✅ 已实现 | 屏幕 / 窗口录制、麦克风与系统声音、点击自动运镜（两种风格 / 三档节奏 / 三档缓动 + 预览拾取焦点）、场景画布与 6 套预设、5 种画幅、渐变与字幕取色器、圆角阴影与玻璃描边、点击涟漪、双语字幕、SRT 导入导出、时间线分割 / 删除 / 修剪（可扩回）/ 字幕拖动与手柄改时长 / 整段手势一步撤销、标记、MP4 / M4A 导出（720p–4K、15–60 fps 无级、四档画质、预计剩余时间与取消）、工程重命名 / 删除确认、导出偏好记忆、版本更新（自动 / 手动检查、多源测速下载、断点续传、SHA-256 校验） |
| 🚧 进行中 | 录制前区域框选、镜头运动曲线可视化编辑、字幕自动换行与样式模板、导出队列 |
| 🗓 规划中 | 本地语音识别自动字幕与翻译、AI CLI / MCP 剪辑助手、摄像头画中画、提词器、键盘按键提示与打字声、质感滤镜（CRT / VHS / 景深 / 暗角）、屏幕 3D 演示、设备录制（手机投屏同一 Wi-Fi 录制）、后台预渲染缓存、配乐与旁白（TTS） |

> 当前版本聚焦「录制 → 自动运镜 → 字幕 / 场景 → 导出」核心闭环，并把这套闭环做扎实；后续里程碑会复用同一份工程数据模型平滑加入。

---

## 贡献

欢迎 Issue 与 PR：先开 Issue 描述场景，再提交小而聚焦的改动。

- 前端：`npm test` 与 `npm run build` 通过
- 后端：`npm run check:rust` 通过（Windows 环境会做完整链接检查），`cargo test --lib` 通过
- 涉及合成几何的改动请同时更新 `src/lib/*.ts` 与 `src-tauri/src/exporter.rs`，并在 `docs/architecture.md` 记录规则变化

---

## 致谢与许可

- 灵感与产品起点：[DogSC](https://github.com/laogou717/dogsc)（MIT，© 2026 神烦老狗）
- StarVeil 前端、Rust 引擎、图标与设计系统：© 2026 wang-stares，以 [MIT No Attribution（MIT-0）](LICENSE) 发布
- 完整第三方致谢见 [CREDITS.md](CREDITS.md)

星幕不是 DogSC 的官方 Windows 版本，与 DogSC 项目方没有隶属或背书关系。
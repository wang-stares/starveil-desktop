# 星幕 StarVeil · 桌面端

当前版本：**v0.20.0**（原生桌面版）

最近版本摘要：

- **v0.20.0**：新增创作效率功能：首页项目搜索、排序与一键复制工程；时间线原声波形与拖动吸附（均可在工具栏开关）；片段 / 字幕 / 标题复制（工具栏按钮或 `Ctrl+D`）；字幕查找替换与整体时间平移；「我的场景预设」跨工程持久保存。
- **v0.19.6**：逐屏对照 v0.18.8 截图还原界面：恢复共享标题栏与剪辑台 52px 顶栏、四列布局、监视器与 292px 时间线细节、左侧素材 / 音乐 / 标题面板、右侧五个检查器的旧版排布、录制页与设置弹窗结构，重做导出弹窗并修复按钮裁切。
- **v0.19.5**：继续补齐旧版界面：重做左侧八个面板、右侧五个检查器分页、时间线轨道与片段样式、设置场景模板与关于页、录制悬浮岛折叠/展开与放弃录制确认。
- **v0.19.4**：保留 Rust 原生内核与 D3D11 预览，界面按 v0.18.8 的旧版视觉原生重做：自绘标题栏、项目卡首页、双栏导入与导出、分栏剪辑台、双列录制页与分页设置弹窗。
- **v0.19.3**：按反馈恢复 v0.19.1 原有界面样式，功能与操作逻辑保持不变。
- **v0.19.2**：全站 Miuix 浅色界面重设计，真粗体字族、首页工程卡片、设置 / 素材库 / 录制 / 剪辑台与弹窗同步换肤。
- **v0.18.8**：预览 GPU 合成，按视频真实帧率重绘，字幕 / 标题独立叠加层。
- **v0.18.5**：录制悬浮岛收起主窗口，位置可调。

为 Windows 打造的原生录屏与视频剪辑工作室。整机采用 Rust 编写：界面、时间线、预览、导出与录制全部原生实现，不依赖浏览器内核。

## 功能一览

- **导入优先**：首页第一入口为「导入视频」，可一次多选，按选择顺序接在时间线末尾；导入前有缩略图与自动播放预览；项目支持按名称搜索、按最近编辑 / 创建时间 / 名称 / 时长排序与一键复制。
- **原生预览**：Windows 使用 Direct3D 11 + Media Foundation 硬件解码，独立子窗口叠在剪辑台大屏上；支持 16:9 / 9:16 / 1:1 / 4:3 / 3:4 / 21:9 / 2.39:1 / 1:2.39 八种画幅。
- **场景与外观**：9 套场景模板、6 套背景色调与背景角度，自定义「我的预设」跨工程保存；7 种样机外框（无 / 浅窗 / 深窗 / 浅浏览器 / 深浏览器 / 手机 / 平板）；暗角、颗粒、聚光与调色。
- **时间线**：多段素材拖拽排序、片段与字幕 / 标题条拖拽移动与两端修剪、播放头拆分、标记、撤销重做；原声波形可开关，拖动字幕 / 标题 / 裁剪边缘时自动吸附播放头与相邻边界（可关闭）；支持复制片段 / 字幕 / 标题；快捷键 `Space` 播放、`S` 拆分、`D / Delete` 删除、`Ctrl+D` 复制、`M` 标记、`Ctrl+Z / Ctrl+Shift+Z` 撤销重做、`Ctrl+S` 保存。
- **字幕与标题**：主副双语字幕、SRT 导入导出、字幕查找替换与整体时间平移；标题多行文本、入场 / 出场动画、九宫格定位与颜色设置。
- **声音**：每段时间线支持原声音量 0–200% 与静音原声，配乐可调音量与淡入淡出。
- **导出**：MP4（H.264 / HEVC）与纯音频 M4A；720P / 1080P / 4K；帧率 15–240 无级调节并附常用预设；四档画质（原画 / 精致 / 标准 / 轻量）；自动加载中文字体。
- **录制**：15–240 无级帧率、画质与倒计时设置；麦克风 / 系统声音 / 点击记录开关；开始录制自动收起主窗口只保留可操作悬浮岛，悬浮岛位置可选并支持拖动；倒计时与暂停不计时。
- **素材库**：扫描本地媒体、按类型浏览、直接拿去开工程或配乐。
- **桌面集成**：开机自启动默认开启；关闭到系统托盘继续运行；`--hidden` 启动时隐藏主窗口。
- **自动更新**：启动静默检查更新，支持多线路下载、断点续传、SHA-256 校验与安装包启动；设置页提供自动更新、关闭到托盘等开关。

## 构建

需要 Rust 稳定版工具链。

```bash
# 运行单元测试
cargo test --manifest-path src-tauri/Cargo.toml --lib

# 本机调试运行
cargo build --manifest-path src-tauri/Cargo.toml
./src-tauri/target/debug/starveil

# Windows 发布构建（可执行文件）
cargo build --manifest-path src-tauri/Cargo.toml --release --target x86_64-pc-windows-msvc
```

Windows 安装包由 NSIS 生成，脚本见 `installer/starveil.nsi`，需要将 `ffmpeg.exe` 放到 `src-tauri/resources/ffmpeg.exe`，CI 工作流 `.github/workflows/build.yml` 会自动下载 FFmpeg、构建并打包 `StarVeil_<version>_x64-setup.exe`。

版本号由 `node scripts/check-version.mjs` 校验，`package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 与 `CHANGELOG.md` 需保持一致。

## 快捷键

| 按键 | 作用 |
| --- | --- |
| `Space` | 播放 / 暂停 |
| `S` | 在播放头拆分片段 |
| `D` / `Delete` | 删除选中片段 |
| `Ctrl+D` | 复制选中的片段 / 字幕 / 标题 |
| `M` | 在播放头打标记 |
| `Ctrl+Z` | 撤销 |
| `Ctrl+Shift+Z` / `Ctrl+Y` | 重做 |
| `Ctrl+S` | 保存工程 |

## 目录

- `src-tauri/src/app.rs` `app_pages.rs`：应用主循环、首页、素材库、设置与弹层
- `src-tauri/src/editor.rs` `timeline.rs`：剪辑台、检查器、时间线交互与 SRT 解析
- `src-tauri/src/preview.rs` `preview/win.rs`：预览控制器与 Windows D3D11 + Media Foundation 引擎
- `src-tauri/src/exporter.rs` `recorder.rs` `input_hook.rs`：逐帧合成导出、录制与全局输入记录
- `src-tauri/src/services.rs` `library.rs` `paths.rs` `ffmpeg.rs`：业务服务与路径 / FFmpeg 探测
- `src-tauri/src/updater.rs` `autostart.rs` `tray_native.rs`：自动更新、自启动与系统托盘
- `installer/starveil.nsi`：NSIS 安装包脚本

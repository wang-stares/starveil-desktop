# 致谢与灵感来源

## DogSC

星幕 StarVeil 的灵感来自 **DogSC** —— 一款面向 macOS 的开源录屏与自动运镜剪辑工具。

- 项目地址：<https://github.com/laogou717/dogsc>
- 作者：神烦老狗（laogou717）
- 许可证：MIT License，Copyright (c) 2026 神烦老狗

DogSC 用非常优雅的方式证明了「录屏之后，镜头应该跟着人走」这件事：把鼠标点击变成自动推近与回落，再配合场景化画布、字幕与时间线剪辑，让普通的屏幕录像变成有节奏的成片。StarVeil 学习了这套产品思路与功能特色（自动运镜、场景预设、双语字幕、时间线精剪等），但**不是** DogSC 的官方 Windows 版本，也没有移植或包含 DogSC 的源代码、图标、截图或任何美术资源。

StarVeil 的界面、品牌（星幕 / StarVeil）、图标、前端代码、Rust 录制与合成引擎、设计系统均为独立实现，采用 MIT No Attribution（MIT-0）发布。

## 开源依赖

- [Tauri 2](https://tauri.app/) — 桌面应用框架（MIT / Apache-2.0）
- [React](https://react.dev/) · [Zustand](https://github.com/pmndrs/zustand) · [Vite](https://vite.dev/) · [lucide-react](https://lucide.dev/)
- [windows-capture](https://github.com/NiiightmareXD/windows-capture) — Windows Graphics Capture 抓帧（MIT）
- [windows-rs](https://github.com/microsoft/windows-rs) — Win32 / WASAPI 绑定（MIT / Apache-2.0）
- [cpal](https://github.com/RustAudio/cpal) — 麦克风采集（Apache-2.0）
- [FFmpeg](https://ffmpeg.org/) — 编码、解码与封装（随安装包分发的为 GPL 静态构建，许可证见安装目录）
- [fontdue](https://github.com/mooman219/fontdue) — 导出时字幕字形栅格化（MIT / ISC）
- [image](https://github.com/image-rs/image) — 画面缩放与圆角合成（MIT / Apache-2.0）

## 字体

- **Cormorant Garamond** — Christian Thalmann，SIL Open Font License 1.1
- **Manrope** — Mikhail Sharanda，SIL Open Font License 1.1
- 导出字幕使用系统自带字体（Windows 微软雅黑 / 黑体）

## 特别感谢

谢谢 DogSC 作者把这样一个好点子开源，也同意大家在此基础上继续创作。

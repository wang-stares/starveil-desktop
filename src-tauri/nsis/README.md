# 自定义 NSIS 安装模板

`installer.nsi` 基于 `@tauri-apps/cli` v2.13.1 自带的
`crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi`，只做以下本地改动：

1. 卸载登记键从 `...\Uninstall\StarVeil` 改为 `...\Uninstall\cn.wangstares.starveil`（`${BUNDLEID}`）。
   旧版（v0.18.x–v0.21.0，含 v0.19 / v0.20 自定义 NSIS 安装器）的卸载程序无法兼容 Tauri
   重装页的 `_?=` 调用；改用独立键后重装页不会再调用旧卸载程序。
2. `.onInit` 中调用 `MigrateLegacyInstall`：如果旧 `StarVeil` 键存在且新键尚未登记，
   沿用旧 `InstallLocation`（去掉可能存在的引号）作为 `$INSTDIR`，原位覆盖安装。
3. 安装成功写入新登记后删除旧 `StarVeil` 键，并清理 v0.19 / v0.20 自定义安装器创建的
   「星幕 StarVeil」快捷方式。旧版卸载程序的兼容问题在安装阶段被绕过，不会触碰用户工程数据。
4. 文件保留 UTF-8 BOM（NSIS Unicode 脚本含中文快捷方式路径）。

升级 `@tauri-apps/cli` 时，请从对应 tag 重新取上游 `installer.nsi`，把以上四处改动重新合入，
并确保模板中的插件、变量与当前 CLI 版本一致。`src-tauri/tauri.conf.json` 通过
`bundle.windows.nsis.template` 指向本文件。

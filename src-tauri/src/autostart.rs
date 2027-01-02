use std::path::Path;

const AUTOSTART_ARG: &str = "--autostart";

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "StarVeil";

/// 本次启动是否由开机自启动拉起（带 --autostart 参数），此时主窗口应保持隐藏并驻留托盘。
pub fn launched_by_autostart() -> bool {
    std::env::args().any(|arg| arg == AUTOSTART_ARG)
}

/// 写入注册表 Run 项的命令行，给路径加引号以兼容带空格 / 中文的安装目录。
pub fn command_value(exe: &Path) -> String {
    format!("\"{}\" {}", exe.display(), AUTOSTART_ARG)
}

#[cfg(windows)]
fn reg_command() -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("reg.exe");
    cmd.creation_flags(0x0800_0000);
    cmd
}

#[cfg(windows)]
fn is_enabled_windows() -> bool {
    reg_command()
        .args(["query", RUN_KEY, "/v", VALUE_NAME])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    is_enabled_windows()
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("无法定位星幕程序路径: {e}"))?;
        let value = command_value(&exe);
        let status = reg_command()
            .args([
                "add",
                RUN_KEY,
                "/v",
                VALUE_NAME,
                "/t",
                "REG_SZ",
                "/d",
                &value,
                "/f",
            ])
            .status()
            .map_err(|e| format!("无法启动系统注册表工具: {e}"))?;
        if !status.success() || !is_enabled_windows() {
            return Err("写入开机自启动设置失败".into());
        }
    } else {
        let status = reg_command()
            .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
            .status()
            .map_err(|e| format!("无法启动系统注册表工具: {e}"))?;
        if !status.success() && is_enabled_windows() {
            return Err("关闭开机自启动失败".into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub fn get_autostart() -> bool {
    is_enabled()
}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    set_enabled(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_value_quotes_path_and_adds_flag() {
        let value = command_value(Path::new(r"C:\Program Files\StarVeil\starveil.exe"));
        assert_eq!(value, "\"C:\\Program Files\\StarVeil\\starveil.exe\" --autostart");
        assert!(value.ends_with(" --autostart"));
    }
}

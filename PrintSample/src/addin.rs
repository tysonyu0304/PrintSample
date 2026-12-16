use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

const PACKAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/SolidWorksAddin.zip"));

pub fn available() -> bool {
    !PACKAGE.is_empty()
}

pub fn run_setup(uninstall: bool) -> Result<(), String> {
    let scratch = tempfile::Builder::new().prefix("printsample-addin-").tempdir()
        .map_err(|error| format!("無法建立外掛安裝資料夾。{error}"))?;
    let stage = || -> std::io::Result<_> {
        let script = scratch.path().join("InstallAddin.ps1");
        let archive = scratch.path().join("SolidWorksAddin.zip");
        fs::write(&script, include_bytes!("install_addin.ps1"))?;
        fs::write(&archive, PACKAGE)?;
        Ok((script, archive))
    };
    let (script, archive) = stage().map_err(|error| format!("無法準備外掛安裝程式。{error}"))?;
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut setup = Command::new(windows.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
    setup.creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script).arg(archive);
    if uninstall {
        setup.arg("-Uninstall");
    }
    let output = setup.output()
        .map_err(|error| format!("無法啟動外掛安裝程式。{error}"))?;
    match output.status.code() {
        Some(0) => Ok(()),
        Some(2) => Err("請先儲存並關閉 SOLIDWORKS，再從選單重試。".into()),
        Some(3) => Err("這台電腦尚未安裝 SOLIDWORKS。".into()),
        _ => {
            let action = if uninstall { "移除" } else { "安裝" };
            Err(format!("外掛{action}未完成。請確認已允許 Windows 的管理員權限要求，再重試。"))
        }
    }
}

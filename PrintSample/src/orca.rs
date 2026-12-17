use crate::cad::{self, Engine, Format, Report};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

const BRIDGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/DesktopBridge.exe"));
const LAUNCHER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/OrcaLauncher.exe"));

fn data_dir() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|folder| PathBuf::from(folder).join("PrintSampleOrca"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "找不到本機設定資料夾。"))
}

pub fn find() -> Option<PathBuf> {
    if let Ok(folder) = data_dir() {
        if let Ok(path) = fs::read_to_string(folder.join("OrcaSlicer.txt")) {
            let path = PathBuf::from(path.trim());
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let path = PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"OrcaSlicer\orca-slicer.exe");
    path.is_file().then_some(path)
}

pub fn remember(path: &Path) -> io::Result<()> {
    let folder = data_dir()?;
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("OrcaSlicer.txt"), path.to_string_lossy().as_bytes())
}

fn command(exe: &Path, args: &[&OsStr]) -> io::Result<ExitStatus> {
    Command::new(exe)
        .creation_flags(0x08000000)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
}

fn bridge(bridge: &Path, mode: &str, orca: &Path, target: &Path, folder: &Path, plate: Option<&str>) -> Result<bool, String> {
    let mut args = vec![OsStr::new(mode), orca.as_os_str(), target.as_os_str()];
    args.extend(plate.map(OsStr::new));
    let status = command(bridge, &args)
        .map_err(|e| format!("無法啟動 OrcaSlicer 介面。{e}"))?;
    match status.code() {
        Some(0) => Ok(true),
        Some(2) => Ok(false),
        _ => Err(fs::read_to_string(folder.join("desktop-error.txt"))
            .unwrap_or_else(|_| format!("OrcaSlicer 介面中斷。{status}"))),
    }
}

pub fn choose_presets(orca: &Path) -> Result<bool, String> {
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let tool = scratch.path().join("DesktopBridge.exe");
    fs::write(&tool, BRIDGE).map_err(|e| e.to_string())?;
    bridge(&tool, "--choose", orca, scratch.path(), scratch.path(), None)
}

pub fn open_model(engine: &Engine, source: &Path, orca: &Path) -> Report {
    let mut report = Report::default();
    let mut open = || -> Result<(), String> {
        let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
        let launcher = scratch.path().join("OrcaLauncher.exe");
        fs::write(&launcher, LAUNCHER).map_err(|e| e.to_string())?;
        let parent = data_dir().map_err(|e| e.to_string())?.join("Jobs");
        fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
        let pending = tempfile::Builder::new().prefix("desktop-open-").tempdir_in(parent)
            .map_err(|e| e.to_string())?;
        report = cad::run(engine, source, Some((pending.path(), Format::ThreeMf)));
        if let Some(model) = report.outputs.first().cloned() {
            let folder = pending.keep();
            let status = command(&launcher, &[orca.as_os_str(), model.as_os_str()])
                .map_err(|e| format!("無法啟動 OrcaSlicer。{e}"))?;
            if !status.success() {
                return Err(fs::read_to_string(folder.join("launch-error.txt"))
                    .unwrap_or_else(|_| format!("無法開啟 OrcaSlicer。{status}")));
            }
        }
        Ok(())
    };
    if let Err(error) = open() {
        report.errors.push(error);
    }
    report
}

pub fn slice(engine: &Engine, source: &Path, orca: &Path, plate: &str, progress: impl Fn(&str)) -> Report {
    let mut report = Report::default();
    if let Err(error) = slice_job(engine, source, orca, plate, &mut report, progress) {
        report.errors.push(error);
    }
    report
}

fn slice_job(
    engine: &Engine,
    source: &Path,
    orca: &Path,
    plate: &str,
    report: &mut Report,
    progress: impl Fn(&str),
) -> Result<(), String> {
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let tool = scratch.path().join("DesktopBridge.exe");
    let launcher = scratch.path().join("OrcaLauncher.exe");
    fs::write(&tool, BRIDGE).map_err(|e| e.to_string())?;
    fs::write(&launcher, LAUNCHER).map_err(|e| e.to_string())?;
    let parent = data_dir().map_err(|e| e.to_string())?.join("Jobs");
    fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let pending = tempfile::Builder::new().prefix("desktop-").tempdir_in(parent).map_err(|e| e.to_string())?;
    if !bridge(&tool, "--prepare", orca, pending.path(), pending.path(), (!plate.is_empty()).then_some(plate))? {
        return Ok(());
    }

    let folder = pending.keep();
    progress("正在匯出切片用的 3MF…");
    *report = cad::run(engine, source, Some((&folder, Format::ThreeMf)));
    let Some(model) = report.outputs.first().cloned() else {
        return Ok(());
    };
    progress("OrcaSlicer 正在背景切片…");
    let status = command(&launcher, &[OsStr::new("--slice"), orca.as_os_str(), model.as_os_str()])
        .map_err(|e| format!("無法啟動切片。{e}"))?;
    if !status.success() {
        let details = fs::read_to_string(folder.join("launch-error.txt")).unwrap_or_else(|_| status.to_string());
        return Err(format!("切片失敗。{}\n詳細記錄位於 {}", details.trim(), folder.join("slice.log").display()));
    }

    let preview = bridge(&tool, "--preview", orca, &model, &folder, None);
    let sliced = model.with_extension("gcode.3mf");
    if sliced.is_file() {
        report.outputs.insert(0, sliced);
    }
    preview.map(|_| ())
}

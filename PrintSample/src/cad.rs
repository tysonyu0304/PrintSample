use crate::viewport::Mesh;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::{ffi::OsStrExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    ThreeMf,
    Step,
    Both,
}

#[derive(Clone)]
pub enum Engine {
    SolidWorks,
    FreeCad { python: PathBuf, plugin: PathBuf },
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::ThreeMf => "3MF",
            Self::Step => "STEP",
            Self::Both => "兩種",
        }
    }
}

#[derive(Default)]
pub struct Report {
    pub mesh: Option<Mesh>,
    pub outputs: Vec<PathBuf>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub configuration: String,
}

pub fn accepted(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sldprt"))
}

struct Target {
    key: &'static str,
    path: PathBuf,
    destination: PathBuf,
}

pub fn run(engine: &Engine, source: &Path, conversion: Option<(&Path, Format)>) -> Report {
    let mut report = Report::default();
    if let Err(error) = run_job(engine, source, conversion, &mut report) {
        report.errors.push(error);
    }
    report
}

fn run_job(
    engine: &Engine,
    source: &Path,
    conversion: Option<(&Path, Format)>,
    report: &mut Report,
) -> Result<(), String> {
    if !source.is_absolute() || !accepted(source) || !source.is_file() {
        return Err("找不到指定的 .SLDPRT 零件檔。".into());
    }
    let scratch = tempfile::Builder::new()
        .prefix("printsample-")
        .tempdir()
        .map_err(|e| format!("無法建立暫存目錄。{e}"))?;
    let mut command = cad_command(engine, scratch.path(), source)?;

    let preview_path = scratch.path().join("preview.bin");
    let mut targets = Vec::new();
    let _destination_scratch;
    if let Some((folder, format)) = conversion {
        _destination_scratch = tempfile::Builder::new()
            .prefix(".printsample-")
            .tempdir_in(folder)
            .map_err(|e| format!("無法寫入輸出資料夾。{e}"))?;
        let stem = source.file_stem().ok_or("檔名缺少零件名稱。")?;
        for (kind, key) in [(Format::ThreeMf, "3mf"), (Format::Step, "step")] {
            if format != kind && format != Format::Both {
                continue;
            }
            let mut filename = stem.to_os_string();
            filename.push(".");
            filename.push(key);
            let destination = folder.join(filename);
            if destination.exists() {
                report.errors.push(format!("檔案已存在，已略過。{}", destination.display()));
                continue;
            }
            let path = _destination_scratch.path().join(format!("part.{key}"));
            let argument = match (engine, kind) {
                (Engine::SolidWorks, Format::ThreeMf) => "-ThreeMf",
                (_, Format::ThreeMf) => "-3mf",
                _ => "-step",
            };
            command.arg(argument).arg(&path);
            targets.push(Target { key, path, destination });
        }
        if targets.is_empty() {
            return Ok(());
        }
    } else {
        command.arg("-preview").arg(&preview_path);
    }

    let output = command.output().map_err(|e| format!("無法啟動 CAD 轉檔引擎。{e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut finished = Vec::new();
    let mut preview_finished = false;
    for (key, value) in stdout.lines().filter_map(|line| line.split_once('\t')) {
        match key {
            "configuration" => report.configuration = value.to_owned(),
            "preview" => preview_finished = true,
            "step" | "3mf" => finished.push(key),
            "warning" => report.warnings.push(value.to_owned()),
            "preview_error" | "step_error" | "3mf_error" | "error" => {
                report.errors.push(localize(value));
            }
            _ => {}
        }
    }
    if preview_finished {
        match Mesh::read(&preview_path) {
            Ok(mesh) => report.mesh = Some(mesh),
            Err(error) => report.errors.push(error),
        }
    }
    for target in targets {
        if !finished.contains(&target.key) {
            continue;
        }
        let result = check_header(&target.path, target.key)
            .and_then(|()| move_without_overwrite(&target.path, &target.destination));
        match result {
            Ok(()) => report.outputs.push(target.destination),
            Err(error) => report.errors.push(format!("{} 無法存檔。{error}", target.key.to_uppercase())),
        }
    }
    if !output.status.success() && report.errors.is_empty() {
        return Err(format!(
            "CAD 轉檔引擎中斷。{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    if report.errors.is_empty() && report.outputs.is_empty() && report.mesh.is_none() {
        return Err("CAD 引擎未回傳預覽或轉檔結果。".into());
    }
    Ok(())
}

fn cad_command(engine: &Engine, scratch: &Path, source: &Path) -> Result<Command, String> {
    let write_error = |e| format!("無法建立 CAD 工作檔。{e}");
    let mut command = match engine {
        Engine::SolidWorks => {
            let script = scratch.join("solidworks.ps1");
            let mut contents = vec![0xef, 0xbb, 0xbf];
            contents.extend_from_slice(include_bytes!("solidworks.ps1"));
            fs::write(&script, contents).map_err(write_error)?;
            let mut powershell = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            powershell.push(r"System32\WindowsPowerShell\v1.0\powershell.exe");
            let mut command = Command::new(powershell);
            command.args(["-NoProfile", "-NonInteractive", "-STA", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(script);
            command
        }
        Engine::FreeCad { python, plugin } => {
            if !python.is_file() || !plugin.is_file() {
                return Err("請設定 FreeCAD 的 python.exe 和 SolidWorks Import 的 sw2fc/convert.py。".into());
            }
            let script = scratch.join("freecad.py");
            fs::write(&script, include_bytes!("freecad.py")).map_err(write_error)?;
            fs::write(scratch.join("saved_mesh.py"), include_bytes!("saved_mesh.py")).map_err(write_error)?;
            let mut command = Command::new(python);
            command.args(["-X", "utf8"]).arg(script).arg("-plugin").arg(plugin);
            command
        }
    };
    command.creation_flags(0x08000000).arg("-source").arg(source); // CREATE_NO_WINDOW
    Ok(command)
}

fn localize(message: &str) -> String {
    if message.starts_with("Save changes in SOLIDWORKS") {
        return "零件有未儲存的變更。請先在 SOLIDWORKS 儲存，再重新整理預覽。".into();
    }
    if message.contains("80080005") || message.contains("80040154") {
        return format!("無法連線到 SOLIDWORKS。請開啟已授權的 SOLIDWORKS，關閉啟動畫面或對話框後重試。\n{message}");
    }
    message.to_owned()
}

fn check_header(path: &Path, format: &str) -> io::Result<()> {
    let signature: &[u8] = match format {
        "step" => b"ISO-10303-21;",
        _ => b"PK\x03\x04",
    };
    let mut header = vec![0; signature.len()];
    File::open(path)?.read_exact(&mut header)?;
    if header != signature {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "檔案格式無效"));
    }
    Ok(())
}

#[link(name = "kernel32")]
extern "system" {
    fn MoveFileW(existing: *const u16, new: *const u16) -> i32;
}

fn move_without_overwrite(source: &Path, destination: &Path) -> io::Result<()> {
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
    let source = wide(source);
    let destination = wide(destination);
    // Both buffers remain valid and NUL-terminated for the call. MoveFileW rejects existing files.
    if unsafe { MoveFileW(source.as_ptr(), destination.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

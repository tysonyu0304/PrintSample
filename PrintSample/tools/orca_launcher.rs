use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

fn validate(orca: &Path, model: &Path) -> io::Result<()> {
    if !orca.is_absolute() || !orca.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "OrcaSlicer executable was not found."));
    }
    if !model.is_absolute() || !model.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("3mf")) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "An absolute 3MF path is required."));
    }
    let mut signature = [0; 4];
    File::open(model)?.read_exact(&mut signature)?;
    if signature != *b"PK\x03\x04" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "The exported 3MF package is invalid."));
    }
    Ok(())
}

fn slicer(orca: &Path) -> io::Result<Command> {
    let directory = orca.parent().ok_or_else(|| io::Error::new(
        io::ErrorKind::InvalidInput, "OrcaSlicer installation path is invalid.",
    ))?;
    let mut command = Command::new(orca);
    command
        .current_dir(directory)
        .stdin(Stdio::null());
    Ok(command)
}

fn open(orca: &Path, model: &Path) -> io::Result<()> {
    validate(orca, model)?;
    slicer(orca)?
        .arg(model)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

fn slice(orca: &Path, model: &Path) -> io::Result<()> {
    validate(orca, model)?;
    let job = model.parent().expect("validated absolute file path");
    let process = job.join("process.json");
    let printer = job.join("machine.json");
    let filament = job.join("filament.json");
    let mut settings = process.as_os_str().to_owned();
    if job.as_os_str().to_string_lossy().contains(';') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "The job directory contains a semicolon."));
    }
    settings.push(";");
    settings.push(&printer);
    let profile = job.join("orca-data");
    std::fs::create_dir_all(&profile)?;
    let log = File::create(job.join("slice.log"))?;
    let status = slicer(orca)?
        .arg(model)
        .arg("--load-settings").arg(settings)
        .arg("--load-filaments").arg(filament)
        .args(["--arrange", "1", "--orient", "0", "--slice", "0", "--min-save", "--export-3mf", "sliced.gcode.3mf"])
        .arg("--outputdir").arg(job)
        .arg("--datadir").arg(profile)
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("OrcaSlicer CLI exited with {status}. Details are in slice.log.")));
    }
    validate(orca, &job.join("sliced.gcode.3mf"))
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1).peekable();
    let slicing = args.peek().is_some_and(|arg| arg == OsStr::new("--slice"));
    if slicing {
        args.next();
    }
    let (Some(orca), Some(model), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("Usage: OrcaLauncher.exe [--slice] <OrcaSlicer.exe> <model.3mf>");
        return ExitCode::FAILURE;
    };
    let orca = PathBuf::from(orca);
    let model = PathBuf::from(model);
    let result = if slicing { slice(&orca, &model) } else { open(&orca, &model) };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if model.is_absolute() {
                if let Some(directory) = model.parent() {
                    if let Ok(mut details) = OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(directory.join("launch-error.txt"))
                    {
                        let _ = writeln!(details, "{error}");
                    }
                }
            }
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

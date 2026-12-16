use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=tools");
    println!("cargo:rerun-if-env-changed=PRINTSAMPLE_CSC");
    println!("cargo:rerun-if-env-changed=PRINTSAMPLE_SW_ADDIN_ZIP");
    let dependencies = [
        "System.Windows.Forms.dll",
        "System.Web.Extensions.dll",
        "System.Drawing.dll",
        "System.IO.Compression.dll",
        "System.IO.Compression.FileSystem.dll",
    ];
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let bundled_addin = output.join("SolidWorksAddin.zip");
    if let Some(source) = env::var_os("PRINTSAMPLE_SW_ADDIN_ZIP") {
        let source = PathBuf::from(source);
        println!("cargo:rerun-if-changed={}", source.display());
        fs::copy(source, bundled_addin).expect("Copy the SOLIDWORKS add-in installer ZIP");
    } else {
        fs::write(bundled_addin, []).expect("Write the empty SOLIDWORKS add-in payload");
    }
    let compiler = env::var_os("PRINTSAMPLE_CSC").expect("Set PRINTSAMPLE_CSC to the Visual Studio Roslyn csc.exe");
    let exit = Command::new(compiler)
        .args(["/nologo", "/target:winexe", "/platform:x64", "/optimize+", "/codepage:65001"])
        .arg(format!("/out:{}", output.join("DesktopBridge.exe").display()))
        .args(dependencies.map(|name| format!("/reference:{name}")))
        .args(["tools/DesktopBridge.cs", "tools/SlicePresets.cs", "tools/SlicePreview.cs"])
        .status()
        .expect("Start the Visual Studio C# compiler");
    assert!(exit.success(), "Build the OrcaSlicer setup and preview helper");

    let exit = Command::new(env::var_os("RUSTC").expect("Cargo Rust compiler"))
        .args(["--edition=2021", "-O", "-C", "target-feature=+crt-static", "-C", "strip=symbols"])
        .arg("--target")
        .arg(env::var_os("TARGET").expect("Cargo build target"))
        .arg("-o")
        .arg(output.join("OrcaLauncher.exe"))
        .arg("tools/orca_launcher.rs")
        .status()
        .expect("Start the Rust compiler");
    assert!(exit.success(), "Build the OrcaSlicer command-line launcher");
}

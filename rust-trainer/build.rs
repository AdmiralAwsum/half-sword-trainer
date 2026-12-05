use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if !kits_bin.is_dir() {
        return None;
    }
    let mut versions: Vec<PathBuf> = fs::read_dir(kits_bin)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    versions.sort();
    versions.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/FoolsFavour.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=Windows Kits x64 rc.exe not found; EXE icon resource skipped.");
        return;
    };

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico_path = manifest_dir.join("assets").join("FoolsFavour.ico");
    if !ico_path.is_file() {
        println!("cargo:warning=assets/FoolsFavour.ico missing; EXE icon resource skipped.");
        return;
    }

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_path = out_dir.join("app.rc");
    let res_path = out_dir.join("app.res");

    let rc_content = format!(
        r#"1 ICON "{ico_escaped}"
1 VERSIONINFO
FILEVERSION 2,0,0,0
PRODUCTVERSION 2,0,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "Half Sword - The Fool's Favour"
            VALUE "FileVersion", "2.0.0.0"
            VALUE "InternalName", "HalfSwordTrainer.exe"
            VALUE "OriginalFilename", "HalfSwordTrainer.exe"
            VALUE "ProductName", "Half Sword - The Fool's Favour"
            VALUE "ProductVersion", "2.0.0.0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    if fs::write(&rc_path, rc_content).is_err() {
        println!("cargo:warning=Could not write app.rc; EXE icon resource skipped.");
        return;
    }

    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status();

    match status {
        Ok(s) if s.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        _ => {
            println!("cargo:warning=rc.exe failed to compile app.rc; EXE icon resource skipped.");
        }
    }
}

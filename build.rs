use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn compile_resource(
    msvc: bool,
    rc: &Path,
    object: &Path,
) -> std::io::Result<std::process::ExitStatus> {
    if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(object)
            .arg(rc)
            .status()
    } else {
        Command::new(env::var_os("WINDRES").unwrap_or_else(|| "windres".into()))
            .args(["-i"])
            .arg(rc)
            .args(["-O", "coff", "-o"])
            .arg(object)
            .status()
    }
}

fn version_resource(version: &str) -> String {
    let mut parts = [0u16; 4];
    for (slot, part) in parts.iter_mut().zip(version.split('.')) {
        let numeric = part.split(|c| c == '-' || c == '+').next().unwrap_or("");
        *slot = numeric.parse().unwrap_or(0);
    }
    let [major, minor, patch, build] = parts;
    let version = version.replace('"', "");
    format!(
        r#"1 VERSIONINFO
 FILEVERSION {major},{minor},{patch},{build}
 PRODUCTVERSION {major},{minor},{patch},{build}
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "CompanyName", "Taskly"
   VALUE "FileDescription", "Taskly - Local-first task manager"
   VALUE "FileVersion", "{version}"
   VALUE "InternalName", "taskly"
   VALUE "LegalCopyright", "Copyright (C) 2026 Taskly"
   VALUE "OriginalFilename", "taskly.exe"
   VALUE "ProductName", "Taskly"
   VALUE "ProductVersion", "{version}"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
    )
}

fn main() {
    println!("cargo:rerun-if-changed=assets/taskly.ico");
    println!("cargo:rerun-if-changed=assets/taskly.rc");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let version_rc = out.join("taskly-version.rc");
    fs::write(&version_rc, version_resource(&version)).unwrap();

    let resources = [
        (
            PathBuf::from("assets/taskly.rc"),
            out.join(if msvc { "taskly.res" } else { "taskly-icon.o" }),
        ),
        (
            version_rc,
            out.join(if msvc {
                "taskly-version.res"
            } else {
                "taskly-version.o"
            }),
        ),
    ];
    for (rc, object) in resources {
        match compile_resource(msvc, &rc, &object) {
            Ok(status) if status.success() => {
                println!("cargo:rustc-link-arg-bin=taskly={}", object.display());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                println!(
                    "cargo:warning=Windows resource compiler not found; skipping EXE resources"
                );
                break;
            }
            result => panic!("Failed to compile Taskly resources ({rc:?}): {result:?}"),
        }
    }
}

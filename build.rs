use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/taskly.ico");
    println!("cargo:rerun-if-changed=assets/taskly.rc");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rc = "assets/taskly.rc";
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let object = out.join(if msvc { "taskly.res" } else { "taskly-icon.o" });
    let mut compiler = if msvc {
        let mut cmd = Command::new("rc.exe");
        cmd.args(["/nologo", "/fo"]).arg(&object).arg(rc);
        cmd
    } else {
        println!("cargo:rerun-if-env-changed=WINDRES");
        let mut cmd = Command::new(env::var_os("WINDRES").unwrap_or_else(|| "windres".into()));
        cmd.args(["-i", rc, "-O", "coff", "-o"]).arg(&object);
        cmd
    };
    match compiler.status() {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg-bin=taskly={}", object.display());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("cargo:warning=Windows resource compiler not found; skipping EXE icon");
        }
        result => panic!("Failed to compile the Taskly icon: {result:?}"),
    }
}

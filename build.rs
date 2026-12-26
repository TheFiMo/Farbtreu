//! On Windows, embeds the program icon and version information in the executable.
use std::{env, fs, path::Path, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/farbtreu.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = env::var("OUT_DIR").unwrap();
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let (rc, gnu) = (Path::new(&out).join("icon.rc"), env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu"));
    let text = format!(
        "1 ICON \"assets/farbtreu.ico\"\n1 VERSIONINFO\nFILEVERSION {n},0\nPRODUCTVERSION {n},0\nFILEOS 0x40004\nFILETYPE 1\nBEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"040904B0\"\n  BEGIN\n   VALUE \"CompanyName\", \"Farbtreu\"\n   VALUE \"FileDescription\", \"Farbtreu\"\n   VALUE \"FileVersion\", \"{v}\"\n   VALUE \"OriginalFilename\", \"Farbtreu.exe\"\n   VALUE \"ProductName\", \"Farbtreu\"\n   VALUE \"ProductVersion\", \"{v}\"\n  END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  VALUE \"Translation\", 0x409, 1200\n END\nEND\n",
        n = v.replace('.', ",")
    );
    fs::write(&rc, text).unwrap();
    let obj = Path::new(&out).join(if gnu { "icon.o" } else { "icon.res" });
    let done = if gnu { Command::new("windres").arg(&rc).args(["-O", "coff", "-o"]).arg(&obj).status() } else { Command::new("rc.exe").args(["/nologo", "/fo"]).arg(&obj).arg(&rc).status() };
    match done {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", obj.display()),
        e => println!("cargo:warning=executable without icon and version information: {e:?}"),
    }
}

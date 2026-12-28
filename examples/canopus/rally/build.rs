//! Optional C implementation for Canopus.mixed.toml. No shell, make,
//! platform-specific compiler paths or host-code link flags.
use std::{env, path::PathBuf, process::Command};

fn run(cmd: &mut Command) {
    let status = cmd.status().expect("unable to start target tool");
    assert!(status.success(), "{cmd:?} returned {status}");
}

fn main() {
    println!("cargo:rerun-if-changed=src/point.c");
    if env::var_os("CARGO_FEATURE_NATIVE_SCORE").is_none() {
        return;
    }
    let target = env::var("TARGET").unwrap().replace(['.', '-'], "_");
    let tool = |name: &str| {
        let var = format!("{name}_{target}");
        println!("cargo:rerun-if-env-changed={var}");
        env::var_os(&var).unwrap_or_else(|| panic!("missing {var}"))
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let obj = out.join("point.o");
    run(Command::new(tool("CC"))
        .args(tool("CFLAGS").to_str().unwrap().split_whitespace())
        .args(["-ffreestanding", "-Os", "-c", "src/point.c", "-o"])
        .arg(&obj));
    run(Command::new(tool("AR"))
        .arg("rcs")
        .arg(out.join("libpoint.a"))
        .arg(obj));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=point");
}

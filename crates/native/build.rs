use std::{env, error::Error, fs, path::PathBuf, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    // Build the embedded archive with its locked Rust dependencies. A separate
    // target directory avoids re-entering the parent Cargo build directory.
    for path in [
        "../runtime/src",
        "../runtime/Cargo.toml",
        "../../Cargo.lock",
        "../../Cargo.toml",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    let target = env::var("TARGET")?;
    let build = out.join("embedded");
    let status = Command::new(env::var_os("CARGO").ok_or("missing CARGO")?)
        .args([
            "rustc",
            "--locked",
            "--offline",
            "--release",
            "--lib",
            "--crate-type=staticlib",
            "-p",
            "kurumi-runtime",
            "--target",
            &target,
            "--target-dir",
        ])
        .arg(&build)
        .env("CARGO_PROFILE_RELEASE_PANIC", "abort")
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "2")
        .args(["--", "-Crelocation-model=pic", "-Dwarnings"])
        .status()?;
    if !status.success() {
        return Err(format!("runtime compilation failed ({status})").into());
    }
    fs::copy(
        build.join(target).join("release/libkurumi_runtime.a"),
        out.join("libkurumi.a"),
    )?;
    Ok(())
}

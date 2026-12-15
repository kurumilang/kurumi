use std::{env, error::Error, path::PathBuf, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    // The CLI carries the target archive so building a program never needs rustc.
    println!("cargo:rerun-if-changed=../runtime/src");
    let archive =
        PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?).join("libkurumi.a");
    let status = Command::new(env::var_os("RUSTC").ok_or("missing RUSTC")?)
        .args([
            "--crate-name",
            "kurumi_runtime",
            "--edition=2024",
            "--crate-type=staticlib",
            "-Cpanic=abort",
            "-Crelocation-model=pic",
            "-Copt-level=2",
            "-Dwarnings",
            "--target",
        ])
        .arg(env::var("TARGET")?)
        .arg("../runtime/src/lib.rs")
        .arg("-o")
        .arg(archive)
        .status()?;
    if !status.success() {
        return Err(format!("runtime compilation failed ({status})").into());
    }
    Ok(())
}

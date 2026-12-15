use kurumi_compiler::{Analysis, CompileError, escape, mir};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{self, Command},
};

#[cfg(unix)]
use std::os::unix::{fs::DirBuilderExt, process::ExitStatusExt};

struct Staging(PathBuf);

impl Staging {
    fn new(parent: &Path) -> io::Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        for attempt in 0..64 {
            let path = parent.join(format!(".kurumi-{}-{attempt}", process::id()));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot reserve private build directory",
        ))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("warning: could not remove temporary build files: {error}");
        }
    }
}

fn output_parent(target: &Path) -> &Path {
    target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn report(error: CompileError, mut stderr: impl io::Write) -> io::Result<u8> {
    let (label, code) = match error {
        CompileError::Limit(_) => ("error", 1),
        CompileError::Internal(_) => ("internal compiler error", 3),
    };
    writeln!(stderr, "{label}: {error}")?;
    Ok(code)
}

pub fn native(analysis: &Analysis<'_>, path: &Path, release: bool, run: bool) -> io::Result<u8> {
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "native compilation requires x86_64-unknown-linux-gnu",
        ));
    }
    let bytes =
        match mir::lower(analysis).and_then(|program| kurumi_native::object(&program, release)) {
            Ok(bytes) => bytes,
            Err(error) => return report(error, io::stderr().lock()),
        };
    let target = path.with_extension("");
    let parent = if run {
        std::env::temp_dir()
    } else {
        output_parent(&target).to_owned()
    };
    let dir = Staging::new(&parent)?;
    fs::write(dir.0.join("program.o"), bytes)?;
    fs::write(dir.0.join("support.c"), kurumi_native::SUPPORT)?;
    fs::write(dir.0.join("libkurumi.a"), kurumi_native::RUNTIME)?;
    // Only the fixed support source reaches the C compiler. Linker inputs
    // have constant names relative to a private, freshly created directory.
    let link = Command::new("/usr/bin/cc")
        .current_dir(&dir.0)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TMPDIR", ".")
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-fPIE",
            "-pie",
            "-Wl,--gc-sections,-u,kr_alloc_v1,-z,text,-z,noexecstack",
            "support.c",
            "program.o",
            "libkurumi.a",
            "-static-libgcc",
            "-o",
            "program",
        ])
        .output()
        .map_err(|e| io::Error::other(format!("cannot start /usr/bin/cc: {e}")))?;
    if !link.status.success() {
        return Err(io::Error::other(format!(
            "link failed ({}): {}",
            link.status,
            escape(String::from_utf8_lossy(&link.stderr).trim())
        )));
    }
    let binary = dir.0.join("program");
    if run {
        let status = Command::new(binary)
            .status()
            .map_err(|e| io::Error::other(format!("cannot run executable: {e}")))?;
        #[cfg(unix)]
        if let Some(signal) = status.signal() {
            eprintln!("program terminated by signal {signal}");
            return Ok((128 + signal) as u8);
        }
        return Ok(status.code().unwrap_or(1) as u8);
    }
    // Atomic, no-clobber publication also rejects existing symlinks.
    fs::hard_link(binary, &target).map_err(|e| {
        io::Error::other(format!(
            "cannot publish {}: {e}",
            escape(&target.to_string_lossy())
        ))
    })?;
    println!("Built {}", escape(&target.to_string_lossy()));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_output_uses_current_directory() {
        assert_eq!(output_parent(Path::new("app")), Path::new("."));
        assert_eq!(output_parent(Path::new("bin/app")), Path::new("bin"));
    }

    #[test]
    fn exit_code_depends_on_error_kind() {
        let mut output = Vec::new();
        assert_eq!(
            report(CompileError::Limit("failure"), &mut output).unwrap(),
            1
        );
        assert_eq!(
            report(CompileError::Internal("failure".into()), &mut output).unwrap(),
            3
        );
        assert_eq!(
            output,
            b"error: failure\ninternal compiler error: failure\n"
        );
    }
}

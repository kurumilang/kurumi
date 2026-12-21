fn main() -> std::process::ExitCode {
    use std::io::Write;
    let mut args = std::env::args_os().skip(1);
    let Some(dir) = args.next() else {
        return 2.into();
    };
    let msg = kurumiup::launch(std::path::Path::new(&dir), args);
    let _ = writeln!(std::io::stderr().lock(), "kurumi-launch: {msg}");
    4.into()
}

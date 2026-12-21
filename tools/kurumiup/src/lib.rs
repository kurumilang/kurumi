// Propagate even buffered write failures before returning a successful status.
fn output(args: std::fmt::Arguments<'_>) -> Result<(), (u8, &'static str)> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    out.write_fmt(args)
        .and_then(|_| out.flush())
        .map_err(|_| (6, "cannot write stdout"))
}
macro_rules! line {
    ($($arg:tt)*) => { crate::output(format_args!("{}\n", format_args!($($arg)*)))? };
}
use store::lifecycle;
mod host;
mod policy;
mod release;
mod store;
mod ui;
mod verify;
mod version;
#[derive(Clone, Copy, PartialEq)]
pub enum Route {
    Managed,
    Manual,
}
impl Route {
    fn name(self) -> &'static str {
        match self {
            Self::Manual => "kurumi-manual",
            Self::Managed => "kurumiup",
        }
    }
    fn bin(self) -> &'static str {
        match self {
            Self::Manual => ".local/kurumi-manual/bin",
            Self::Managed => ".local/bin",
        }
    }
}

use std::{env, ffi::OsString, process::ExitCode};
use version::Version;

const HELP: &str = "Native Kurumi tools | Linux x86-64
  --version | doctor | --help
  list | current | uninstall VERSION
  Production trust unavailable until owner approval:
  install VERSION --from DIR | update VERSION --from DIR
  default VERSION | rollback VERSION
  --quiet and --no-color may precede a command";

fn run(route: Route, args: &[OsString]) -> Result<(), (u8, &'static str)> {
    let usage = (2, "invalid arguments");
    let mut args = args;
    let mut quiet = false;
    let mut plain = false;
    while let Some((arg, tail)) = args.split_first() {
        match arg.to_str() {
            Some("--quiet") if !quiet => quiet = true,
            Some("--no-color") if !plain => plain = true,
            _ => break,
        }
        args = tail;
    }
    let ui = ui::Ui::new(quiet, plain);
    let (cmd, rest) = args.split_first().ok_or(usage)?;
    let version_ok = || {
        rest.first()
            .and_then(|s| s.to_str())
            .and_then(Version::parse)
            .is_some()
    };
    match (cmd.to_str(), rest) {
        (Some("--version"), []) => line!(
            "{} {} ({}-{}-{})",
            route.name(),
            env!("CARGO_PKG_VERSION"),
            env::consts::ARCH,
            env::consts::OS,
            if cfg!(target_env = "gnu") {
                "gnu"
            } else {
                "unsupported"
            }
        ),
        (Some("--help"), []) => {
            line!("{} | {HELP}", route.name());
            if route == Route::Managed {
                line!(
                    "  Verified setup only: --bootstrap VERSION --from DIR
  Manager removal: --remove-manager MANAGER_VERSION"
                );
            }
        }
        (Some("doctor"), []) => {
            let status = host::doctor(quiet, route);
            let report = lifecycle::read(route, "doctor");
            if let Ok(ref text) = report {
                output(format_args!("{text}"))?
            } else if let Err(e) = report {
                ui::warning(format_args!("store: {e}"));
            }
            status?;
            report.map_err(|e| (5, e))?;
        }
        (Some(op @ ("install" | "update" | "--bootstrap")), [_, flag, dir])
            if version_ok()
                && (op != "--bootstrap" || route == Route::Managed)
                && flag == "--from"
                && !dir.is_empty()
                && !dir.as_encoded_bytes().starts_with(b"-") =>
        {
            let v = rest[0].to_str().ok_or(usage)?;
            if op != "update" {
                ui.setup();
            }
            ui.status(&format!("Checking local release {v}"));
            let verified = verify::local(std::path::Path::new(dir), v).map_err(|e| (4, e))?;
            ui.status("Verified signature, metadata and payload hashes.");
            if op == "--bootstrap" {
                ui.status("Checking manager identity and launcher.");
                lifecycle::manager(release::MANAGER, Some(verified)).map_err(|e| (5, e))?;
                ui.status(&format!("Manager {} active.", release::MANAGER));
            } else {
                ui.status(if op == "update" {
                    "Checking update eligibility."
                } else {
                    "Checking archive and installation."
                });
                lifecycle::change(route, op, v, Some(verified), &ui).map_err(|e| (5, e))?;
                ui.status(&format!(
                    "{} {v} complete. Run {} current to check selection.",
                    op,
                    route.name()
                ));
            }
        }
        (Some("--remove-manager"), [v]) if route == Route::Managed && version_ok() => {
            lifecycle::manager(v.to_str().ok_or(usage)?, None).map_err(|e| (5, e))?;
            ui.status("Manager version removed. Compiler store retained.");
        }
        (Some(op @ ("default" | "rollback" | "uninstall")), [v]) if version_ok() => {
            let v = v.to_str().ok_or(usage)?;
            ui.status(&format!("{op} {v}: checking installation."));
            if op != "uninstall" {
                policy::production().map_err(|e| (4, e))?;
            }
            lifecycle::change(route, op, v, None, &ui).map_err(|e| (5, e))?;
            ui.status(&format!("{op} {v} complete."));
        }
        (Some(op @ ("list" | "current")), []) => output(format_args!(
            "{}",
            lifecycle::read(route, op).map_err(|e| (3, e))?
        ))?,
        _ => return Err(usage),
    }
    Ok(())
}

pub fn cli(route: Route) -> ExitCode {
    match run(route, &env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err((status, message)) => {
            ui::error(route.name(), status, message);
            ExitCode::from(status)
        }
    }
}

pub use verify::launcher::launch;

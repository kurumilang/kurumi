use std::{
    env,
    io::{self, IsTerminal, Write},
};

const PINK: &str = "\x1b[38;2;245;166;216m";
const BLUE: &str = "\x1b[38;2;141;187;255m";
const RESET: &str = "\x1b[0m";
const MARK: [&str; 5] = [
    "#  # #  # ###  #  # #   # ###",
    "# #  #  # #  # #  # ## ##  # ",
    "##   #  # ###  #  # # # #  # ",
    "# #  #  # # #  #  # #   #  # ",
    "#  #  ##  #  #  ##  #   # ###",
];
pub struct Ui {
    quiet: bool,
    tty: bool,
    color: bool,
    width: usize,
    utf8: bool,
}
impl Ui {
    pub fn new(quiet: bool, plain: bool) -> Self {
        let tty = io::stderr().is_terminal()
            && io::stdout().is_terminal()
            && env::var("TERM").is_ok_and(|t| !t.is_empty() && t != "dumb");
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .filter_map(|k| env::var(k).ok())
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .to_ascii_lowercase();
        Self {
            quiet,
            tty,
            color: tty && !plain && env::var_os("NO_COLOR").is_none(),
            width: env::var("COLUMNS")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(30),
            utf8: locale.contains("utf-8") || locale.contains("utf8"),
        }
    }
    fn banner(&self) -> String {
        if self.quiet || !self.tty || self.width < 6 {
            return String::new();
        }
        let (pink, blue, reset) = if self.color {
            (PINK, BLUE, RESET)
        } else {
            ("", "", "")
        };
        if self.width < 30 {
            return format!("{pink}KURU{blue}MI{reset}\n");
        }
        let mut out = String::new();
        for row in MARK {
            let (a, b) = row.split_at(20);
            out += &format!("{pink}{a}{blue}{}{reset}\n", b.trim_end());
        }
        if self.utf8 {
            out.replace('#', "█")
        } else {
            out
        }
    }
    pub fn setup(&self) {
        let _ = io::stderr().write_all(self.banner().as_bytes());
    }
    pub fn status(&self, text: &str) {
        if !self.quiet {
            let _ = writeln!(io::stderr(), "{text}");
        }
    }
}
pub fn warning(args: std::fmt::Arguments<'_>) {
    let _ = writeln!(io::stderr(), "{args}");
}

pub fn error(name: &str, code: u8, msg: &str) {
    let hint = match (code, msg) {
        (6, _) => "Check the output file or pipe reader.",
        (2, _) => "Run --help for syntax.",
        (_, s) if s.contains("trust disabled") => {
            "Wait for an approved release. Do not bypass verification."
        }
        (_, s) if s.contains("busy") => "Wait for other operations to finish, then retry.",
        (_, s) if s.contains("conflict") || s.contains("foreign") => {
            "Inspect PATH and launcher ownership. Keep existing files intact."
        }
        (_, s) if s.contains("journal") || s.contains("recovery") => {
            "Preserve the store and journal. Run doctor before retrying."
        }
        (3, _) => "Run list to inspect installed versions.",
        (4, _) => "Check prerequisites and verify the local release against trusted instructions.",
        _ => "Run doctor and inspect the store before retrying.",
    };
    let _ = writeln!(io::stderr(), "{name}: error [{code}]: {msg}\n{hint}");
}
#[test]
fn banner_modes() {
    let mut u = Ui {
        quiet: false,
        tty: true,
        color: true,
        width: 30,
        utf8: true,
    };
    let b = u.banner();
    assert!(b.contains(PINK) && b.contains(BLUE) && b.contains('█') && b.lines().count() == 5);
    u.color = false;
    u.utf8 = false;
    assert!(
        u.banner().is_ascii()
            && !u.banner().contains('\x1b')
            && u.banner().lines().all(|l| l.len() < 30)
    );
    u.width = 11;
    assert_eq!(u.banner(), "KURUMI\n");
    u.quiet = true;
    assert!(u.banner().is_empty());
    u.quiet = false;
    u.tty = false;
    assert!(u.banner().is_empty());
}

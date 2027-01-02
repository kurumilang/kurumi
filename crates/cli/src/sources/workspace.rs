// Only the local operator selects the workspace. Caller paths are exact map keys.
use super::*;
use serde_json::{Value, json};
use std::process::{Command, Stdio};

pub struct Workspace {
    root: File,
    allowed: Option<(String, String)>,
}
#[derive(Default)]
struct Snapshot {
    files: BTreeMap<String, String>,
    count: usize,
    bytes: usize,
}

fn source(parent: &File, name: &OsStr) -> io::Result<String> {
    let pinned = pin(parent, name, false)?;
    let file = File::open(handle(&pinned))?;
    let meta = file.metadata()?;
    if meta.nlink() != 1 || meta.len() > 65536 {
        return Err(io::Error::other("unsafe or oversized file"));
    }
    String::from_utf8(read_snapshot(&file, &meta, 65536)?).map_err(io::Error::other)
}
impl Snapshot {
    fn collect(&mut self, dir: &File, prefix: &str, depth: usize) -> io::Result<()> {
        if depth > 12 {
            return Err(io::Error::other("depth limit"));
        }
        for item in std::fs::read_dir(handle(dir))? {
            self.count += 1;
            if self.count > 512 {
                return Err(io::Error::other("entry limit"));
            }
            let item = item?;
            let kind = item.file_type()?;
            if kind.is_symlink() {
                return Err(io::Error::other("symlink"));
            }
            let name = item.file_name();
            let s = name.to_str().ok_or(io::ErrorKind::InvalidData)?;
            if s.starts_with('.') || (!kind.is_dir() && !s.ends_with(".krm")) {
                continue;
            }
            if !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let key = format!("{prefix}/{s}");
            if kind.is_dir() {
                self.collect(&pin(dir, &name, true)?, &key, depth + 1)?;
            } else {
                let body = source(dir, &name)?;
                self.bytes += body.len();
                if self.bytes > 2 * 1024 * 1024 {
                    return Err(io::Error::other("byte limit"));
                }
                self.files.insert(key, body);
            }
        }
        Ok(())
    }
}
pub const EXTRA: [(&str, &str); 10] = [
    ("workspace", "Inspect package name and entry point"),
    ("modules", "List local Kurumi source files"),
    (
        "dependencies",
        "List declared dependency names without fetching packages",
    ),
    (
        "project_check",
        "Validate the manifest and type-check local imports",
    ),
    (
        "project_diagnostics",
        "Get compiler diagnostics for the project entry",
    ),
    (
        "workspace_symbols",
        "List declarations with relative paths and UTF-16 ranges",
    ),
    ("format", "Preview a formatted local file"),
    ("tests", "List standalone test paths"),
    ("templates", "Discover official sample projects"),
    (
        "run_test",
        "Run the single operator-approved standalone test in isolation",
    ),
];

impl Workspace {
    pub fn open(path: &Path, allow: Option<String>) -> io::Result<Self> {
        let mut w = Self {
            root: pin_dir_path(path)?,
            allowed: None,
        };
        if let Some(key) = allow {
            let (_, mut snapshot) = w.scan()?;
            let body = snapshot
                .files
                .remove(&key)
                .filter(|_| key.ends_with("_test.krm"))
                .ok_or(io::ErrorKind::InvalidInput)?;
            let parsed = kurumi_compiler::parse("case.krm", body.as_bytes());
            if !parsed.diagnostics.is_empty()
                || parsed
                    .tokens
                    .iter()
                    .any(|token| token.kind == kurumi_compiler::Kind::Import)
            {
                return Err(io::Error::other("approved test must parse without imports"));
            }
            w.allowed = Some((key, body));
        }
        Ok(w)
    }
    pub fn enabled(&self, name: &str) -> bool {
        name != "run_test" || self.allowed.is_some()
    }
    fn scan(&self) -> io::Result<(crate::manifest::ProjectManifest, Snapshot)> {
        let manifest = crate::manifest::parse_project_manifest(&source(
            &self.root,
            OsStr::new("kurumi.toml"),
        )?)?;
        let mut snap = Snapshot::default();
        for part in ["src", "tests"] {
            match pin(&self.root, OsStr::new(part), true) {
                Ok(dir) => snap.collect(&dir, part, 1)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
        Ok((manifest, snap))
    }
    pub fn call(&self, name: &str, args: &Value) -> Result<Value, &'static str> {
        let needs_path = matches!(name, "format" | "run_test");
        if !self.enabled(name) {
            return Err("TEST_DISABLED");
        }
        if !(args.is_null() && !needs_path
            || args
                .as_object()
                .is_some_and(|a| a.len() == usize::from(needs_path)))
        {
            return Err("INVALID_ARGUMENT");
        }
        if name == "templates" {
            return Ok(json!([
                "examples/discord/minimal",
                "examples/tasks",
                "examples/package_app",
                "examples/file_tool.krm",
                "examples/essentials/40_type_aliases.krm",
                "examples/essentials/41_priority_queue.krm"
            ]));
        }
        let (m, s) = self.scan().map_err(|_| "WORKSPACE_INVALID")?;
        match name {
            "workspace" => Ok(
                json!({"name":m.name,"entry":m.entry,"entryExists":s.files.contains_key(m.entry.to_str().unwrap_or(""))}),
            ),
            "modules" => Ok(json!(s.files.keys().collect::<Vec<_>>())),
            "tests" => Ok(json!(
                s.files
                    .keys()
                    .filter(|p| p.ends_with("_test.krm"))
                    .collect::<Vec<_>>()
            )),
            "dependencies" => Ok(json!(m.dependency_names())),
            "workspace_symbols" => {
                let mut out = vec![];
                for (path, text) in s.files {
                    let symbols = crate::lsp::Document::new(0, text).symbols();
                    for symbol in symbols.as_array().ok_or("SYMBOL_ERROR")? {
                        if out.len() == 128 {
                            return Ok(json!({"symbols":out,"truncated":true}));
                        }
                        out.push(json!({"file":path,"symbol":symbol}));
                    }
                }
                Ok(json!({"symbols":out,"truncated":false}))
            }
            "format" | "run_test" => {
                let key = args["path"].as_str().ok_or("INVALID_ARGUMENT")?;
                let text = s.files.get(key).ok_or("PATH_DENIED")?;
                if name == "run_test" {
                    if !self
                        .allowed
                        .as_ref()
                        .is_some_and(|(k, t)| k == key && t == text)
                    {
                        return Err("TEST_NOT_APPROVED");
                    }
                    return isolated(text).map_err(|_| "SANDBOX_ERROR");
                }
                let parsed = kurumi_compiler::parse("buffer.krm", text.as_bytes());
                if !parsed.diagnostics.is_empty() {
                    return Err("INVALID_SOURCE");
                }
                Ok(
                    json!({"text":crate::format::render(text,&parsed.tokens).ok_or("INVALID_SOURCE")?}),
                )
            }
            "project_check" | "project_diagnostics" => {
                let entry = m
                    .entry
                    .file_name()
                    .and_then(OsStr::to_str)
                    .ok_or("INVALID_ENTRY")?;
                let base = m.entry.parent().ok_or("INVALID_ENTRY")?;
                let mut combined = String::new();
                let a = kurumi_compiler::check_project(entry, &mut combined, |key, limit| {
                    let path = base.join(key);
                    let body = s
                        .files
                        .get(path.to_str().unwrap_or(""))
                        .ok_or(io::ErrorKind::NotFound)?;
                    Ok(body.as_bytes()[..body.len().min(limit)].to_vec())
                })
                .map_err(|_| "PROJECT_READ_ERROR")?;
                let reports:Vec<_>=a.diagnostics.iter().take(64).map(|d|{
                    let (file,span)=a.source_span(d.span);
                    json!({"file":base.join(file),"code":d.code,"message":d.message,"start":span.start,"end":span.end})
                }).collect();
                Ok(
                    json!({"ok":a.diagnostics.is_empty(),"errors":a.diagnostics.len(),"diagnostics":reports}),
                )
            }
            _ => Err("UNKNOWN_TOOL"),
        }
    }
}

// Never mount the project, inherit credentials or accept program arguments.
fn isolated(text: &str) -> io::Result<Value> {
    use std::io::Write;
    let mut child = Command::new("/usr/bin/timeout")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .current_dir("/")
        .args([
            "--kill-after=1s",
            "10s",
            "/usr/bin/prlimit",
            "--as=1073741824",
            "--cpu=6",
            "--nofile=64",
            "--fsize=100663296",
            "--",
            "/usr/bin/bwrap",
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib",
            "/lib64",
            "--symlink",
            "usr/bin",
            "/bin",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--size",
            "134217728",
            "--tmpfs",
            "/tmp",
            "--ro-bind",
        ])
        .arg(std::env::current_exe()?)
        .args([
            "/kurumi",
            "--chdir",
            "/tmp",
            "--file",
            "0",
            "/tmp/case.krm",
            "--",
            "/kurumi",
            "run",
            "case.krm",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let sent = child.stdin.take().unwrap().write_all(text.as_bytes());
    let status = child.wait()?;
    sent?;
    Ok(
        json!({"ok":status.success(),"exit":status.code(),"code":match status.code(){Some(0)=>"PASS",Some(124|137)=>"TIMEOUT",_=>"TEST_OR_SANDBOX_FAILED"}}),
    )
}

//! Local manifest (`kurumi.toml`), package metadata (`package.toml`), and lockfile (`kurumi.lock`)
//! management for Kurumi projects.
//!
//! Security & design invariants:
//! - Pure declarative TOML subset (zero build-script execution, zero network calls).
//! - Validates package names (`[a-z0-9_-]+`), rejects NUL bytes and invalid native ABI versions.
//! - Detects dependency cycles deterministically.
//! - Generates deterministic SHA-256 package source digests in `kurumi.lock`.

use crate::{build::sha256, staging::Staging};
use semver::{Version, VersionReq};

#[derive(Debug, Clone)]
struct Dependency {
    path: PathBuf,
    requirement: Option<VersionReq>,
}

impl Dependency {
    fn check(&self, name: &str, version: &str, parent: &str) -> io::Result<()> {
        if let Some(req) = &self.requirement
            && !Version::parse(version).is_ok_and(|v| req.matches(&v))
        {
            return Err(io::Error::other(format!(
                "dependency conflict: {parent} requires {name} {req}, found {version}"
            )));
        }
        Ok(())
    }
}

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

pub const SUPPORTED_NATIVE_ABI: u32 = 1;

#[derive(Debug, Clone)]
pub struct ProjectManifest {
    pub name: String,
    pub entry: PathBuf,
    dependencies: BTreeMap<String, Dependency>,
}

#[derive(Debug, Clone)]
pub struct PackageMeta {
    pub name: String,
    pub version: String,
    pub native_abi: Option<u32>,
    pub native_lib: Option<String>,
    pub src_dir: PathBuf,
    dependencies: BTreeMap<String, Dependency>,
}

pub fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn parse_quoted_prefix(s: &str) -> Option<(String, usize)> {
    let mut chars = s.char_indices();
    let (first_i, first_c) = chars.next()?;
    if first_i != 0 || first_c != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some((idx, c)) = chars.next() {
        match c {
            '"' => return Some((out, idx + c.len_utf8())),
            '\\' => {
                let (_, esc) = chars.next()?;
                match esc {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000c}'),
                    'u' => {
                        let mut hex = String::with_capacity(4);
                        for _ in 0..4 {
                            hex.push(chars.next()?.1);
                        }
                        let cp = u32::from_str_radix(&hex, 16).ok()?;
                        if cp == 0 {
                            return None;
                        }
                        out.push(char::from_u32(cp)?);
                    }
                    _ => return None,
                }
            }
            '\0' | '\n' | '\r' => return None,
            c if c.is_control() && c != '\t' => return None,
            _ => out.push(c),
        }
    }
    None
}

fn parse_toml_string(raw: &str) -> Option<String> {
    let s = raw.trim();
    let (value, consumed) = parse_quoted_prefix(s)?;
    if consumed != s.len() {
        return None;
    }
    Some(value)
}

fn escape_toml_string(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            c if c.is_control() || c == '\0' => {
                let _ = write!(&mut out, "\\u{:04X}", c as u32);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == b'#' {
            return &line[..i];
        }
    }
    line
}

fn validate_project_entry(entry: &Path) -> io::Result<()> {
    if entry.as_os_str().is_empty() {
        return Err(io::Error::other("package.entry must not be empty"));
    }
    if entry.is_absolute() {
        return Err(io::Error::other(
            "package.entry must be a relative path inside the project",
        ));
    }
    for comp in entry.components() {
        match comp {
            std::path::Component::Normal(_) | std::path::Component::CurDir => {}
            _ => {
                return Err(io::Error::other(
                    "package.entry must not contain '..' or root components",
                ));
            }
        }
    }
    Ok(())
}

fn parse_dependency(raw: &str) -> Option<Dependency> {
    let s = raw.trim();
    let inner = s.strip_prefix('{')?.strip_suffix('}')?.trim();
    let mut rest = inner;
    let mut fields = BTreeMap::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let eq = rest.find('=')?;
        let key = rest[..eq].trim();
        if key.is_empty() {
            return None;
        }
        let after = rest[eq + 1..].trim_start();
        let (value, consumed) = parse_quoted_prefix(after)?;
        if value.is_empty() || fields.insert(key, value).is_some() {
            return None;
        }
        rest = after[consumed..].trim_start();
        if rest.is_empty() {
            break;
        }
        rest = rest.strip_prefix(',')?;
    }
    let requirement = fields
        .remove("version")
        .map(|s| VersionReq::parse(&s))
        .transpose()
        .ok()?;
    let path = PathBuf::from(fields.remove("path")?);
    fields
        .is_empty()
        .then_some(Dependency { path, requirement })
}

fn add_dependency(
    deps: &mut BTreeMap<String, Dependency>,
    name: &str,
    raw: &str,
) -> io::Result<()> {
    if name == "std" {
        return Err(io::Error::other("std is reserved"));
    }
    let dep = parse_dependency(raw).ok_or_else(|| {
        io::Error::other(format!(
            "invalid source or version constraint for dependency '{name}'"
        ))
    })?;
    if deps.insert(name.to_string(), dep).is_some() {
        return Err(io::Error::other(format!("duplicate dependency '{name}'")));
    }
    Ok(())
}

pub fn parse_project_manifest(text: &str) -> io::Result<ProjectManifest> {
    let mut section = "";
    let mut name = String::new();
    let mut entry = PathBuf::from("src/main.krm");
    let mut dependencies = BTreeMap::new();

    for line in text.lines() {
        let line = strip_toml_comment(line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(sec) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = sec.trim();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(io::Error::other(format!("invalid manifest line: {line}")));
        };
        let key = k.trim();
        let val = v.trim();
        match section {
            "package" => match key {
                "name" => {
                    let parsed = parse_toml_string(val)
                        .ok_or_else(|| io::Error::other("invalid package.name in kurumi.toml"))?;
                    if !valid_package_name(&parsed) {
                        return Err(io::Error::other("invalid package name in kurumi.toml"));
                    }
                    name = parsed;
                }
                "version" => {
                    let _ = parse_toml_string(val)
                        .and_then(|v| Version::parse(&v).ok())
                        .ok_or_else(|| io::Error::other("invalid package.version"))?;
                }
                "entry" => {
                    let e = parse_toml_string(val)
                        .ok_or_else(|| io::Error::other("invalid package.entry"))?;
                    let parsed = PathBuf::from(e);
                    validate_project_entry(&parsed)?;
                    entry = parsed;
                }
                _ => {}
            },
            "dependencies" => {
                if !valid_package_name(key) {
                    return Err(io::Error::other(format!(
                        "invalid dependency name '{key}' in kurumi.toml"
                    )));
                }
                add_dependency(&mut dependencies, key, val)?;
            }
            _ => {}
        }
    }
    if name.is_empty() {
        return Err(io::Error::other("missing [package].name in kurumi.toml"));
    }
    Ok(ProjectManifest {
        name,
        entry,
        dependencies,
    })
}

pub fn load_package_meta(dep_dir: &Path) -> io::Result<PackageMeta> {
    let pkg_toml = dep_dir.join("package.toml");
    let info = fs::symlink_metadata(&pkg_toml)?;
    if !info.is_file() || info.len() > 1024 * 1024 {
        return Err(io::Error::other(
            "expected regular package.toml without symlinks, at most 1 MiB",
        ));
    }
    let text = fs::read_to_string(&pkg_toml).map_err(|e| {
        io::Error::other(format!(
            "cannot read package manifest {}: {e}",
            pkg_toml.display()
        ))
    })?;
    let mut section = "";
    let mut name = String::new();
    let mut version = "0.1.0".to_string();
    let mut native_abi = None;
    let mut native_lib = None;
    let mut dependencies = BTreeMap::new();

    for line in text.lines() {
        let line = strip_toml_comment(line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(sec) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = sec.trim();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match section {
            "package" => match key {
                "name" => {
                    if let Some(s) = parse_toml_string(val) {
                        name = s;
                    }
                }
                "version" => {
                    version = parse_toml_string(val)
                        .ok_or_else(|| io::Error::other("invalid [package].version"))?;
                }
                _ => {}
            },
            "native" => match key {
                "abi_version" => {
                    let abi: u32 = val
                        .parse()
                        .map_err(|_| io::Error::other("invalid [native].abi_version"))?;
                    if abi != SUPPORTED_NATIVE_ABI {
                        return Err(io::Error::other(format!(
                            "package '{name}' requires native ABI v{abi}, compiler supports v{SUPPORTED_NATIVE_ABI}"
                        )));
                    }
                    native_abi = Some(abi);
                }
                "library_name" => {
                    native_lib = parse_toml_string(val);
                }
                _ => {}
            },
            "dependencies" => {
                if !valid_package_name(key) {
                    return Err(io::Error::other(format!(
                        "invalid dependency name '{key}' in {}",
                        pkg_toml.display()
                    )));
                }
                add_dependency(&mut dependencies, key, val)?;
            }
            _ => {}
        }
    }
    if !valid_package_name(&name) {
        return Err(io::Error::other(format!(
            "invalid or missing [package].name in {}",
            pkg_toml.display()
        )));
    }
    let src_dir = dep_dir.join("src");
    if !src_dir.is_dir() {
        return Err(io::Error::other(format!(
            "package '{name}' missing src/ directory at {}",
            src_dir.display()
        )));
    }
    Ok(PackageMeta {
        name,
        version,
        native_abi,
        native_lib,
        src_dir,
        dependencies,
    })
}

fn resolve_dep_graph(
    base_dir: &Path,
    deps: &BTreeMap<String, Dependency>,
    stack: &mut Vec<String>,
    resolved: &mut BTreeMap<String, (PathBuf, PackageMeta)>,
) -> io::Result<()> {
    if stack.len() > 64 || resolved.len() > 256 {
        return Err(io::Error::other("dependency graph limit exceeded"));
    }
    for (dep_name, dep) in deps {
        let rel_path = &dep.path;
        if stack.contains(dep_name) {
            return Err(io::Error::other(format!(
                "dependency cycle detected involving '{dep_name}'"
            )));
        }
        let dep_dir = if rel_path.is_absolute() {
            rel_path.clone()
        } else {
            base_dir.join(rel_path)
        };
        let canon = fs::canonicalize(&dep_dir)?;
        if let Some((existing_dir, existing)) = resolved.get(dep_name) {
            dep.check(dep_name, &existing.version, &stack.join(" -> "))?;
            if *existing_dir != canon {
                return Err(io::Error::other(format!(
                    "dependency conflict for '{dep_name}': {} vs {}",
                    existing_dir.display(),
                    canon.display()
                )));
            }
            continue;
        }
        let meta = load_package_meta(&dep_dir)?;
        if meta.name != *dep_name {
            return Err(io::Error::other(format!(
                "dependency '{dep_name}' points to package named '{}'",
                meta.name
            )));
        }
        dep.check(dep_name, &meta.version, &stack.join(" -> "))?;
        let child_deps = meta.dependencies.clone();
        resolved.insert(dep_name.clone(), (canon.clone(), meta));
        stack.push(dep_name.clone());
        resolve_dep_graph(&canon, &child_deps, stack, resolved)?;
        stack.pop();
    }
    Ok(())
}

/// Discovers `kurumi.toml` in `entry_dir` or its immediate parent (for `src/main.krm` layouts).
pub fn discover_dependencies(entry_file: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let abs_entry = if entry_file.is_absolute() {
        entry_file.to_path_buf()
    } else {
        std::env::current_dir()?.join(entry_file)
    };
    let entry_dir = abs_entry.parent().unwrap_or(Path::new("."));
    let candidate = if entry_dir.join("kurumi.toml").is_file() {
        Some(entry_dir.to_path_buf())
    } else if entry_dir
        .parent()
        .is_some_and(|p| p.join("kurumi.toml").is_file())
    {
        entry_dir.parent().map(Path::to_path_buf)
    } else {
        None
    };
    let Some(project_dir) = candidate else {
        return Ok(BTreeMap::new());
    };
    let manifest_text = fs::read_to_string(project_dir.join("kurumi.toml"))?;
    let manifest = parse_project_manifest(&manifest_text)?;

    let mut graph = BTreeMap::new();
    let mut stack = vec![manifest.name.clone()];
    resolve_dep_graph(&project_dir, &manifest.dependencies, &mut stack, &mut graph)?;
    verify_lockfile(&project_dir, &manifest, &graph)?;
    let resolved = graph
        .into_iter()
        .map(|(k, (_, meta))| (k, meta.src_dir))
        .collect();
    Ok(resolved)
}

fn hash_krm_tree(root: &Path, dir: &Path, out: &mut Vec<u8>) -> io::Result<()> {
    let mut entries: Vec<PathBuf> = Vec::new();
    if dir.strip_prefix(root).unwrap().components().count() > 64 {
        return Err(io::Error::other("package source depth exceeded"));
    }
    for entry in fs::read_dir(dir)? {
        entries.push(entry?.path());
    }
    entries.sort();
    for p in entries {
        let meta = fs::symlink_metadata(&p)?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::other(format!(
                "package source tree must not contain symlinks: {}",
                p.display()
            )));
        }
        if meta.is_dir() {
            hash_krm_tree(root, &p, out)?;
        } else if meta.is_file() && p.extension().is_some_and(|e| e == "krm") {
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_str()
                .ok_or_else(|| io::Error::other("package source path must be valid UTF-8"))?;
            out.extend_from_slice(rel.as_bytes());
            out.push(0);
            if meta.len() > 4 * 1024 * 1024 || out.len() > 32 * 1024 * 1024 {
                return Err(io::Error::other("package source size limit exceeded"));
            }
            let source = fs::read(&p)?;
            if source.contains(&0) {
                return Err(io::Error::other("NUL in package source"));
            }
            out.extend_from_slice(&source);
            out.push(0);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LockPackage {
    name: String,
    version: String,
    path: String,
    sha256: String,
    native_abi: Option<u32>,
    native_library: Option<String>,
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn build_lock_packages(
    manifest: &ProjectManifest,
    graph: &BTreeMap<String, (PathBuf, PackageMeta)>,
) -> io::Result<BTreeMap<String, LockPackage>> {
    let mut packages = BTreeMap::new();
    for (dep_name, (canon_dir, meta)) in graph {
        let root_meta = fs::symlink_metadata(&meta.src_dir)?;
        if root_meta.file_type().is_symlink() {
            return Err(io::Error::other(format!(
                "package source directory must not be a symlink: {}",
                meta.src_dir.display()
            )));
        }
        let mut buf = fs::read(canon_dir.join("package.toml"))?;
        buf.push(0);
        hash_krm_tree(&meta.src_dir, &meta.src_dir, &mut buf)?;
        let hex = hex_encode(&sha256(&buf));
        let display_path = manifest
            .dependencies
            .get(dep_name)
            .map(|d| &d.path)
            .unwrap_or(canon_dir)
            .to_str()
            .ok_or_else(|| io::Error::other("package dependency path must be valid UTF-8"))?
            .replace('\\', "/");
        packages.insert(
            dep_name.clone(),
            LockPackage {
                name: meta.name.clone(),
                version: meta.version.clone(),
                path: display_path,
                sha256: hex,
                native_abi: meta.native_abi,
                native_library: meta.native_lib.clone(),
            },
        );
    }
    Ok(packages)
}

fn render_lockfile(packages: &BTreeMap<String, LockPackage>) -> String {
    let mut lock =
        String::from("# Automatically generated by kurumi. Do not edit manually.\nversion = 1\n\n");
    for pkg in packages.values() {
        lock.push_str(&format!(
            "[[package]]\nname = {}\nversion = {}\npath = {}\nsha256 = \"{}\"\n",
            escape_toml_string(&pkg.name),
            escape_toml_string(&pkg.version),
            escape_toml_string(&pkg.path),
            pkg.sha256
        ));
        if let Some(abi) = pkg.native_abi {
            lock.push_str(&format!("native_abi = {abi}\n"));
        }
        if let Some(ref lib) = pkg.native_library {
            lock.push_str(&format!("native_library = {}\n", escape_toml_string(lib)));
        }
        lock.push('\n');
    }
    lock
}

fn parse_lockfile(text: &str) -> io::Result<BTreeMap<String, LockPackage>> {
    let mut packages = BTreeMap::new();
    let mut current: Option<LockPackage> = None;
    let mut seen_version = false;
    let mut finish = |pkg: LockPackage| -> io::Result<()> {
        if !valid_package_name(&pkg.name) {
            return Err(io::Error::other("invalid package name in kurumi.lock"));
        }
        if pkg.version.is_empty() {
            return Err(io::Error::other("missing package version in kurumi.lock"));
        }
        if pkg.path.is_empty() {
            return Err(io::Error::other("missing package path in kurumi.lock"));
        }
        if pkg.sha256.len() != 64
            || !pkg
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(io::Error::other("invalid sha256 in kurumi.lock"));
        }
        if packages.insert(pkg.name.clone(), pkg).is_some() {
            return Err(io::Error::other("duplicate package entry in kurumi.lock"));
        }
        Ok(())
    };
    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[package]]" {
            if let Some(pkg) = current.take() {
                finish(pkg)?;
            }
            current = Some(LockPackage {
                name: String::new(),
                version: String::new(),
                path: String::new(),
                sha256: String::new(),
                native_abi: None,
                native_library: None,
            });
            continue;
        }
        let (key, val) = line
            .split_once('=')
            .ok_or_else(|| io::Error::other(format!("invalid kurumi.lock line: {line}")))?;
        let key = key.trim();
        let val = val.trim();
        if let Some(pkg) = current.as_mut() {
            match key {
                "name" => {
                    pkg.name = parse_toml_string(val)
                        .ok_or_else(|| io::Error::other("invalid package name in kurumi.lock"))?;
                }
                "version" => {
                    pkg.version = parse_toml_string(val).ok_or_else(|| {
                        io::Error::other("invalid package version in kurumi.lock")
                    })?;
                }
                "path" => {
                    pkg.path = parse_toml_string(val)
                        .ok_or_else(|| io::Error::other("invalid package path in kurumi.lock"))?;
                }
                "sha256" => {
                    pkg.sha256 = parse_toml_string(val)
                        .ok_or_else(|| io::Error::other("invalid sha256 in kurumi.lock"))?;
                }
                "native_abi" => {
                    let abi: u32 = val
                        .parse()
                        .map_err(|_| io::Error::other("invalid native_abi in kurumi.lock"))?;
                    pkg.native_abi = Some(abi);
                }
                "native_library" => {
                    pkg.native_library = Some(parse_toml_string(val).ok_or_else(|| {
                        io::Error::other("invalid native_library in kurumi.lock")
                    })?);
                }
                _ => {
                    return Err(io::Error::other(format!(
                        "unknown key '{key}' in kurumi.lock"
                    )));
                }
            }
        } else {
            if key != "version" || seen_version || val != "1" {
                return Err(io::Error::other("unsupported kurumi.lock header"));
            }
            seen_version = true;
        }
    }
    if let Some(pkg) = current.take() {
        finish(pkg)?;
    }
    if !seen_version {
        return Err(io::Error::other("missing lockfile version in kurumi.lock"));
    }
    Ok(packages)
}

fn verify_lockfile(
    project_dir: &Path,
    manifest: &ProjectManifest,
    graph: &BTreeMap<String, (PathBuf, PackageMeta)>,
) -> io::Result<()> {
    let expected = build_lock_packages(manifest, graph)?;
    let lock_path = project_dir.join("kurumi.lock");
    if !lock_path.exists() {
        if expected.is_empty() {
            return Ok(());
        }
        return Err(io::Error::other(
            "missing kurumi.lock for declared dependencies (run 'kurumi add' or restore kurumi.lock)",
        ));
    }
    let text = fs::read_to_string(&lock_path)
        .map_err(|e| io::Error::other(format!("cannot read {}: {e}", lock_path.display())))?;
    let actual =
        parse_lockfile(&text).map_err(|e| io::Error::other(format!("invalid kurumi.lock: {e}")))?;
    if actual == expected {
        return Ok(());
    }
    for (name, exp) in &expected {
        match actual.get(name) {
            None => {
                return Err(io::Error::other(format!(
                    "kurumi.lock is missing package '{name}'; regenerate the lockfile"
                )));
            }
            Some(act) if act != exp => {
                return Err(io::Error::other(format!(
                    "kurumi.lock integrity mismatch for package '{name}'; package source or metadata changed"
                )));
            }
            _ => {}
        }
    }
    if let Some(name) = actual.keys().find(|name| !expected.contains_key(*name)) {
        return Err(io::Error::other(format!(
            "kurumi.lock contains unexpected package '{name}'; regenerate the lockfile"
        )));
    }
    Err(io::Error::other(
        "kurumi.lock does not match resolved dependencies",
    ))
}

fn save(project: &Path, text: &str, edit: bool) -> io::Result<()> {
    let manifest = parse_project_manifest(text)?;
    let mut graph = BTreeMap::new();
    let mut stack = vec![manifest.name.clone()];
    resolve_dep_graph(project, &manifest.dependencies, &mut stack, &mut graph)?;
    let packages = build_lock_packages(&manifest, &graph)?;
    let stage = Staging::new(project)?;
    let lock = project.join("kurumi.lock");
    let file = project.join("kurumi.toml");
    for path in [&lock, &file] {
        if fs::symlink_metadata(path).is_ok_and(|m| !m.is_file()) {
            return Err(io::Error::other(
                "expected regular manifest and lockfile without symlinks",
            ));
        }
    }
    let staged = stage.0.join("lock");
    fs::write(&staged, render_lockfile(&packages))?;
    if edit {
        fs::write(stage.0.join("manifest"), text)?;
        fs::hard_link(&file, stage.0.join("original"))?;
        fs::rename(stage.0.join("manifest"), &file)?;
    }
    if let Err(e) = fs::rename(staged, lock) {
        if edit {
            fs::rename(stage.0.join("original"), file)?;
        }
        return Err(e);
    }
    Ok(())
}

pub fn cmd_update() -> io::Result<u8> {
    let cwd = std::env::current_dir()?;
    save(&cwd, &fs::read_to_string(cwd.join("kurumi.toml"))?, false)?;
    println!("Updated kurumi.lock");
    Ok(0)
}

pub fn cmd_new(target: &Path, library: bool) -> io::Result<u8> {
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("missing project name"))?;
    if !valid_package_name(name)
        || (library
            && (name == "std"
                || name.contains('-')
                || name.starts_with(|c: char| c.is_ascii_digit())))
    {
        return Err(io::Error::other("invalid project or module name"));
    }
    fs::create_dir(target)?;
    if !library {
        return cmd_init(target);
    }
    let dir = target.join("src").join(name);
    fs::create_dir_all(&dir)?;
    fs::write(
        target.join("package.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\n"),
    )?;
    fs::write(
        dir.join("lib.krm"),
        "pub fn answer() -> int {\n    return 42\n}\n",
    )?;
    Ok(0)
}

pub fn cmd_init(target: &Path) -> io::Result<u8> {
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("kurumi-app")
        .to_ascii_lowercase();
    if !valid_package_name(&name) {
        return Err(io::Error::other(format!(
            "invalid project name '{name}' (use lowercase letters, digits, '-' or '_')"
        )));
    }
    fs::create_dir_all(target.join("src"))?;
    let manifest_path = target.join("kurumi.toml");
    if manifest_path.exists() {
        return Err(io::Error::other("kurumi.toml already exists"));
    }
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nentry = \"src/main.krm\"\n\n[dependencies]\n"
    );
    fs::write(&manifest_path, manifest)?;
    let main_krm = target.join("src/main.krm");
    if !main_krm.exists() {
        fs::write(
            &main_krm,
            "fn main() {\n    print(\"Hello from Kurumi!\")\n}\n",
        )?;
    }
    println!(
        "Initialized Kurumi project '{name}' in {}",
        target.display()
    );
    Ok(0)
}

pub fn cmd_add(name: &str, args: Vec<std::ffi::OsString>) -> io::Result<u8> {
    if !valid_package_name(name) {
        return Err(io::Error::other("invalid dependency name"));
    }
    let mut fields = Vec::new();
    let mut pairs = args.chunks_exact(2);
    for pair in &mut pairs {
        let key = match pair[0].to_str() {
            Some("--path") => "path",
            Some("--version") => "version",
            _ => return Err(io::Error::other("unexpected dependency option")),
        };
        let value = pair[1]
            .to_str()
            .ok_or_else(|| io::Error::other("expected UTF-8 dependency value"))?;
        fields.push(format!("{key} = {}", escape_toml_string(value)));
    }
    if !pairs.remainder().is_empty() {
        return Err(io::Error::other("missing dependency option value"));
    }
    let line = format!("{name} = {{ {} }}\n", fields.join(", "));
    let cwd = std::env::current_dir()?;
    let mut text = fs::read_to_string(cwd.join("kurumi.toml"))?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let mut at = 0;
    for header in text.split_inclusive('\n') {
        at += header.len();
        if strip_toml_comment(header)
            .trim()
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .is_some_and(|s| s.trim() == "dependencies")
        {
            break;
        }
        if at == text.len() {
            text.push_str("\n[dependencies]\n");
            at = text.len();
            break;
        }
    }
    text.insert_str(at, &line);
    save(&cwd, &text, true)?;
    println!("Added dependency '{name}' and updated kurumi.lock");
    Ok(0)
}

pub fn cmd_remove(dep_name: &str) -> io::Result<u8> {
    if !valid_package_name(dep_name) {
        return Err(io::Error::other(format!(
            "invalid package name '{dep_name}'"
        )));
    }
    let cwd = std::env::current_dir()?;
    let manifest_path = cwd.join("kurumi.toml");
    if !manifest_path.is_file() {
        return Err(io::Error::other(
            "kurumi.toml not found in current directory",
        ));
    }
    let text = fs::read_to_string(&manifest_path)?;
    let mut manifest = parse_project_manifest(&text)?;
    if manifest.dependencies.remove(dep_name).is_none() {
        return Err(io::Error::other(format!(
            "dependency '{dep_name}' is not declared in kurumi.toml"
        )));
    }
    let mut out = String::new();
    let mut in_deps = false;
    for line in text.lines() {
        let trimmed = strip_toml_comment(line).trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_deps = trimmed[1..trimmed.len() - 1].trim() == "dependencies";
        } else if in_deps
            && let Some((k, _)) = trimmed.split_once('=')
            && k.trim() == dep_name
        {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    save(&cwd, &out, true)?;
    println!("Removed dependency '{dep_name}' and updated kurumi.lock");
    Ok(0)
}

pub fn cmd_tree() -> io::Result<u8> {
    let cwd = std::env::current_dir()?;
    let manifest_path = cwd.join("kurumi.toml");
    if !manifest_path.is_file() {
        return Err(io::Error::other(
            "kurumi.toml not found in current directory",
        ));
    }
    let text = fs::read_to_string(&manifest_path)?;
    let manifest = parse_project_manifest(&text)?;
    let mut graph = BTreeMap::new();
    let mut stack = vec![manifest.name.clone()];
    resolve_dep_graph(&cwd, &manifest.dependencies, &mut stack, &mut graph)?;
    verify_lockfile(&cwd, &manifest, &graph)?;
    println!("{} ({})", manifest.name, manifest.entry.display());
    fn show(
        deps: &BTreeMap<String, Dependency>,
        graph: &BTreeMap<String, (PathBuf, PackageMeta)>,
        seen: &mut std::collections::BTreeSet<String>,
        depth: usize,
    ) {
        for name in deps.keys() {
            let meta = &graph[name].1;
            let abi = meta
                .native_abi
                .map_or_else(String::new, |v| format!(" [native ABI v{v}]"));
            println!(
                "{}├── {} v{}{}",
                "    ".repeat(depth),
                name,
                meta.version,
                abi
            );
            if seen.insert(name.clone()) {
                show(&meta.dependencies, graph, seen, depth + 1);
            }
        }
    }
    show(&manifest.dependencies, &graph, &mut Default::default(), 0);
    Ok(0)
}

pub fn cmd_clean() -> io::Result<u8> {
    let cwd = std::env::current_dir()?;
    let manifest_path = cwd.join("kurumi.toml");
    if !manifest_path.is_file() {
        return Err(io::Error::other(
            "kurumi.toml not found in current directory",
        ));
    }
    let text = fs::read_to_string(&manifest_path)?;
    let manifest = parse_project_manifest(&text)?;
    validate_project_entry(&manifest.entry)?;
    let bin_path = cwd.join(manifest.entry.with_extension(""));
    let root = fs::canonicalize(&cwd)?;
    let mut removed = 0usize;
    if bin_path.is_file() {
        // Refuse to delete through symlinked parents or symlink targets outside the project.
        let resolved = fs::canonicalize(&bin_path)?;
        if !resolved.starts_with(&root) {
            return Err(io::Error::other(
                "refusing to clean build artifact outside the project directory",
            ));
        }
        fs::remove_file(&bin_path)?;
        removed += 1;
    }
    println!("Cleaned {removed} build artifact(s)");
    Ok(0)
}

pub fn discover_test_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, out)?;
            } else if p
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with("_test.krm"))
            {
                out.push(p);
            }
        }
        Ok(())
    }
    if root.is_file() {
        out.push(root.to_path_buf());
    } else {
        let tests_sub = root.join("tests");
        if tests_sub.is_dir() {
            walk(&tests_sub, &mut out)?;
        } else {
            walk(root, &mut out)?;
        }
    }
    Ok(out)
}

use super::*;

pub(super) type Graph = BTreeMap<String, (PathBuf, PackageMeta)>;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Offline,
    Edit,
    Fetch,
    Update,
}

fn relative(root: &Path, dir: &Path) -> String {
    let prefix = root
        .components()
        .zip(dir.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut path = PathBuf::new();
    for _ in root.components().skip(prefix) {
        path.push("..");
    }
    path.extend(dir.components().skip(prefix));
    format!("path+{}", path.display())
}

pub(super) fn digest(root: &Path) -> io::Result<String> {
    let src = root.join("src");
    if !fs::symlink_metadata(&src)?.is_dir() {
        return Err(io::Error::other(
            "package src must be a directory without symlinks",
        ));
    }
    let file = root.join("package.toml");
    let m = fs::symlink_metadata(&file)?;
    if !m.is_file() || m.len() > 1024 * 1024 {
        return Err(io::Error::other("invalid package.toml"));
    }
    let mut buf = fs::read(file)?;
    buf.push(0);
    hash_krm_tree(&src, &src, &mut buf)?;
    Ok(hex_encode(&sha256(&buf)))
}

#[derive(Clone)]
struct Edge {
    name: String,
    dep: Dependency,
    chain: Vec<String>,
    base: PathBuf,
}

struct Resolver<'a> {
    project: &'a Path,
    manifest: &'a ProjectManifest,
    mode: Mode,
    pins: BTreeMap<String, LockPackage>,
    attempts: usize,
}

impl Resolver<'_> {
    fn snapshot(&self, edge: &Edge, label: &str, version: Option<&Version>) -> io::Result<PathBuf> {
        let pin = self.pins.get(&edge.name).filter(|p| p.path == label);
        let cache = snapshot::cache(self.project, self.mode != Mode::Offline)?;
        let locked = pin.filter(|p| version.is_none_or(|v| v.to_string() == p.version));
        if let Some(p) = locked {
            let dir = cache.join(&p.sha256);
            if fs::symlink_metadata(&dir).is_ok() {
                if !fs::symlink_metadata(&dir)?.is_dir()
                    || !fs::symlink_metadata(dir.join("package.toml"))?.is_file()
                    || digest(&dir)? != p.sha256
                {
                    return Err(io::Error::other("package cache integrity mismatch"));
                }
                return Ok(dir);
            }
        }
        if self.mode == Mode::Offline {
            return Err(io::Error::other(
                "missing locked snapshot, run kurumi fetch",
            ));
        }
        let stage = Staging::new(&cache)?;
        let dir = stage.0.join("pkg");
        fs::create_dir(&dir)?;
        match &edge.dep.source {
            Source::Git(remote, rev) => snapshot::git(&dir, self.project, remote, rev)?,
            Source::Registry(root) => {
                snapshot::registry(&dir, &self.project.join(root), &edge.name, version.unwrap())?
            }
            _ => unreachable!(),
        }
        let meta = load_package_meta(&dir)?;
        if meta.name != edge.name
            || Version::parse(&meta.version).is_err()
            || version.is_some_and(|v| v.to_string() != meta.version)
        {
            return Err(io::Error::other(
                "unexpected snapshot package name or version",
            ));
        }
        let hash = digest(&dir)?;
        if locked.is_some_and(|p| p.sha256 != hash) {
            return Err(io::Error::other("locked snapshot checksum mismatch"));
        }
        let dest = cache.join(&hash);
        if fs::symlink_metadata(&dest).is_ok() {
            if !fs::symlink_metadata(&dest)?.is_dir()
                || !fs::symlink_metadata(dest.join("package.toml"))?.is_file()
                || digest(&dest)? != hash
            {
                return Err(io::Error::other("unsafe or corrupt package cache"));
            }
        } else {
            fs::rename(dir, &dest)?;
        }
        Ok(dest)
    }

    fn solve(&mut self, mut todo: Vec<Edge>, mut graph: Graph) -> io::Result<Graph> {
        while let Some(edge) = todo.pop() {
            let Edge {
                ref name,
                ref dep,
                ref chain,
                ref base,
            } = edge;
            if chain.len() > 64 || graph.len() >= 256 || todo.len() > 1024 || self.attempts >= 1024
            {
                return Err(io::Error::other("dependency resolution limit exceeded"));
            }
            if chain.contains(name) {
                return Err(io::Error::other(format!(
                    "dependency cycle: {} -> {name}",
                    chain.join(" -> ")
                )));
            }
            let label = match &dep.source {
                Source::Path(path) => relative(self.project, &base.join(path).canonicalize()?),
                Source::Git(source, rev) => format!("git+{source}#{rev}"),
                Source::Registry(root) => format!("registry+{root}"),
                Source::Inherited => {
                    return Err(io::Error::other(format!(
                        "explicit source required for {name}"
                    )));
                }
            };
            if let Some((_, existing)) = graph.get(name) {
                if existing.origin != label {
                    return Err(io::Error::other(format!(
                        "dependency source conflict for '{name}'"
                    )));
                }
                dep.check(name, &existing.version, &chain.join(" -> "))?;
                continue;
            }
            let pin = self.pins.get(name);
            if self.mode != Mode::Update && pin.is_some_and(|p| p.path != label) {
                return Err(io::Error::other(format!(
                    "locked source changed for '{name}', run kurumi update"
                )));
            }
            if matches!(self.mode, Mode::Offline | Mode::Fetch) && pin.is_none() {
                return Err(io::Error::other(format!(
                    "kurumi.lock missing dependency '{name}'"
                )));
            }
            let versions = if let Source::Registry(root) = &dep.source {
                let req = dep.requirement.as_ref().unwrap();
                if self.mode != Mode::Update
                    && let Some(p) = pin
                {
                    vec![Some(Version::parse(&p.version).map_err(io::Error::other)?)]
                } else {
                    snapshot::versions(&self.project.join(root), name, req)?
                        .into_iter()
                        .map(Some)
                        .collect()
                }
            } else {
                vec![None]
            };
            let mut last = None;
            for version in versions {
                self.attempts += 1;
                if self.attempts > 1024 {
                    return Err(io::Error::other("dependency search limit exceeded"));
                }
                let root = if let Source::Path(path) = &dep.source {
                    base.join(path).canonicalize()?
                } else {
                    self.snapshot(&edge, &label, version.as_ref())?
                };
                let mut meta = load_package_meta(&root)?;
                if meta.name != *name {
                    return Err(io::Error::other(format!(
                        "dependency '{name}' points to package named '{}'",
                        meta.name
                    )));
                }
                dep.check(name, &meta.version, &chain.join(" -> "))?;
                meta.origin = label.clone();
                let mut next = todo.clone();
                let mut ancestry = chain.clone();
                ancestry.push(name.clone());
                for (child, spec) in &meta.dependencies {
                    let source = match (&dep.source, &spec.source) {
                        (Source::Registry(reg), Source::Inherited) => Source::Registry(reg.clone()),
                        (_, Source::Inherited) => self
                            .manifest
                            .dependencies
                            .get(child)
                            .ok_or_else(|| {
                                io::Error::other(format!(
                                    "declare source for '{child}' in kurumi.toml"
                                ))
                            })?
                            .source
                            .clone(),
                        (Source::Path(_), Source::Path(_)) => spec.source.clone(),
                        _ => {
                            return Err(io::Error::other(
                                "untrusted package cannot select external dependency source",
                            ));
                        }
                    };
                    next.push(Edge {
                        name: child.clone(),
                        dep: Dependency {
                            source,
                            requirement: spec.requirement.clone(),
                        },
                        base: if matches!(spec.source, Source::Inherited) {
                            self.project.to_owned()
                        } else {
                            root.clone()
                        },
                        chain: ancestry.clone(),
                    });
                }
                let alternatives = matches!(dep.source, Source::Registry(_))
                    && matches!(self.mode, Mode::Update | Mode::Edit);
                graph.insert(name.clone(), (root, meta));
                if !alternatives {
                    todo = next;
                    break;
                }
                match self.solve(next, graph.clone()) {
                    Ok(result) => return Ok(result),
                    Err(err) => {
                        last = Some(err);
                        graph.remove(name);
                    }
                }
            }
            if !graph.contains_key(name) {
                return Err(last.unwrap_or_else(|| {
                    io::Error::other(format!(
                        "no version of {name} matches {}",
                        dep.requirement.as_ref().unwrap()
                    ))
                }));
            }
        }
        Ok(graph)
    }
}

pub(super) fn resolve(project: &Path, manifest: &ProjectManifest, mode: Mode) -> io::Result<Graph> {
    let project = project.canonicalize()?;
    let lock = project.join("kurumi.lock");
    let pins = match fs::symlink_metadata(&lock) {
        Ok(meta) if meta.is_file() => parse_lockfile(&fs::read_to_string(lock)?)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
        _ => {
            return Err(io::Error::other(
                "expected regular kurumi.lock without symlinks",
            ));
        }
    };
    let todo = manifest
        .dependencies
        .iter()
        .rev()
        .map(|(name, dep)| Edge {
            name: name.clone(),
            dep: dep.clone(),
            chain: vec![manifest.name.clone()],
            base: project.clone(),
        })
        .collect();
    let mut solver = Resolver {
        project: &project,
        manifest,
        mode,
        pins,
        attempts: 0,
    };
    let graph = solver.solve(todo, BTreeMap::new())?;
    if mode == Mode::Edit {
        for (name, (dir, _)) in &graph {
            if let Some(p) = solver.pins.get(name)
                && digest(dir)? != p.sha256
            {
                return Err(io::Error::other(format!(
                    "integrity mismatch for '{name}', review changes and run kurumi update"
                )));
            }
        }
    }
    Ok(graph)
}

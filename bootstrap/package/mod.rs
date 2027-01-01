mod manifest;

use anyhow::{Context, Result, bail, ensure};
use manifest::{FILE as MANIFEST, Manifest, quote};
use semver::{Version, VersionReq};
use std::{
    collections::HashMap,
    env, fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use toml_edit::{DocumentMut, Item, value};

/// A package entry chosen by the user, as a normalized relative path.
fn entry_path(entry: &Path) -> Result<String> {
    let mut parts = vec![];
    for part in entry.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => parts.push(name.to_str().context("non UTF-8 path")?),
            _ => bail!("the entry must be a relative path inside the package"),
        }
    }
    ensure!(
        is_source(entry),
        "expected a .parcel source file as the entry, not '{}'",
        entry.display()
    );
    Ok(parts.join("/"))
}

/// Manifests share the source extension but are not modules.
fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "parcel")
        && path.file_name().is_some_and(|n| n != MANIFEST)
}

fn valid(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.bytes().enumerate().all(|(i, b)| b == b'_'
                || b.is_ascii_alphabetic()
                || (i > 0 && b.is_ascii_digit())),
        "invalid package name '{name}'"
    );
    Ok(())
}
pub fn init(dir: &Path, new: bool, lib: bool, entry: Option<&Path>) -> Result<()> {
    let default = if lib {
        "src/lib.parcel"
    } else {
        "src/main.parcel"
    };
    let entry = entry_path(entry.unwrap_or(Path::new(default)))?;
    if new {
        fs::create_dir(dir)?;
    }
    let root = dir.canonicalize()?;
    let name = root
        .file_name()
        .and_then(|s| s.to_str())
        .context("missing package name")?
        .replace('-', "_");
    valid(&name)?;
    ensure!(
        !root.join(MANIFEST).try_exists()? && !root.join("parcel.lock").try_exists()?,
        "project already exists"
    );
    let parent = Path::new(&entry).parent().unwrap_or(Path::new(""));
    for path in [Path::new("src"), Path::new("tests"), parent] {
        let mut p = root.clone();
        for part in path.components() {
            p.push(part);
            ensure!(!p.is_symlink(), "refusing symlink {}", p.display());
        }
        fs::create_dir_all(p)?;
    }
    if !root.join(&entry).try_exists()? {
        let source = if lib {
            "declare pub answer():int { return 42 }\n"
        } else {
            "@bake(std.io)\ndeclare main() { io.println(\"Hello, Parcel!\") }\n"
        };
        fs::File::create_new(root.join(&entry))?.write_all(source.as_bytes())?;
    }
    let text = format!(
        "package \"{name}\" {{\n    version = \"0.1.0\"\n    edition = \"2026\"\n    entry = {}\n}}\n",
        quote(&entry)?
    );
    fs::File::create_new(root.join(MANIFEST))?.write_all(text.as_bytes())?;
    if !root.join(".gitignore").try_exists()? {
        fs::File::create_new(root.join(".gitignore"))?.write_all(b"/target/\n")?;
    }
    Project::open(&root, None)?;
    Ok(())
}
pub fn root() -> Result<PathBuf> {
    find(&env::current_dir()?).context("no package.parcel found in this directory or its parents")
}
pub fn find(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|p| p.join(MANIFEST).is_file())
        .map(Path::to_owned)
}
fn read(root: &Path) -> Result<Manifest> {
    let file = root.join(MANIFEST);
    let text = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    manifest::parse(text).with_context(|| format!("parsing {}", file.display()))
}
fn write(path: &Path, text: String) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(text.as_bytes())?;
    file.persist(path)?;
    Ok(())
}
pub enum Edit {
    Add(String, Option<PathBuf>, Option<String>),
    Remove(String),
}
impl Edit {
    fn apply(self, manifest: &Manifest, root: &Path) -> Result<Manifest> {
        let text = match self {
            Self::Remove(name) => manifest
                .remove(&name)
                .with_context(|| format!("unknown dependency '{name}'"))?,
            Self::Add(name, path, version) => {
                valid(&name)?;
                ensure!(
                    manifest.doc["dependencies"].get(&name).is_none(),
                    "dependency already exists"
                );
                let spec = if let Some(path) = path {
                    let path = env::current_dir()?.join(path);
                    let path = path.strip_prefix(root).unwrap_or(&path);
                    let path = quote(path.to_str().context("non UTF-8 path")?)?;
                    match version {
                        Some(v) => format!("{{ path = {path}, version = {} }}", quote(&v)?),
                        None => format!("{{ path = {path} }}"),
                    }
                } else {
                    quote(version.as_deref().unwrap_or("*"))?
                };
                manifest.add(&name, &spec)
            }
        };
        manifest::parse(text)
    }
}
pub type Packages = HashMap<PathBuf, HashMap<String, PathBuf>>;
pub struct Project {
    pub entry: PathBuf,
    pub name: String,
    pub packages: Packages,
    pub debug: [bool; 2],
    pub dev: bool,
    pub release: bool,
}
struct Resolver {
    packages: Packages,
    active: Vec<PathBuf>,
    previous: DocumentMut,
    lock: DocumentMut,
}
fn field<'a>(item: &'a Item, key: &str) -> Result<&'a str> {
    item.get(key)
        .and_then(Item::as_str)
        .with_context(|| format!("expected string for {key}"))
}
impl Resolver {
    fn registry(&self, name: &str, req: &VersionReq, key: &str) -> Result<(PathBuf, Version)> {
        let base = PathBuf::from(
            env::var_os("PARCEL_REGISTRY").context("set PARCEL_REGISTRY or supply --path")?,
        )
        .join(name);
        let selected = if let Some(pin) = self
            .previous
            .get(key)
            .and_then(Item::as_str)
            .map(Version::parse)
            .transpose()?
            .filter(|v| req.matches(v))
        {
            pin
        } else {
            let mut choices = vec![];
            for entry in fs::read_dir(&base)
                .with_context(|| format!("reading registry {}", base.display()))?
            {
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && let Ok(v) = Version::parse(&entry.file_name().to_string_lossy())
                    && req.matches(&v)
                {
                    choices.push(v);
                }
            }
            choices
                .into_iter()
                .max()
                .with_context(|| format!("no version of {name} matches {req}"))?
        };
        Ok((base.join(selected.to_string()), selected))
    }
    fn visit(
        &mut self,
        root: &Path,
        doc: &DocumentMut,
        key: &str,
    ) -> Result<(String, Version, PathBuf)> {
        ensure!(
            self.active.len() < 128 && !self.active.iter().any(|p| p == root),
            "package cycle or nesting limit at {}",
            root.display()
        );
        let package = doc.get("package").context("missing [package]")?;
        let name = field(package, "name")?.to_owned();
        valid(&name)?;
        let version = Version::parse(field(package, "version")?)?;
        if package.get("edition").is_some() {
            ensure!(field(package, "edition")? == "2026", "unsupported edition");
        }
        let entry = root.join(field(package, "entry")?);
        let entry = entry
            .canonicalize()
            .with_context(|| format!("missing entry {}", entry.display()))?;
        ensure!(
            entry.starts_with(root) && entry.is_file() && is_source(&entry),
            "expected a .parcel entry within the package"
        );
        self.lock[key] = value(version.to_string());
        if self.packages.contains_key(root) {
            return Ok((name, version, entry));
        }
        self.active.push(root.to_owned());
        let mut deps = HashMap::new();
        if let Some(items) = doc.get("dependencies") {
            for (dep, spec) in items
                .as_table_like()
                .context("expected [dependencies]")?
                .iter()
            {
                valid(dep)?;
                let child = format!("{key}.{dep}");
                let constraint = if let Some(v) = spec.as_str() {
                    v
                } else if spec.get("version").is_some() {
                    field(spec, "version")?
                } else if spec.get("path").is_some() {
                    "*"
                } else {
                    bail!("invalid dependency {dep}")
                };
                let req = VersionReq::parse(constraint)?;
                let (dir, pin) = if spec.get("path").is_some() {
                    (root.join(field(spec, "path")?), None)
                } else {
                    let (path, v) = self.registry(dep, &req, &child)?;
                    (path, Some(v))
                };
                let dir = dir
                    .canonicalize()
                    .with_context(|| format!("missing dependency {dep} at {}", dir.display()))?;
                let (actual, v, file) = self.visit(&dir, &read(&dir)?.doc, &child)?;
                ensure!(
                    actual == dep && req.matches(&v) && pin.is_none_or(|p| p == v),
                    "expected {dep} {req}, found {actual} {v}"
                );
                deps.insert(dep.to_owned(), file);
            }
        }
        self.active.pop();
        self.packages.insert(root.to_owned(), deps);
        Ok((name, version, entry))
    }
}
impl Project {
    pub fn open(root: &Path, edit: Option<Edit>) -> Result<Self> {
        Self::resolve(root, edit, true)
    }
    pub fn inspect(root: &Path) -> Result<Self> {
        Self::resolve(root, None, false)
    }
    fn resolve(root: &Path, edit: Option<Edit>, save: bool) -> Result<Self> {
        let mut manifest = read(root)?;
        let changed = edit.is_some();
        if let Some(edit) = edit {
            manifest = edit.apply(&manifest, root)?;
        }
        let doc = &manifest.doc;
        let lock = root.join("parcel.lock");
        let previous = if lock.try_exists()? {
            fs::read_to_string(&lock)?.parse()?
        } else {
            DocumentMut::new()
        };
        let mut resolver = Resolver {
            previous,
            lock: DocumentMut::new(),
            active: vec![],
            packages: HashMap::new(),
        };
        // Match canonical entries and dependency keys, including Windows verbatim prefixes.
        let (name, _, entry) = resolver.visit(&root.canonicalize()?, doc, "root")?;
        let debug = |name: &str, default| -> Result<bool> {
            match doc
                .get("profile")
                .and_then(|t| t.get(name))
                .and_then(|p| p.get("debug"))
            {
                Some(value) => value
                    .as_bool()
                    .context(format!("invalid debug flag in profile.{name}")),
                None => Ok(default),
            }
        };
        let debug = [debug("dev", true)?, debug("release", false)?];
        let dev = profile(doc, "dev", false)?;
        let release = profile(doc, "release", true)?;
        if changed {
            write(&root.join(MANIFEST), manifest.text)?;
        }
        if save {
            write(&lock, resolver.lock.to_string())?;
        }
        Ok(Self {
            name,
            entry,
            packages: resolver.packages,
            debug,
            dev,
            release,
        })
    }
}
pub fn suites(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.try_exists()? || dir.is_symlink() {
        return Ok(());
    }
    for child in fs::read_dir(dir)? {
        let child = child?;
        let kind = child.file_type()?;
        if kind.is_dir() {
            suites(&child.path(), files)?;
        } else if kind.is_file() && is_source(&child.path()) {
            files.push(child.path());
        }
    }
    Ok(())
}
fn profile(doc: &DocumentMut, name: &str, default: bool) -> Result<bool> {
    let Some(level) = doc
        .get("profile")
        .and_then(|p| p.get(name))
        .and_then(|p| p.get("optimization"))
    else {
        return Ok(default);
    };
    match level.as_integer() {
        Some(0) => Ok(false),
        Some(1..=3) => Ok(true),
        _ => bail!("invalid optimization level in profile.{name}"),
    }
}
pub fn output(root: &Path, name: &str, release: bool, create: bool) -> Result<PathBuf> {
    valid(name)?;
    let mut dir = root.to_owned();
    for part in ["target", if release { "release" } else { "dev" }] {
        dir.push(part);
        ensure!(!dir.is_symlink(), "refusing symlink {}", dir.display());
        if create {
            fs::create_dir_all(&dir)?;
        }
    }
    let file = dir.join(name).with_extension(env::consts::EXE_EXTENSION);
    ensure!(!file.is_symlink(), "refusing symlink {}", file.display());
    Ok(file)
}
pub fn clean(root: &Path) -> Result<()> {
    let doc = read(root)?.doc;
    let name = field(doc.get("package").context("missing package")?, "name")?;
    for release in [false, true] {
        let file = output(root, name, release, false)?;
        let cache = file.parent().unwrap().join(".parcel-cache");
        if cache.is_dir() && !cache.is_symlink() {
            fs::remove_dir_all(cache)?;
        }
        if file.is_file() {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

#[test]
fn resolve_checks_entry_against_canonical_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("app");
    init(&root, true, false, None).unwrap();
    let alias = root.join("src").join("..");
    let project = Project::inspect(&alias).unwrap();
    assert!(project.packages.contains_key(&root.canonicalize().unwrap()));

    fs::write(temp.path().join("outside.parcel"), "").unwrap();
    let manifest = root.join(MANIFEST);
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        manifest,
        text.replace("src/main.parcel", "../outside.parcel"),
    )
    .unwrap();
    assert!(Project::inspect(&alias).is_err());
}

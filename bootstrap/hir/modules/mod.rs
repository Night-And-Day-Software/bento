//! Resolve imports relative to their declaring file. Source offsets are unique
//! across the graph so even errors from MIR can be mapped back to one file.
pub(super) mod compile;
mod names;
use super::*;
use crate::parser::{Import, Module};
use names::{Exports, Namespace};
use std::{
    fs,
    path::{Path, PathBuf},
};
use syntax::Program;

pub struct File {
    pub path: PathBuf,
    pub text: String,
    offset: usize,
    origin: Span,
}

#[derive(Default)]
pub struct Sources {
    files: Vec<File>,
    pub packages: HashMap<PathBuf, HashMap<String, PathBuf>>,
    pub has_exports: bool,
    pub has_tests: bool,
    pub imported: Vec<Name>,
    pub builtins: Vec<(String, String)>,
}
impl Sources {
    pub fn locate(&self, s: Span) -> (&File, Span) {
        let index = self
            .files
            .partition_point(|f| f.offset <= s.start)
            .saturating_sub(1);
        let f = &self.files[index];
        (f, (s.start - f.offset..s.end - f.offset).into())
    }
    pub fn entry_span(&self, mut s: Span) -> Span {
        loop {
            let (file, local) = self.locate(s);
            if file.offset == 0 {
                return local;
            }
            s = file.origin;
        }
    }
    pub fn diagnostic(&self, mut message: String) -> String {
        if message.contains('#') {
            for (index, file) in self.files.iter().enumerate() {
                let prefix = if index == 0 {
                    String::new()
                } else {
                    format!(
                        "{}.",
                        file.path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .trim_matches(['<', '>'])
                    )
                };
                message = message.replace(&format!("#{index}#"), &prefix);
            }
        }
        message.replace("#slice#", "std.slice.")
    }
    pub fn files(&self) -> &[File] {
        &self.files
    }
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.files.iter().map(|f| f.path.as_path())
    }
    pub fn load(&mut self, path: &Path, text: String) -> Result<Program> {
        self.load_entry(path, text, false)
    }
    pub fn load_with_tests(&mut self, path: &Path, text: String) -> Result<Program> {
        self.load_entry(path, text, true)
    }
    fn load_entry(&mut self, path: &Path, text: String, include_tests: bool) -> Result<Program> {
        self.files.clear();
        self.imported.clear();
        self.builtins.clear();
        self.has_exports = false;
        let mut loader = Loader {
            include_tests,
            sources: self,
            active: vec![],
            loaded: HashMap::new(),
            program: Program {
                records: vec![],
                traits: vec![],
                io: false,
                functions: vec![],
            },
        };
        let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        loader.visit(path, Some(text), (0..0).into())?;
        Ok(loader.program)
    }
}

struct Loader<'a> {
    include_tests: bool,
    sources: &'a mut Sources,
    active: Vec<PathBuf>,
    loaded: HashMap<PathBuf, Exports>,
    program: Program,
}

fn standard(name: &str) -> Option<&'static str> {
    Some(match name {
        "std.json" => include_str!("../../../std/json.parcel"),
        "std.collections" => include_str!("../../../std/collections.parcel"),
        "std.time" => include_str!("../../../std/time.parcel"),
        "std.cli" => concat!(
            include_str!("../../../std/cli.parcel"),
            "\n",
            include_str!("../../../std/valid_text.parcel")
        ),
        "std.process" => include_str!("../../../std/process.parcel"),
        "std.bytes" => concat!(
            include_str!("../../../std/bytes.parcel"),
            "\n",
            include_str!("../../../std/byte_copy.parcel"),
            "\n",
            include_str!("../../../std/valid_text.parcel")
        ),
        "std.net" => concat!(
            include_str!("../../../std/net.parcel"),
            "\n",
            include_str!("../../../std/byte_copy.parcel"),
            "\n",
            include_str!("../../../std/valid_text.parcel")
        ),
        "std.env" => concat!(
            include_str!("../../../std/env.parcel"),
            "\n",
            include_str!("../../../std/valid_text.parcel")
        ),
        "std.fs" => concat!(
            include_str!("../../../std/fs.parcel"),
            "\n",
            include_str!("../../../std/byte_copy.parcel"),
            "\n",
            include_str!("../../../std/valid_text.parcel")
        ),
        "std.path" => include_str!("../../../std/path.parcel"),
        "std.math" => include_str!("../../../std/math.parcel"),
        "std.string" => include_str!("../../../std/string.parcel"),
        "std.test" => include_str!("../../../std/test.parcel"),
        "std.slice" => include_str!("../../../std/slice.parcel"),
        "std.option" => include_str!("../../../std/option.parcel"),
        "std.result" => include_str!("../../../std/result.parcel"),
        _ => return None,
    })
}

fn is_manifest(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == "package.parcel")
}

impl Loader<'_> {
    fn visit(&mut self, path: PathBuf, text: Option<String>, origin: Span) -> Result<Exports> {
        if let Some(exports) = self.loaded.get(&path) {
            return Ok(exports.clone());
        }
        if let Some(i) = self.active.iter().position(|p| p == &path) {
            let chain = self.active[i..]
                .iter()
                .chain([&path])
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>();
            return Err((origin, format!("import cycle: {}", chain.join(" -> "))));
        }
        if self.active.len() >= 128 {
            return Err((origin, "import nesting limit exceeded".into()));
        }
        let text = match text {
            Some(t) => t,
            None => fs::read_to_string(&path).map_err(|e| {
                (
                    origin,
                    format!("cannot read module '{}': {e}", path.display()),
                )
            })?,
        };
        let files = &mut self.sources.files;
        let id = files.len();
        let offset = files.last().map_or(0, |f| f.offset + f.text.len() + 1);
        files.push(File {
            path: path.clone(),
            text,
            offset,
            origin,
        });
        let Module {
            tests,
            imports,
            exports,
            mut program,
        } = crate::parser::parse_module(&files[id].text, offset, id == 0 && self.include_tests)?;
        if id == 0 {
            self.sources.has_exports = !exports.is_empty();
            self.sources.has_tests = !tests.is_empty();
        }
        let include_tests = id == 0 && self.include_tests && !tests.is_empty();
        if id == 0
            && !include_tests
            && (imports.is_empty()
                || matches!(&imports[..],[i] if !i.literal && i.path=="std.io" && i.alias.is_none() && i.members.is_empty()))
        {
            self.program = program;
            return Ok(Exports::default());
        }
        self.active.push(path.clone());
        let mut scope = Namespace::new(id, &program, &exports, path == Path::new("<std.slice>"))?;
        if id != 0 && path == Path::new("<std.collections>") {
            scope.collection_intrinsics();
        } else if path == Path::new("<std.string>") {
            scope.string_intrinsics();
        } else if id != 0
            && matches!(
                path.to_str(),
                Some(
                    "<std.bytes>"
                        | "<std.net>"
                        | "<std.fs>"
                        | "<std.path>"
                        | "<std.env>"
                        | "<std.cli>"
                        | "<std.process>"
                )
            )
        {
            scope.native_string_intrinsics();
        }
        for import in imports {
            let (name, members) = self.import(&path, &import)?;
            scope.import(name, members, &import)?;
        }
        if id == 0 {
            self.sources.imported = scope.imported(&self.program);
            self.sources.builtins = scope.builtins();
        }
        let exports = scope.resolve(&mut program)?;
        if include_tests {
            // Resolve test bodies in the entry scope, after ordinary declarations.
            let assertions = self.visit(
                "<std.test>".into(),
                Some(include_str!("../../../std/test.parcel").into()),
                tests[0].span,
            )?;
            scope.test_assertions(assertions)?;
            let source = &self.sources.files[0].text;
            let mut line = 1;
            let mut previous = 0;
            for test in tests {
                line += source[previous..test.span.start].matches('\n').count();
                previous = test.span.start;
                let mut f = syntax::Function {
                    foreign: None,
                    hybrid_conditions: vec![],
                    test: Some(test.label.unwrap_or_else(|| format!("line {line}"))),
                    name: (format!("$test{}", test.span.start), test.span),
                    public: false,
                    owner: None,
                    never: false,
                    generics: vec![],
                    lifetimes: vec![],
                    bounds: vec![],
                    params: vec![],
                    result: None,
                    body: test.body,
                };
                scope.function(&mut f)?;
                program.functions.push(f);
            }
        }
        self.active.pop();
        let sockets = path == Path::new("<std.net>");
        self.loaded.insert(path, exports.clone());
        let base = self.program.functions.len();
        for mut r in program.records {
            if r.name.1.start == r.name.1.end
                && self
                    .program
                    .records
                    .iter()
                    .any(|old| old.name.0 == r.name.0)
            {
                continue;
            }
            if sockets && r.destructor.is_some() {
                r.move_only = true;
            }
            r.destructor = r.destructor.map(|i| i + base);
            self.program.records.push(r);
        }
        for f in program.functions {
            if f.name.1.start != f.name.1.end
                || !self
                    .program
                    .functions
                    .iter()
                    .any(|old| old.name.0 == f.name.0)
            {
                self.program.functions.push(f);
            }
        }
        self.program.traits.extend(program.traits);
        self.program.io |= program.io;
        Ok(exports)
    }

    fn import(&mut self, from: &Path, i: &Import) -> Result<(String, Exports)> {
        let s = i.span;
        if !i.literal && i.path.starts_with("std.") {
            let name = i.path.rsplit('.').next().unwrap().to_owned();
            if i.path == "std.compile" {
                return Ok((name, Exports::intrinsics(&["prevent", "assert"])));
            }
            if i.path == "std.fmt" {
                return Ok((name, Exports::intrinsics(&["format", "to_string"])));
            }
            if i.path == "std.io" {
                return Ok((name, Exports::intrinsics(&["println"])));
            }
            let src = standard(&i.path)
                .ok_or_else(|| (s, format!("unknown standard module '{}'", i.path)))?;
            return Ok((
                name,
                self.visit(format!("<{}>", i.path).into(), Some(src.into()), s)?,
            ));
        }
        if !i.literal
            && let Some(name) = i.path.strip_prefix("pkg.")
        {
            let entry = from
                .ancestors()
                .find_map(|dir| self.sources.packages.get(dir))
                .and_then(|deps| deps.get(name))
                .cloned()
                .ok_or_else(|| (s, format!("undeclared package '{name}'")))?;
            return Ok((name.to_owned(), self.visit(entry, None, s)?));
        }
        if i.path.is_empty() {
            return Err((s, "empty import path".into()));
        }
        let dir = from.parent().unwrap_or(Path::new("."));
        let dotted = i.path.strip_prefix("local.").unwrap_or(&i.path);
        let raw = if i.literal {
            dir.join(&i.path)
        } else if let Some(stem) = dotted.strip_suffix(".parcel")
            && dir
                .join(stem.replace('.', "/"))
                .with_extension("parcel")
                .is_file()
        {
            dir.join(stem.replace('.', "/")).with_extension("parcel")
        } else {
            dir.join(dotted.replace('.', "/"))
        };
        if !i.literal && i.path == "math" && !raw.exists() && !raw.with_extension("parcel").exists()
        {
            return Ok((
                "math".into(),
                self.visit(
                    "<std.math>".into(),
                    Some(include_str!("../../../std/math.parcel").into()),
                    s,
                )?,
            ));
        }
        let path = if raw.extension().is_none() && (!i.literal || !raw.exists()) {
            let file = raw.with_extension("parcel");
            if raw.is_dir() && file.is_file() {
                return Err((
                    s,
                    format!(
                        "ambiguous module '{}': both a file and folder exist",
                        i.path
                    ),
                ));
            }
            if raw.is_dir() { raw } else { file }
        } else {
            raw
        };
        let fail = |e: std::io::Error| {
            (
                s,
                format!("cannot import '{}' ({}): {e}", i.path, path.display()),
            )
        };
        let real = path.canonicalize().map_err(fail)?;
        let folder = real.is_dir();
        let name = if folder {
            path.file_name().or_else(|| real.file_name())
        } else {
            path.file_stem()
        }
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_owned();
        if !folder {
            if !real.is_file() || path.extension().is_none_or(|ext| ext != "parcel") {
                return Err((s, "expected a Parcel .parcel file or folder".into()));
            }
            if is_manifest(&real) {
                return Err((s, "package.parcel is a manifest, not a module".into()));
            }
            return Ok((name, self.visit(real, None, s)?));
        }
        let mut children = vec![];
        for entry in fs::read_dir(&real).map_err(fail)? {
            let file = entry.map_err(fail)?.path();
            if file.extension().is_some_and(|e| e == "parcel")
                && !is_manifest(&file)
                && file.is_file()
            {
                children.push(file);
            }
        }
        children.sort();
        let mut members = Exports::default();
        let mut count = 0;
        for file in children {
            let child = file.canonicalize().map_err(fail)?;
            if child == from {
                continue;
            }
            let stem = file.file_stem().unwrap().to_string_lossy();
            members.child(&stem, self.visit(child, None, s)?);
            count += 1;
        }
        if count == 0 {
            return Err((s, format!("no Parcel files in folder '{}'", i.path)));
        }
        Ok((name, members))
    }
}

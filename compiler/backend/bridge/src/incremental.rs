//! A build tracks the exact inputs seen by the Parcel module loader.
//! Cache failures are misses. Only a successfully linked binary gets a stamp.
use crate::cache::{Cache, publish};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub struct Build {
    pub functions: Cache,
    hash: blake3::Hasher,
    probes: Vec<u8>,
    observations: blake3::Hasher,
    output: PathBuf,
    stamp: PathBuf,
    verbose: bool,
}

fn field(hash: &mut blake3::Hasher, data: &[u8]) {
    hash.update(&(data.len() as u64).to_le_bytes()).update(data);
}

#[cfg(target_os = "linux")]
fn bridge() -> Option<PathBuf> {
    // SAFETY: dladdr initializes info on success. The bridge remains loaded
    // while this function copies its NUL-terminated path.
    unsafe {
        let mut info = std::mem::zeroed();
        if libc::dladdr(crate::kc_new as *const () as *const libc::c_void, &mut info) == 0
            || info.dli_fname.is_null()
        {
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr(info.dli_fname)
                .to_str()
                .ok()?
                .into(),
        )
    }
}

#[cfg(not(target_os = "linux"))]
fn bridge() -> Option<PathBuf> {
    None
}

impl Build {
    pub fn new(output: PathBuf, optimize: i32, verbose: bool) -> Option<Self> {
        let root = output.parent()?.join(".parcel-cache");
        if root.is_symlink() || output.is_symlink() {
            return None;
        }
        let mut hash = blake3::Hasher::new();
        for file in [env::current_exe().ok()?, bridge()?] {
            hash.update(blake3::hash(&fs::read(file).ok()?).as_bytes());
        }
        let dir = root.join(hash.finalize().to_hex().as_str());
        if dir.is_symlink() {
            return None;
        }
        field(
            &mut hash,
            env::current_dir().ok()?.as_os_str().as_encoded_bytes(),
        );
        let isa = crate::target(optimize).ok()?;
        field(
            &mut hash,
            format!(
                "{} {} {}",
                isa.triple(),
                isa.isa_flags()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
                optimize
            )
            .as_bytes(),
        );
        for key in [
            "PARCEL_CC",
            "PATH",
            "LIBRARY_PATH",
            "NIX_LDFLAGS",
            "NIX_CFLAGS_COMPILE",
            "CPATH",
            "C_INCLUDE_PATH",
            "PARCEL_STDLIB",
        ] {
            field(&mut hash, format!("{:?}", env::var_os(key)).as_bytes());
        }
        for (key, default) in [
            ("PARCEL_RUNTIME", "std/runtime/host.c"),
            ("PARCEL_NET_RUNTIME", "std/runtime/net.c"),
        ] {
            let path = env::var_os(key).unwrap_or_else(|| default.into());
            field(&mut hash, path.as_encoded_bytes());
            if key == "PARCEL_RUNTIME" && Path::new(&path).extension().is_some_and(|ext| ext == "c")
            {
                let heap = Path::new(&path).with_file_name("heap.c");
                hash.update(blake3::hash(&fs::read(heap).ok()?).as_bytes());
            }
            let content = fs::read(path).ok()?;
            hash.update(blake3::hash(&content).as_bytes());
        }
        let runtime = env::var_os("PARCEL_RUNTIME").unwrap_or_else(|| "std/runtime/host.c".into());
        let entry = std::path::Path::new(&runtime).with_file_name("start.S");
        hash.update(blake3::hash(&fs::read(entry).ok()?).as_bytes());
        let name = blake3::hash(output.file_name()?.as_encoded_bytes());
        Some(Self {
            functions: Cache::new(dir),
            hash,
            probes: Vec::new(),
            observations: blake3::Hasher::new(),
            output,
            stamp: root.join(format!("{name}.stamp")),
            verbose,
        })
    }

    pub fn input(&mut self, bytes: &[u8]) {
        field(&mut self.hash, bytes);
    }

    pub fn watch(&mut self, key: &str, value: &[u8]) {
        self.probes.extend_from_slice(key.as_bytes());
        self.probes.push(0);
        field(&mut self.observations, value);
    }

    // Bind the probe list and its expected digest to the build configuration
    // and executable. Reject damaged stamps before following any paths.
    fn signature(&self, binary: &Path, manifest: &[u8]) -> Option<blake3::Hash> {
        if !binary.is_file() || binary.is_symlink() {
            return None;
        }
        let mut hash = self.hash.clone();
        field(&mut hash, manifest);
        hash.update(blake3::hash(&fs::read(binary).ok()?).as_bytes());
        Some(hash.finalize())
    }

    fn validate(&self) -> Option<bool> {
        let stamp = fs::read(&self.stamp).ok()?;
        let (signature, manifest) = stamp.split_at_checked(32)?;
        if self.signature(&self.output, manifest)?.as_bytes() != signature {
            return None;
        }
        let (expected, probes) = manifest.split_at_checked(32)?;
        let mut observed = blake3::Hasher::new();
        for key in std::str::from_utf8(probes).ok()?.split_terminator('\0') {
            field(&mut observed, &observe(key)?);
        }
        Some(observed.finalize().as_bytes() == expected)
    }

    pub fn fresh(&self) -> bool {
        let hit = self.validate() == Some(true);
        if hit && self.verbose {
            eprintln!("fresh {}", self.output.display());
        }
        hit
    }

    pub fn save(&self, binary: &Path) {
        let mut stamp = vec![0; 32];
        stamp.extend_from_slice(self.observations.finalize().as_bytes());
        stamp.extend_from_slice(&self.probes);
        if let Some(sig) = self.signature(binary, &stamp[32..]) {
            stamp[..32].copy_from_slice(sig.as_bytes());
            let _ = publish(&self.stamp, &stamp);
        }
        if self.verbose {
            eprintln!(
                "compiled {}, reused {}",
                self.functions.compiled, self.functions.reused
            );
        }
    }
}

// Mirror semantic/modules.parcel and std.fs. A slash cannot occur in a leaf,
// so the sorted directory snapshot remains unambiguous even for newlines.
fn observe(key: &str) -> Option<Vec<u8>> {
    let (op, name) = key.split_at_checked(1)?;
    let path = Path::new(name);
    match op {
        "F" if path.is_file() => fs::read(path).ok(),
        "C" => Some(path.canonicalize().ok()?.to_str()?.as_bytes().to_vec()),
        "K" => Some(vec![match fs::metadata(path) {
            Ok(m) if m.is_file() => b'1',
            Ok(m) if m.is_dir() => b'2',
            Ok(_) => b'0',
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => b'0',
            Err(_) => return None,
        }]),
        "D" => {
            let mut names = Vec::new();
            for entry in path.read_dir().ok()? {
                let leaf = entry.ok()?.file_name().into_string().ok()?;
                if leaf.ends_with(".parcel") && leaf != ".parcel" && leaf != "package.parcel" {
                    names.push(leaf);
                }
            }
            names.sort_unstable();
            Some(format!("/{}", names.join("/")).into_bytes())
        }
        _ => None,
    }
}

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
            let content = fs::read(path).ok()?;
            hash.update(blake3::hash(&content).as_bytes());
        }
        let name = blake3::hash(output.file_name()?.as_encoded_bytes());
        Some(Self {
            functions: Cache::new(dir),
            hash,
            output,
            stamp: root.join(format!("{name}.stamp")),
            verbose,
        })
    }

    pub fn input(&mut self, bytes: &[u8]) {
        field(&mut self.hash, bytes);
    }

    fn signature(&self, binary: &Path) -> Option<String> {
        if !binary.is_file() || binary.is_symlink() {
            return None;
        }
        Some(format!(
            "{} {}",
            self.hash.finalize(),
            blake3::hash(&fs::read(binary).ok()?)
        ))
    }

    pub fn fresh(&self) -> bool {
        let hit = fs::read_to_string(&self.stamp)
            .is_ok_and(|old| self.signature(&self.output).is_some_and(|new| old == new));
        if hit && self.verbose {
            eprintln!("fresh {}", self.output.display());
        }
        hit
    }

    pub fn save(&self, binary: &Path) {
        if let Some(sig) = self.signature(binary) {
            let _ = publish(&self.stamp, sig.as_bytes());
        }
        if self.verbose {
            eprintln!(
                "compiled {}, reused {}",
                self.functions.compiled, self.functions.reused
            );
        }
    }
}

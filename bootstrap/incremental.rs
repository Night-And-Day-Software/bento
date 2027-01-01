use parcel::{
    codegen::cache::{Cache, publish},
    driver::Sources,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Build {
    pub cache: Cache,
    stamp: PathBuf,
    key: blake3::Hash,
}
impl Build {
    pub fn new(output: &Path, sources: &Sources, optimize: bool, debug: bool) -> Option<Self> {
        let root = output.parent()?.join(".parcel-cache");
        if root.is_symlink() || output.is_symlink() {
            return None;
        }
        let compiler = blake3::hash(&fs::read(std::env::current_exe().ok()?).ok()?);
        let mut hash = blake3::Hasher::new();
        hash.update(
            parcel::codegen::target_fingerprint(optimize)
                .ok()?
                .as_bytes(),
        );
        hash.update(compiler.as_bytes())
            .update(&[optimize as u8, debug as u8]);
        for file in sources.files() {
            for bytes in [
                file.path.as_os_str().as_encoded_bytes(),
                file.text.as_bytes(),
            ] {
                hash.update(&(bytes.len() as u64).to_le_bytes())
                    .update(bytes);
            }
        }
        for name in [
            "CC",
            "PATH",
            "LIBRARY_PATH",
            "NIX_LDFLAGS",
            "NIX_CFLAGS_COMPILE",
        ] {
            hash.update(format!("{:?}", std::env::var_os(name)).as_bytes());
        }
        let name = blake3::hash(output.file_name()?.as_encoded_bytes());
        let dir = root.join(compiler.to_hex().as_str());
        if dir.is_symlink() {
            return None;
        }
        Some(Self {
            cache: Cache::new(dir),
            stamp: root.join(format!("{name}.stamp")),
            key: hash.finalize(),
        })
    }
    fn signature(&self, output: &Path) -> Option<String> {
        if !output.is_file() {
            return None;
        }
        Some(format!(
            "{} {}",
            self.key,
            blake3::hash(&fs::read(output).ok()?)
        ))
    }
    pub fn fresh(&self, output: &Path) -> bool {
        fs::read_to_string(&self.stamp)
            .is_ok_and(|old| self.signature(output).is_some_and(|new| old == new))
    }
    pub fn save(&self, output: &Path) {
        if let Some(sig) = self.signature(output) {
            let _ = publish(&self.stamp, sig.as_bytes());
        }
    }
}

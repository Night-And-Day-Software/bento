use cranelift_codegen::incremental_cache::CacheKvStore;
use std::{
    borrow::Cow,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub struct Cache {
    dir: PathBuf,
    pub reused: usize,
    pub compiled: usize,
}
impl Cache {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            reused: 0,
            compiled: 0,
        }
    }
    fn path(&self, key: &[u8]) -> PathBuf {
        self.dir.join(blake3::hash(key).to_hex().as_str())
    }
}
pub fn publish(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.persist(path)?;
    Ok(())
}
// Bind each payload to its Cranelift key so misplaced or truncated files miss.
fn checksum(key: &[u8], data: &[u8]) -> blake3::Hash {
    blake3::Hasher::new().update(key).update(data).finalize()
}
impl CacheKvStore for Cache {
    fn get(&self, key: &[u8]) -> Option<Cow<'_, [u8]>> {
        let blob = fs::read(self.path(key)).ok()?;
        let data = blob.get(32..)?;
        (checksum(key, data).as_bytes() == &blob[..32]).then(|| Cow::Owned(data.to_vec()))
    }
    fn insert(&mut self, key: &[u8], val: Vec<u8>) {
        let mut blob = checksum(key, &val).as_bytes().to_vec();
        blob.extend(val);
        let _ = publish(&self.path(key), &blob);
    }
}

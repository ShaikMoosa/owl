//! EXP-05 derivative cache keyed by immutable input + recipe/revision/version.
use crate::codec::{EncodeOptions, OutputFormat, RawImage, encode_thumbnail};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

static SEQ: AtomicU64 = AtomicU64::new(1);
#[derive(Debug, Error)]
pub enum CacheError {
    #[error("cache I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid cache hash: {0}")]
    InvalidHash(String),
    #[error("derivative encoding failed: {0}")]
    Codec(String),
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub input_hash: String,
    pub recipe: String,
    pub revision: u64,
    pub version: u32,
}
impl CacheKey {
    fn validate(&self) -> Result<(), CacheError> {
        if self.input_hash.len() != 64
            || !self
                .input_hash
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            Err(CacheError::InvalidHash(self.input_hash.clone()))
        } else {
            Ok(())
        }
    }
}
pub struct DerivativeCache {
    root: PathBuf,
    max_bytes: u64,
}
impl DerivativeCache {
    pub fn open(root: impl Into<PathBuf>, max_bytes: u64) -> Result<Self, CacheError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root, max_bytes })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    fn path(&self, key: &CacheKey) -> Result<PathBuf, CacheError> {
        key.validate()?;
        let mut h = blake3::Hasher::new();
        h.update(key.recipe.as_bytes());
        h.update(&key.version.to_le_bytes());
        h.update(&key.revision.to_le_bytes());
        Ok(self
            .root
            .join(&key.input_hash[..2])
            .join(&key.input_hash)
            .join(format!("{}.bin", h.finalize().to_hex())))
    }
    /// Atomic cache publish: never writes input assets, same-dir temp+sync+rename.
    pub fn put(&self, key: &CacheKey, bytes: &[u8]) -> Result<(), CacheError> {
        let path = self.path(key)?;
        let parent = path
            .parent()
            .ok_or_else(|| CacheError::InvalidHash("no parent".into()))?;
        fs::create_dir_all(parent)?;
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(
            ".{}.{}.{seq}.tmp",
            key.input_hash,
            std::process::id()
        ));
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
            drop(f);
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        drop(f);
        if let Err(e) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }
    pub fn get(&self, key: &CacheKey) -> Result<Option<Vec<u8>>, CacheError> {
        let path = self.path(key)?;
        match fs::read(path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    /// Invalidate every derived artifact for a changed raw input.
    pub fn invalidate_input(&self, input_hash: &str) -> Result<usize, CacheError> {
        let key = CacheKey {
            input_hash: input_hash.into(),
            recipe: String::new(),
            revision: 0,
            version: 0,
        };
        key.validate()?;
        let dir = self.root.join(&input_hash[..2]).join(input_hash);
        let count = self
            .files()?
            .into_iter()
            .filter(|(_, p)| p.starts_with(&dir))
            .count();
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
        Ok(count)
    }
    fn files(&self) -> Result<Vec<(u64, PathBuf)>, CacheError> {
        let mut result = Vec::new();
        // This process's temp files are writes in progress (a failed write
        // removes its own); only another process's can be left over.
        let ours = format!(".{}.", std::process::id());
        for bucket in fs::read_dir(&self.root)? {
            let bucket = bucket?;
            if !bucket.file_type()?.is_dir() {
                continue;
            }
            for input in fs::read_dir(bucket.path())? {
                let input = input?;
                if !input.file_type()?.is_dir() {
                    continue;
                }
                for file in fs::read_dir(input.path())? {
                    let file = file?;
                    if !file.file_type()?.is_file() {
                        continue;
                    }
                    let name = file.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') && name.ends_with(".tmp") {
                        if !name.contains(&ours) {
                            let _ = fs::remove_file(file.path());
                        }
                        continue;
                    }
                    if name.ends_with(".bin") {
                        let meta = file.metadata()?;
                        result.push((meta.len(), file.path()));
                    }
                }
            }
        }
        result.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(result)
    }
    /// Quota enforcement removes derived cache files only, never originals.
    pub fn enforce_quota(&self) -> Result<u64, CacheError> {
        let files = self.files()?;
        let mut total: u64 = files.iter().map(|(n, _)| n).sum();
        let mut removed = 0u64;
        for (size, path) in files {
            if total <= self.max_bytes {
                break;
            }
            match fs::remove_file(path) {
                // Another caller enforcing the quota may have removed it.
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
            total = total.saturating_sub(size);
            removed += size;
        }
        Ok(removed)
    }
    pub fn usage(&self) -> Result<(usize, u64), CacheError> {
        let f = self.files()?;
        Ok((f.len(), f.iter().map(|(n, _)| n).sum()))
    }
    /// Generate a bounded aspect-preserving thumbnail from raw RGBA via the
    /// deterministic codec and atomically publish only its derived bytes.
    pub fn cache_thumbnail(
        &self,
        raw: &RawImage,
        key: &CacheKey,
        max_edge: u32,
    ) -> Result<Vec<u8>, CacheError> {
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = max_edge.clamp(1, 1024);
        let thumbnail = encode_thumbnail(raw, &options)
            .map_err(|e| CacheError::Codec(e.to_string()))?
            .ok_or_else(|| CacheError::Codec("codec returned no thumbnail".into()))?;
        self.put(key, &thumbnail)?;
        Ok(thumbnail)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> tempfile::TempDir {
        let b = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&b).unwrap();
        tempfile::tempdir_in(b).unwrap()
    }
    fn hash(ch: char) -> String {
        std::iter::repeat_n(ch, 64).collect()
    }
    fn key(input: char, revision: u64, version: u32) -> CacheKey {
        CacheKey {
            input_hash: hash(input),
            recipe: "thumbnail:512".into(),
            revision,
            version,
        }
    }
    #[test]
    fn keys_include_recipe_revision_version_and_invalidate_only_input() {
        let d = temp();
        let c = DerivativeCache::open(d.path(), 1000).unwrap();
        c.put(&key('a', 1, 1), b"one").unwrap();
        c.put(&key('a', 2, 1), b"two").unwrap();
        c.put(&key('b', 1, 1), b"bee").unwrap();
        assert_eq!(
            c.get(&key('a', 1, 1)).unwrap().as_deref(),
            Some(&b"one"[..])
        );
        assert_eq!(c.get(&key('a', 1, 2)).unwrap(), None);
        assert_eq!(c.invalidate_input(&hash('a')).unwrap(), 2);
        assert_eq!(c.get(&key('a', 2, 1)).unwrap(), None);
        assert_eq!(
            c.get(&key('b', 1, 1)).unwrap().as_deref(),
            Some(&b"bee"[..])
        );
        assert!(matches!(
            c.put(
                &CacheKey {
                    input_hash: "../bad".into(),
                    recipe: "x".into(),
                    revision: 0,
                    version: 0
                },
                b"x"
            ),
            Err(CacheError::InvalidHash(_))
        ));
    }
    #[test]
    fn quota_purges_old_cache_and_orphan_tmp_only() {
        let d = temp();
        let c = DerivativeCache::open(d.path(), 6).unwrap();
        c.put(&key('a', 0, 0), b"1234").unwrap();
        c.put(&key('b', 0, 0), b"1234").unwrap();
        let parent = c
            .path(&key('c', 0, 0))
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        fs::create_dir_all(&parent).unwrap();
        fs::write(parent.join(".orphan.tmp"), b"junk").unwrap();
        assert!(c.usage().unwrap().1 > 6);
        let freed = c.enforce_quota().unwrap();
        assert_eq!(freed, 4);
        assert!(c.usage().unwrap().1 <= 6);
        assert!(!parent.join(".orphan.tmp").exists());
    }
    #[test]
    fn codec_thumbnail_is_generated_cached_reopened_and_invalidated() {
        let d = temp();
        let c = DerivativeCache::open(d.path(), 1_000_000).unwrap();
        let raw = RawImage::new(100, 50, [255u8, 0, 0, 255].repeat(5000)).unwrap();
        let k = CacheKey {
            input_hash: hash('c'),
            recipe: "thumbnail:20".into(),
            revision: 1,
            version: 1,
        };
        let thumbnail = c.cache_thumbnail(&raw, &k, 20).unwrap();
        assert_eq!(c.get(&k).unwrap().as_deref(), Some(thumbnail.as_slice()));
        let decoded = crate::codec::decode_still(&thumbnail, OutputFormat::Png, 10_000).unwrap();
        assert_eq!((decoded.width, decoded.height), (20, 10));
        assert_eq!(&decoded.rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(c.invalidate_input(&hash('c')).unwrap(), 1);
        assert_eq!(c.get(&k).unwrap(), None);
    }
}

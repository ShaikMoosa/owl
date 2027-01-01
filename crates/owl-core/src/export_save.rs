//! Deterministic export filenames and atomic local file publication.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

pub const DEFAULT_TEMPLATE: &str = "{name}{counter}.{ext}";
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("export I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("invalid export filename: {0}")]
    InvalidName(String),
    #[error("invalid naming template: {0}")]
    InvalidTemplate(String),
    #[error("export destination already exists: {0}")]
    AlreadyExists(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverwritePolicy {
    Error,
    Replace,
    Unique,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamingContext {
    pub name: String,
    pub ext: String,
    pub date: String,
    pub time: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedFile {
    pub path: PathBuf,
    pub filename: String,
    pub bytes_written: usize,
    pub replaced: bool,
}

pub fn render_filename(
    template: &str,
    context: &NamingContext,
    counter: Option<u32>,
) -> Result<String, ExportError> {
    if template.trim().is_empty() {
        return Err(ExportError::InvalidTemplate("template is empty".into()));
    }
    let mut output = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        output.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after
            .find('}')
            .ok_or_else(|| ExportError::InvalidTemplate("unclosed placeholder".into()))?;
        let key = &after[..close];
        let value = match key {
            "name" => sanitize_part(&context.name),
            "ext" => sanitize_ext(&context.ext)?,
            "date" => sanitize_part(&context.date),
            "time" => sanitize_part(&context.time),
            "counter" => counter.map(|n| format!(" {n}")).unwrap_or_default(),
            other => {
                return Err(ExportError::InvalidTemplate(format!(
                    "unknown placeholder {{{other}}}"
                )));
            }
        };
        output.push_str(&value);
        rest = &after[close + 1..];
    }
    if rest.contains('}') {
        return Err(ExportError::InvalidTemplate(
            "unmatched closing brace".into(),
        ));
    }
    output.push_str(rest);
    let path = Path::new(&output);
    if output.trim().is_empty()
        || path.components().count() != 1
        || output == "."
        || output == ".."
        || output.ends_with('.')
        || output.ends_with(' ')
    {
        return Err(ExportError::InvalidName(output));
    }
    Ok(output)
}

fn sanitize_part(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    if trimmed.is_empty() {
        "Capture".into()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_ext(ext: &str) -> Result<String, ExportError> {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    if ext.is_empty() || ext.len() > 12 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(ExportError::InvalidName(format!(
            "invalid extension {ext:?}"
        )));
    }
    Ok(ext)
}

pub struct ExportService {
    directory: PathBuf,
}

impl ExportService {
    pub fn open(directory: impl Into<PathBuf>) -> Result<Self, ExportError> {
        let directory = directory.into();
        fs::create_dir_all(&directory)?;
        Ok(Self { directory })
    }
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn save(
        &self,
        context: &NamingContext,
        template: &str,
        bytes: &[u8],
        policy: OverwritePolicy,
    ) -> Result<SavedFile, ExportError> {
        if policy == OverwritePolicy::Unique && !template.contains("{counter}") {
            return Err(ExportError::InvalidTemplate(
                "unique naming requires {counter}".into(),
            ));
        }
        let mut counter = None;
        loop {
            let filename = render_filename(template, context, counter)?;
            let path = self.directory.join(&filename);
            if path.exists() && policy == OverwritePolicy::Unique {
                counter = Some(counter.unwrap_or(0).saturating_add(1));
                continue;
            }
            let effective = if path.exists() {
                policy
            } else {
                OverwritePolicy::Error
            };
            return write_atomic(&path, &filename, bytes, effective);
        }
    }
}

/// Put `bytes` at `path` all at once: what was there stays until they are all
/// written.
pub fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    write_atomic(path, &filename, bytes, OverwritePolicy::Replace)
        .map(|_| ())
        .map_err(std::io::Error::other)
}

fn write_atomic(
    path: &Path,
    filename: &str,
    bytes: &[u8],
    policy: OverwritePolicy,
) -> Result<SavedFile, ExportError> {
    if path.exists() && policy == OverwritePolicy::Error {
        return Err(ExportError::AlreadyExists(path.to_path_buf()));
    }
    let replaced = path.exists();
    let parent = path
        .parent()
        .ok_or_else(|| ExportError::InvalidName(filename.into()))?;
    fs::create_dir_all(parent)?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".{filename}.{}.{seq}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    drop(file);
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    Ok(SavedFile {
        path: path.to_path_buf(),
        filename: filename.into(),
        bytes_written: bytes.len(),
        replaced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }
    fn ctx(name: &str) -> NamingContext {
        NamingContext {
            name: name.into(),
            ext: "PNG".into(),
            date: "2026-12-21".into(),
            time: "10-30-05".into(),
        }
    }

    #[test]
    fn renders_deterministic_template_and_sanitizes_user_text() {
        assert_eq!(
            render_filename(DEFAULT_TEMPLATE, &ctx("Owl shot"), None).unwrap(),
            "Owl shot.png"
        );
        assert_eq!(
            render_filename(DEFAULT_TEMPLATE, &ctx("Owl shot"), Some(2)).unwrap(),
            "Owl shot 2.png"
        );
        assert_eq!(
            render_filename("Owl {date} at {time} - {name}.{ext}", &ctx("截屏"), None).unwrap(),
            "Owl 2026-12-21 at 10-30-05 - 截屏.png"
        );
        assert_eq!(
            render_filename("{name}.{ext}", &ctx("../bad:name"), None).unwrap(),
            ".._bad_name.png"
        );
    }

    #[test]
    fn rejects_bad_template_or_extension() {
        assert!(matches!(
            render_filename("{unknown}.{ext}", &ctx("a"), None),
            Err(ExportError::InvalidTemplate(_))
        ));
        assert!(matches!(
            render_filename("{name", &ctx("a"), None),
            Err(ExportError::InvalidTemplate(_))
        ));
        assert!(matches!(
            render_filename(
                "{name}.{ext}",
                &NamingContext {
                    ext: "../exe".into(),
                    ..ctx("a")
                },
                None
            ),
            Err(ExportError::InvalidName(_))
        ));
        assert!(matches!(
            render_filename("..", &ctx("a"), None),
            Err(ExportError::InvalidName(_))
        ));
    }

    #[test]
    fn error_policy_preserves_existing_bytes_and_replace_updates_atomically() {
        let dir = temp();
        let service = ExportService::open(dir.path()).unwrap();
        let context = ctx("shot");
        let first = service
            .save(
                &context,
                DEFAULT_TEMPLATE,
                b"original",
                OverwritePolicy::Error,
            )
            .unwrap();
        assert_eq!(fs::read(&first.path).unwrap(), b"original");
        assert!(matches!(
            service.save(&context, DEFAULT_TEMPLATE, b"new", OverwritePolicy::Error),
            Err(ExportError::AlreadyExists(_))
        ));
        assert_eq!(fs::read(&first.path).unwrap(), b"original");
        let replaced = service
            .save(&context, DEFAULT_TEMPLATE, b"new", OverwritePolicy::Replace)
            .unwrap();
        assert!(replaced.replaced);
        assert_eq!(fs::read(&replaced.path).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn unique_policy_uses_counter_and_leaves_no_temp_or_original_damage() {
        let dir = temp();
        let service = ExportService::open(dir.path()).unwrap();
        let context = ctx("shot");
        let a = service
            .save(&context, DEFAULT_TEMPLATE, b"a", OverwritePolicy::Unique)
            .unwrap();
        let b = service
            .save(&context, DEFAULT_TEMPLATE, b"b", OverwritePolicy::Unique)
            .unwrap();
        let c = service
            .save(&context, DEFAULT_TEMPLATE, b"c", OverwritePolicy::Unique)
            .unwrap();
        assert_eq!(
            (
                a.filename.as_str(),
                b.filename.as_str(),
                c.filename.as_str()
            ),
            ("shot.png", "shot 1.png", "shot 2.png")
        );
        assert_eq!(fs::read(&a.path).unwrap(), b"a");
        assert_eq!(fs::read(&c.path).unwrap(), b"c");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
        assert!(matches!(
            service.save(&context, "{name}.{ext}", b"x", OverwritePolicy::Unique),
            Err(ExportError::InvalidTemplate(_))
        ));
    }
}

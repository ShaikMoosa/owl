//! Content-free diagnostics, rotating logs and panic containment.
//!
//! Nothing in this module performs network I/O. Creating or exporting a bundle
//! is an explicit user action; the log API accepts only labels/text metadata,
//! never captured pixels, audio or file blobs.

use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

const CURRENT_LOG: &str = "owl.log";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub seq: u64,
    pub timestamp_unix_ms: u64,
    pub level: LogLevel,
    pub event: String,
    pub message: String,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

/// Small, dependency-free redactor for text that may cross into log files or
/// diagnostics. It errs on the side of redacting too much.
pub fn redact_text(input: &str) -> String {
    let mut text = redact_bearer(input);
    text = redact_assignments(&text);
    text = redact_home_paths(&text);
    text = redact_known_prefixes(&text);
    text
}

fn redact_bearer(input: &str) -> String {
    let bytes = input.as_bytes();
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(relative) = lower[cursor..].find("bearer ") {
        let start = cursor + relative;
        let value_start = start + "bearer ".len();
        let mut end = value_start;
        while end < bytes.len()
            && !bytes[end].is_ascii_whitespace()
            && !matches!(bytes[end], b'"' | b',' | b';' | b'&' | b'}')
        {
            end += 1;
        }
        if end > value_start {
            out.push_str(&input[cursor..value_start]);
            out.push_str("[REDACTED]");
            cursor = end;
        } else {
            out.push_str(&input[cursor..value_start]);
            cursor = value_start;
        }
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_assignments(input: &str) -> String {
    const KEYS: &[&str] = &[
        "access_token",
        "refresh_token",
        "authorization",
        "password",
        "api_key",
        "apikey",
        "secret",
        "token",
    ];
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut scan = 0;
    while scan < bytes.len() {
        let Some((offset, key)) = KEYS
            .iter()
            .filter_map(|key| lower[scan..].find(key).map(|offset| (offset, *key)))
            .min_by_key(|(offset, _)| *offset)
        else {
            break;
        };
        let mut index = scan + offset + key.len();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || !matches!(bytes[index], b'=' | b':') {
            scan += offset + key.len();
            continue;
        }
        index += 1;
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'"') {
            index += 1;
        }
        let value_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && !matches!(bytes[index], b'"' | b',' | b';' | b'&' | b'}')
        {
            index += 1;
        }
        if index > value_start {
            out.push_str(&input[cursor..value_start]);
            out.push_str("[REDACTED]");
            cursor = index;
        }
        scan = index.max(scan + offset + key.len());
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_home_paths(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    let windows_prefix = "c:\\users\\";
    while let Some(relative) = lower[cursor..].find(windows_prefix) {
        let start = cursor + relative;
        let mut index = start + windows_prefix.len();
        while index < bytes.len()
            && !matches!(
                bytes[index],
                b'\\' | b'/' | b'"' | b'\'' | b' ' | b'\n' | b'\r' | b'\t'
            )
        {
            index += 1;
        }
        if index > start + windows_prefix.len() {
            out.push_str(&input[cursor..start]);
            out.push_str("%USERPROFILE%");
            cursor = index;
        } else {
            break;
        }
    }
    out.push_str(&input[cursor..]);
    let mut text = out;
    for prefix in ["/home/", "/users/"] {
        let lower = text.to_ascii_lowercase();
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        while let Some(relative) = lower[cursor..].find(prefix) {
            let start = cursor + relative;
            let mut index = start + prefix.len();
            while index < text.len()
                && !matches!(
                    text.as_bytes()[index],
                    b'/' | b'"' | b'\'' | b' ' | b'\n' | b'\r' | b'\t'
                )
            {
                index += 1;
            }
            if index > start + prefix.len() {
                out.push_str(&text[cursor..start]);
                out.push('~');
                cursor = index;
            } else {
                break;
            }
        }
        out.push_str(&text[cursor..]);
        text = out;
    }
    text
}

fn redact_known_prefixes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for token in input.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim_end();
        let suffix = &token[trimmed.len()..];
        if ["ghp_", "github_pat_", "sk-", "xoxb-", "xoxp-"]
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
        {
            out.push_str("[REDACTED]");
            out.push_str(suffix);
        } else {
            out.push_str(token);
        }
    }
    out
}

fn is_sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "authorization",
        "api_key",
        "apikey",
        "cookie",
    ]
    .iter()
    .any(|needle| key.contains(needle))
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Local JSONL log with size-based rotation. It never accepts binary payloads.
pub struct DiagnosticLog {
    directory: PathBuf,
    max_bytes: u64,
    max_files: usize,
    next_sequence: AtomicU64,
}

impl DiagnosticLog {
    pub fn open(
        directory: impl Into<PathBuf>,
        max_bytes: u64,
        max_files: usize,
    ) -> io::Result<Self> {
        if max_files == 0 || max_bytes == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "log rotation limits must be non-zero",
            ));
        }
        let directory = directory.into();
        fs::create_dir_all(&directory)?;
        let existing: u64 = Self::read_entries(&directory, usize::MAX)
            .iter()
            .map(|entry| entry.seq)
            .max()
            .unwrap_or(0);
        Ok(Self {
            directory,
            max_bytes,
            max_files,
            next_sequence: AtomicU64::new(existing + 1),
        })
    }

    pub fn append(
        &self,
        level: LogLevel,
        event: &str,
        message: &str,
        fields: BTreeMap<String, String>,
    ) -> io::Result<LogEntry> {
        let entry = LogEntry {
            seq: self.next_sequence.fetch_add(1, Ordering::Relaxed),
            timestamp_unix_ms: unix_ms(),
            level,
            event: redact_text(event),
            message: redact_text(message),
            fields: fields
                .into_iter()
                .map(|(key, value)| {
                    let value = if is_sensitive_key(&key) {
                        "[REDACTED]".into()
                    } else {
                        redact_text(&value)
                    };
                    (key, value)
                })
                .collect(),
        };
        let line = serde_json::to_string(&entry).map_err(io::Error::other)?;
        self.rotate_if_needed(line.len() as u64 + 1)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.directory.join(CURRENT_LOG))?;
        file.write_all(line.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_data()?;
        Ok(entry)
    }

    pub fn recent(&self, limit: usize) -> Vec<LogEntry> {
        let mut all = Self::read_entries(&self.directory, usize::MAX);
        all.sort_by_key(|entry| entry.seq);
        let start = all.len().saturating_sub(limit);
        all[start..].to_vec()
    }

    fn read_entries(directory: &Path, limit: usize) -> Vec<LogEntry> {
        let mut paths = vec![directory.join(CURRENT_LOG)];
        for index in 1..16 {
            let path = directory.join(format!("owl.{index}.log"));
            if path.exists() {
                paths.push(path);
            }
        }
        let mut result = Vec::new();
        for path in paths {
            let Ok(text) = fs::read_to_string(path) else {
                continue;
            };
            result.extend(
                text.lines()
                    .filter_map(|line| serde_json::from_str::<LogEntry>(line).ok()),
            );
        }
        result.sort_by_key(|entry| entry.seq);
        let start = result.len().saturating_sub(limit);
        result[start..].to_vec()
    }

    fn rotate_if_needed(&self, incoming_bytes: u64) -> io::Result<()> {
        let current = self.directory.join(CURRENT_LOG);
        let current_len = fs::metadata(&current)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        if current_len == 0 || current_len + incoming_bytes <= self.max_bytes {
            return Ok(());
        }
        if self.max_files == 1 {
            fs::remove_file(&current)?;
            return Ok(());
        }
        let oldest = self
            .directory
            .join(format!("owl.{}.log", self.max_files - 1));
        if oldest.exists() {
            fs::remove_file(oldest)?;
        }
        for index in (1..self.max_files - 1).rev() {
            let from = self.directory.join(format!("owl.{index}.log"));
            let to = self.directory.join(format!("owl.{}.log", index + 1));
            if from.exists() {
                fs::rename(from, to)?;
            }
        }
        fs::rename(&current, self.directory.join("owl.1.log"))?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReliabilityCounters {
    pub sessions_started: u64,
    pub sessions_failed: u64,
}

impl ReliabilityCounters {
    pub fn crash_free_rate(&self) -> Option<f64> {
        if self.sessions_started == 0 {
            return None;
        }
        let successful = self.sessions_started.saturating_sub(self.sessions_failed);
        Some(successful as f64 / self.sessions_started as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsBundle {
    pub format_version: u32,
    pub generated_unix_ms: u64,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub facts: BTreeMap<String, String>,
    pub recent_logs: Vec<LogEntry>,
    pub reliability: ReliabilityCounters,
}

impl DiagnosticsBundle {
    /// Build an opt-in preview from allowlisted capability facts. Values are
    /// redacted again here as defense in depth.
    pub fn capture(
        log: &DiagnosticLog,
        facts: BTreeMap<String, String>,
        reliability: ReliabilityCounters,
    ) -> Self {
        Self {
            format_version: 1,
            generated_unix_ms: unix_ms(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            facts: facts
                .into_iter()
                .map(|(key, value)| {
                    let value = if is_sensitive_key(&key) {
                        "[REDACTED]".into()
                    } else {
                        redact_text(&value)
                    };
                    (key, value)
                })
                .collect(),
            recent_logs: log.recent(200),
            reliability,
        }
    }

    pub fn preview_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Explicit local export. No upload happens here.
    pub fn export_to(&self, path: &Path) -> io::Result<()> {
        let bytes = self.preview_json().map_err(io::Error::other)?;
        fs::write(path, bytes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureSessionState {
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureSession {
    pub operation: String,
    pub state: CaptureSessionState,
    pub error: Option<String>,
}

impl CaptureSession {
    pub fn begin(operation: impl Into<String>) -> Self {
        Self {
            operation: operation.into(),
            state: CaptureSessionState::Active,
            error: None,
        }
    }

    /// Clear a contained failure so the same session can be retried.
    pub fn retry(&mut self) -> bool {
        if self.state != CaptureSessionState::Failed {
            return false;
        }
        self.state = CaptureSessionState::Active;
        self.error = None;
        true
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("capture operation {operation} failed: {message}")]
pub struct CapturedFailure {
    pub operation: String,
    pub message: String,
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        redact_text(message)
    } else if let Some(message) = payload.downcast_ref::<String>() {
        redact_text(message)
    } else {
        "non-string panic payload".into()
    }
}

/// Contain a capture/encoder panic at the operation boundary. The caller's
/// process stays alive, the session becomes Failed, and retry() is available.
pub fn guard_operation<T, F>(
    session: &mut CaptureSession,
    operation: &str,
    log: Option<&DiagnosticLog>,
    action: F,
) -> Result<T, CapturedFailure>
where
    F: FnOnce() -> T,
{
    match catch_unwind(AssertUnwindSafe(action)) {
        Ok(value) => {
            session.state = CaptureSessionState::Completed;
            Ok(value)
        }
        Err(payload) => {
            let message = panic_message(payload.as_ref());
            session.state = CaptureSessionState::Failed;
            session.error = Some(message.clone());
            if let Some(log) = log {
                let mut fields = BTreeMap::new();
                fields.insert("operation".into(), operation.to_string());
                fields.insert("session".into(), session.operation.clone());
                let _ = log.append(
                    LogLevel::Error,
                    "capture.operation_panicked",
                    "Captured panic contained at operation boundary",
                    fields,
                );
            }
            Err(CapturedFailure {
                operation: operation.to_string(),
                message,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> (tempfile::TempDir, DiagnosticLog) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&base).unwrap();
        let dir = tempfile::tempdir_in(base).unwrap();
        let log = DiagnosticLog::open(dir.path(), 16_384, 3).unwrap();
        (dir, log)
    }

    #[test]
    fn redacts_tokens_passwords_and_user_paths() {
        let raw = "Authorization: Bearer abc.def-123 token=topsecret password: hunter2 C:\\Users\\alice\\Pictures\\owl.png /home/alice/project/shot.png ghp_abcdef";
        let clean = redact_text(raw);
        assert!(!clean.contains("abc.def-123"));
        assert!(!clean.contains("topsecret"));
        assert!(!clean.contains("hunter2"));
        assert!(!clean.contains("alice"));
        assert!(clean.contains("%USERPROFILE%"));
        assert!(clean.contains('~'));
        assert!(clean.contains("[REDACTED]"));
        assert!(!clean.contains("ghp_abcdef"));
    }

    #[test]
    fn log_rotates_and_never_persists_secret_fields() {
        let (dir, log) = log();
        for index in 0..500 {
            let mut fields = BTreeMap::new();
            fields.insert("token".into(), "super-secret".into());
            fields.insert("display".into(), index.to_string());
            log.append(
                LogLevel::Info,
                "capture.ready",
                "token=super-secret",
                fields,
            )
            .unwrap();
        }
        let files: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(files.len(), 3);
        let all: String = files
            .iter()
            .map(|name| fs::read_to_string(dir.path().join(name)).unwrap())
            .collect();
        assert!(!all.contains("super-secret"));
        assert!(all.contains("[REDACTED]"));
        let recent = log.recent(500);
        assert!(recent.len() < 500 && recent.len() > 100);
        assert!(recent.windows(2).all(|pair| pair[0].seq < pair[1].seq));
    }

    #[test]
    fn panic_marks_session_failed_logs_and_allows_retry() {
        let (_dir, log) = log();
        let mut session = CaptureSession::begin("capture.area");
        let failure = guard_operation::<(), _>(&mut session, "encode", Some(&log), || {
            panic!("encoder failed at C:\\Users\\alice\\secret token=abc")
        });
        let error = failure.unwrap_err();
        assert_eq!(session.state, CaptureSessionState::Failed);
        assert!(error.message.contains("[REDACTED]"));
        assert!(!error.message.contains("alice"));
        assert_eq!(
            log.recent(10).last().unwrap().event,
            "capture.operation_panicked"
        );
        assert!(session.retry());
        assert_eq!(session.state, CaptureSessionState::Active);
        let result = guard_operation(&mut session, "encode", Some(&log), || 42).unwrap();
        assert_eq!(result, 42);
        assert_eq!(session.state, CaptureSessionState::Completed);
    }

    #[test]
    fn bundle_preview_exports_only_redacted_opt_in_data() {
        let (dir, log) = log();
        log.append(
            LogLevel::Warn,
            "display.enumerated",
            "permission=maybe token=hidden",
            BTreeMap::new(),
        )
        .unwrap();
        let mut facts = BTreeMap::new();
        facts.insert("display.count".into(), "2".into());
        facts.insert("codec.h264".into(), "available".into());
        facts.insert("cache.path".into(), "C:\\Users\\alice\\AppData\\Owl".into());
        facts.insert("access_token".into(), "must-not-export".into());
        let counters = ReliabilityCounters {
            sessions_started: 4,
            sessions_failed: 1,
        };
        let bundle = DiagnosticsBundle::capture(&log, facts, counters);
        let json = bundle.preview_json().unwrap();
        assert!(json.contains("display.count"));
        assert!(json.contains("%USERPROFILE%"));
        assert!(!json.contains("alice"));
        assert!(!json.contains("must-not-export"));
        assert!(!json.contains("hidden"));
        assert_eq!(bundle.reliability.crash_free_rate(), Some(0.75));
        let export = dir.path().join("bundle.json");
        bundle.export_to(&export).unwrap();
        assert!(
            fs::read_to_string(export)
                .unwrap()
                .contains("\"formatVersion\": 1")
        );
    }
}

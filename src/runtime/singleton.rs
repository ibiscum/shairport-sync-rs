use fs2::FileExt;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub struct InstanceLock {
    _file: File,
    path: PathBuf,
}

impl InstanceLock {
    pub fn acquire(name: &str, port: u16) -> Result<Self, String> {
        let path = lock_path(name, port);
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("failed to open lock file {}: {e}", path.display()))?;

        file.try_lock_exclusive().map_err(|_| {
            format!(
                "another shairport-sync-rs instance is already running (lock file: {})",
                path.display()
            )
        })?;

        // Best-effort metadata for operators debugging stale processes.
        let _ = file.set_len(0);
        let _ = file.seek(SeekFrom::Start(0));
        let _ = writeln!(file, "pid={}", std::process::id());

        Ok(Self { _file: file, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn lock_path(name: &str, port: u16) -> PathBuf {
    let sanitized = sanitize_name(name);
    lock_root_dir().join(format!("shairport-sync-rs-{sanitized}-{port}.lock"))
}

fn lock_root_dir() -> PathBuf {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    lock_root_dir_from(runtime_dir.as_deref())
}

fn lock_root_dir_from(runtime_dir: Option<&Path>) -> PathBuf {
    match runtime_dir {
        Some(path) if path.is_absolute() && path.is_dir() => path.to_path_buf(),
        _ => std::env::temp_dir(),
    }
}

fn sanitize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "instance".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock moved backwards")
            .as_nanos();
        std::env::temp_dir().join(format!("shairport-sync-rs-{prefix}-{ts}"))
    }

    #[test]
    fn creates_port_and_name_scoped_lock_file_path() {
        let path = lock_path("Living Room", 5000);
        let name = path.file_name().and_then(|v| v.to_str()).unwrap_or_default();
        assert!(name.contains("living-room"));
        assert!(name.contains("5000"));
    }

    #[test]
    fn sanitize_name_keeps_ascii_alnum() {
        assert_eq!(sanitize_name("AP_2 Receiver!"), "ap-2-receiver");
    }

    #[test]
    fn lock_root_dir_prefers_absolute_existing_runtime_dir() {
        let dir = unique_temp_dir("runtime-dir");
        std::fs::create_dir_all(&dir).expect("must create temp runtime directory");
        let selected = lock_root_dir_from(Some(&dir));
        assert_eq!(selected, dir);
        std::fs::remove_dir_all(&dir).expect("must remove temp runtime directory");
    }

    #[test]
    fn lock_root_dir_falls_back_when_runtime_dir_missing_or_relative() {
        let missing = unique_temp_dir("runtime-missing");
        let selected_missing = lock_root_dir_from(Some(&missing));
        assert_eq!(selected_missing, std::env::temp_dir());

        let selected_relative = lock_root_dir_from(Some(Path::new("relative/path")));
        assert_eq!(selected_relative, std::env::temp_dir());
    }
}

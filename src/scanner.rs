//! Filesystem walking and SHA-256 hashing.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::baseline::{FileEntry, ScanSettings};

/// Directory names skipped everywhere (caches, VCS, build output...).
pub const DEFAULT_EXCLUDES: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    ".cache",
    "target",
    ".rustup",
    ".cargo",
    ".npm",
];

/// Extra paths skipped when scanning `/` (virtual and volatile filesystems).
pub const SYSTEM_EXCLUDES: &[&str] = &[
    "proc",
    "sys",
    "dev",
    "run",
    "snap",
    "var/lib/docker",
    "var/cache",
    "lost+found",
];

pub struct ScanOutcome {
    pub entries: BTreeMap<String, FileEntry>,
    pub skipped: Vec<String>,
}

pub fn scan(settings: &ScanSettings) -> Result<ScanOutcome> {
    let excludes = effective_excludes(&settings.excludes, &settings.roots);
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();

    for root in &settings.roots {
        let walker = WalkDir::new(root)
            .follow_links(settings.follow_links)
            .into_iter()
            .filter_entry(|entry| entry.depth() == 0 || !is_excluded(entry.path(), &excludes));
        for entry in walker {
            match entry {
                Ok(entry) => {
                    if entry.file_type().is_file() || entry.file_type().is_symlink() {
                        paths.push(entry.into_path());
                    }
                }
                Err(error) => skipped.push(error.to_string()),
            }
        }
    }

    let entries: BTreeMap<String, FileEntry> = paths
        .par_iter()
        .map(|path| (path.to_string_lossy().to_string(), inspect(path, settings)))
        .collect();
    Ok(ScanOutcome { entries, skipped })
}

fn effective_excludes(user: &[String], roots: &[String]) -> Vec<String> {
    let mut patterns: Vec<String> = DEFAULT_EXCLUDES.iter().map(|s| s.to_string()).collect();
    if roots.iter().any(|root| root == "/") {
        patterns.extend(SYSTEM_EXCLUDES.iter().map(|s| s.to_string()));
    }
    patterns.extend(user.iter().cloned());
    patterns
}

/// A pattern with `/` matches as a path substring; otherwise it matches any
/// path component (directory or file name).
pub fn is_excluded(path: &Path, patterns: &[String]) -> bool {
    let text = path.to_string_lossy();
    patterns.iter().any(|pattern| {
        if pattern.contains('/') {
            text.contains(pattern.as_str())
        } else {
            path.components()
                .any(|component| component.as_os_str() == pattern.as_str())
        }
    })
}

fn inspect(path: &Path, settings: &ScanSettings) -> FileEntry {
    let metadata = if settings.follow_links {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    };
    let metadata = match metadata {
        Ok(metadata) => metadata,
        Err(error) => {
            return FileEntry {
                size: 0,
                mode: 0,
                uid: 0,
                gid: 0,
                mtime: 0,
                sha256: None,
                link_target: None,
                error: Some(error.to_string()),
            };
        }
    };

    #[cfg(unix)]
    let (mode, uid, gid) = {
        use std::os::unix::fs::MetadataExt;
        (metadata.mode(), metadata.uid(), metadata.gid())
    };
    #[cfg(not(unix))]
    let (mode, uid, gid) = (0, 0, 0);

    let mtime = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);

    if metadata.file_type().is_symlink() && !settings.follow_links {
        let link_target = std::fs::read_link(path)
            .map(|target| target.to_string_lossy().to_string())
            .ok();
        return FileEntry {
            size: metadata.len(),
            mode,
            uid,
            gid,
            mtime,
            sha256: None,
            link_target,
            error: None,
        };
    }

    let max_bytes = settings.max_size_mb.saturating_mul(1024 * 1024);
    if max_bytes > 0 && metadata.len() > max_bytes {
        return FileEntry {
            size: metadata.len(),
            mode,
            uid,
            gid,
            mtime,
            sha256: None,
            link_target: None,
            error: Some(format!(
                "omitido: supera {} MB (sin sha256)",
                settings.max_size_mb
            )),
        };
    }

    match hash_file(path) {
        Ok(sha256) => FileEntry {
            size: metadata.len(),
            mode,
            uid,
            gid,
            mtime,
            sha256: Some(sha256),
            link_target: None,
            error: None,
        },
        Err(error) => FileEntry {
            size: metadata.len(),
            mode,
            uid,
            gid,
            mtime,
            sha256: None,
            link_target: None,
            error: Some(error.to_string()),
        },
    }
}

/// SHA-256 of a file, streamed in 64 KiB chunks.
pub fn hash_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)
        .with_context(|| format!("no se pudo abrir {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        std::fs::write(&path, "abc").unwrap();
        assert_eq!(
            hash_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn excludes_by_component_and_substring() {
        let patterns = vec!["node_modules".to_string(), "var/lib/docker".to_string()];
        assert!(is_excluded(
            Path::new("/home/u/app/node_modules/x.js"),
            &patterns
        ));
        assert!(is_excluded(Path::new("/var/lib/docker/overlay"), &patterns));
        assert!(!is_excluded(
            Path::new("/home/u/app/src/main.rs"),
            &patterns
        ));
    }

    #[test]
    fn scan_records_files_and_skips_excluded() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hola").unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();
        std::fs::write(dir.path().join("node_modules/pkg/index.js"), "x").unwrap();

        let settings = ScanSettings {
            roots: vec![dir.path().to_string_lossy().to_string()],
            excludes: Vec::new(),
            max_size_mb: 0,
            follow_links: false,
        };
        let outcome = scan(&settings).unwrap();
        assert_eq!(outcome.entries.len(), 1);
        assert!(outcome.entries.keys().any(|path| path.ends_with("a.txt")));
    }

    #[test]
    fn max_size_marks_entry_as_skipped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("big.bin"), vec![0u8; 2 * 1024 * 1024]).unwrap();
        let settings = ScanSettings {
            roots: vec![dir.path().to_string_lossy().to_string()],
            excludes: Vec::new(),
            max_size_mb: 1,
            follow_links: false,
        };
        let outcome = scan(&settings).unwrap();
        assert_eq!(outcome.entries.len(), 1);
        let entry = outcome.entries.values().next().unwrap();
        assert!(entry.sha256.is_none());
        assert!(entry.error.as_deref().unwrap_or("").contains("omitido"));
    }
}

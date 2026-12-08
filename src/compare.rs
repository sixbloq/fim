//! Baseline vs current state comparison.

use std::collections::BTreeMap;

use crate::baseline::{Baseline, FileEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Modified,
    New,
    Deleted,
}

impl ChangeKind {
    pub fn label(self) -> &'static str {
        match self {
            ChangeKind::Modified => "MODIFICADO",
            ChangeKind::New => "NUEVO",
            ChangeKind::Deleted => "BORRADO",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            ChangeKind::Modified => "modified",
            ChangeKind::New => "new",
            ChangeKind::Deleted => "deleted",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Change {
    pub path: String,
    pub kind: ChangeKind,
    pub severity: &'static str,
    pub details: Vec<String>,
    pub old: Option<FileEntry>,
    pub new: Option<FileEntry>,
}

pub fn severity_rank(severity: &str) -> usize {
    match severity {
        "high" => 2,
        "medium" => 1,
        _ => 0,
    }
}

pub fn compare(baseline: &Baseline, current: &BTreeMap<String, FileEntry>) -> Vec<Change> {
    let mut changes = Vec::new();

    for (path, new) in current {
        match baseline.entries.get(path) {
            None => changes.push(Change {
                path: path.clone(),
                kind: ChangeKind::New,
                severity: "medium",
                details: vec!["archivo nuevo".to_string()],
                old: None,
                new: Some(new.clone()),
            }),
            Some(old) => {
                let (severity, details) = diff_entry(old, new);
                if !details.is_empty() {
                    changes.push(Change {
                        path: path.clone(),
                        kind: ChangeKind::Modified,
                        severity,
                        details,
                        old: Some(old.clone()),
                        new: Some(new.clone()),
                    });
                }
            }
        }
    }

    for (path, old) in &baseline.entries {
        if !current.contains_key(path) {
            changes.push(Change {
                path: path.clone(),
                kind: ChangeKind::Deleted,
                severity: "medium",
                details: vec!["archivo eliminado".to_string()],
                old: Some(old.clone()),
                new: None,
            });
        }
    }

    changes.sort_by(|a, b| {
        severity_rank(b.severity)
            .cmp(&severity_rank(a.severity))
            .then_with(|| a.path.cmp(&b.path))
    });
    changes
}

fn diff_entry(old: &FileEntry, new: &FileEntry) -> (&'static str, Vec<String>) {
    let mut details = Vec::new();
    let mut severity = "low";

    if old.error != new.error {
        details.push(format!(
            "error: {} -> {}",
            old.error.as_deref().unwrap_or("ninguno"),
            new.error.as_deref().unwrap_or("ninguno")
        ));
    }
    if old.sha256 != new.sha256 {
        match (&old.sha256, &new.sha256) {
            (Some(_), Some(_)) => {
                details.push("contenido (sha256)".to_string());
                severity = "high";
            }
            _ => details.push("sha256 no disponible".to_string()),
        }
    }
    if old.size != new.size {
        details.push(format!("tamaño {} -> {}", old.size, new.size));
    }
    if old.mode != new.mode {
        details.push(format!(
            "permisos {:o} -> {:o}",
            old.mode & 0o7777,
            new.mode & 0o7777
        ));
        severity = "high";
    }
    if old.uid != new.uid || old.gid != new.gid {
        details.push(format!(
            "propietario {}:{} -> {}:{}",
            old.uid, old.gid, new.uid, new.gid
        ));
        severity = "high";
    }
    if old.link_target != new.link_target {
        details.push(format!(
            "destino del enlace {:?} -> {:?}",
            old.link_target, new.link_target
        ));
        severity = "high";
    }
    if old.mtime != new.mtime && details.is_empty() {
        details.push("mtime cambiado (sin cambios de contenido)".to_string());
    }

    (severity, details)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseline::ScanSettings;

    fn entry(hash: &str, mode: u32) -> FileEntry {
        FileEntry {
            size: 3,
            mode,
            uid: 1000,
            gid: 1000,
            mtime: 1,
            sha256: Some(hash.to_string()),
            link_target: None,
            error: None,
        }
    }

    fn baseline(entries: BTreeMap<String, FileEntry>) -> Baseline {
        Baseline {
            version: Baseline::VERSION,
            created_at: "2026-12-08T00:00:00Z".into(),
            settings: ScanSettings {
                roots: vec!["/tmp/demo".into()],
                excludes: Vec::new(),
                max_size_mb: 0,
                follow_links: false,
            },
            entries,
            skipped: Vec::new(),
        }
    }

    #[test]
    fn detects_modified_new_and_deleted() {
        let old = BTreeMap::from([
            ("/a".to_string(), entry("1111", 0o644)),
            ("/b".to_string(), entry("2222", 0o644)),
        ]);
        let current = BTreeMap::from([
            ("/a".to_string(), entry("9999", 0o644)),
            ("/c".to_string(), entry("3333", 0o644)),
        ]);
        let changes = compare(&baseline(old), &current);
        assert_eq!(changes.len(), 3);
        assert!(
            changes
                .iter()
                .any(|c| c.kind == ChangeKind::Modified && c.severity == "high")
        );
        assert!(
            changes
                .iter()
                .any(|c| c.kind == ChangeKind::New && c.path == "/c")
        );
        assert!(
            changes
                .iter()
                .any(|c| c.kind == ChangeKind::Deleted && c.path == "/b")
        );
    }

    #[test]
    fn permission_change_is_high() {
        let old = BTreeMap::from([("/a".to_string(), entry("1111", 0o644))]);
        let current = BTreeMap::from([("/a".to_string(), entry("1111", 0o600))]);
        let changes = compare(&baseline(old), &current);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].severity, "high");
        assert!(changes[0].details.iter().any(|d| d.contains("permisos")));
    }

    #[test]
    fn mtime_only_is_low() {
        let mut changed = entry("1111", 0o644);
        changed.mtime = 42;
        let changes = compare(
            &baseline(BTreeMap::from([("/a".to_string(), entry("1111", 0o644))])),
            &BTreeMap::from([("/a".to_string(), changed)]),
        );
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].severity, "low");
    }
}

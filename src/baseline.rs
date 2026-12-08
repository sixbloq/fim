//! Baseline database: what the filesystem looked like when it was trusted.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// How and where the baseline was scanned.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanSettings {
    pub roots: Vec<String>,
    #[serde(default)]
    pub excludes: Vec<String>,
    #[serde(default)]
    pub max_size_mb: u64,
    #[serde(default)]
    pub follow_links: bool,
}

/// The recorded state of a single path.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    pub size: u64,
    #[serde(default)]
    pub mode: u32,
    #[serde(default)]
    pub uid: u32,
    #[serde(default)]
    pub gid: u32,
    #[serde(default)]
    pub mtime: i64,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub link_target: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub version: u32,
    pub created_at: String,
    pub settings: ScanSettings,
    pub entries: BTreeMap<String, FileEntry>,
    #[serde(default)]
    pub skipped: Vec<String>,
}

impl Baseline {
    pub const VERSION: u32 = 1;

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("no se pudo leer la línea base {}", path.display()))?;
        let baseline: Baseline = serde_json::from_str(&text)
            .with_context(|| format!("JSON inválido en {}", path.display()))?;
        if baseline.version != Self::VERSION {
            anyhow::bail!(
                "versión de línea base no soportada: {} (esperada {})",
                baseline.version,
                Self::VERSION
            );
        }
        Ok(baseline)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, json + "\n")
            .with_context(|| format!("no se pudo escribir {}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Baseline {
        Baseline {
            version: Baseline::VERSION,
            created_at: "2026-12-08T00:00:00Z".into(),
            settings: ScanSettings {
                roots: vec!["/tmp/demo".into()],
                excludes: vec!["node_modules".into()],
                max_size_mb: 0,
                follow_links: false,
            },
            entries: BTreeMap::from([(
                "/tmp/demo/a.txt".to_string(),
                FileEntry {
                    size: 3,
                    mode: 0o644,
                    uid: 1000,
                    gid: 1000,
                    mtime: 1,
                    sha256: Some("abc".into()),
                    link_target: None,
                    error: None,
                },
            )]),
            skipped: Vec::new(),
        }
    }

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("baseline.json");
        let baseline = sample();
        baseline.save(&path).unwrap();
        let loaded = Baseline::load(&path).unwrap();
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.settings.roots, vec!["/tmp/demo".to_string()]);
    }

    #[test]
    fn rejects_unknown_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("baseline.json");
        let mut baseline = sample();
        baseline.version = 99;
        std::fs::write(&path, serde_json::to_string(&baseline).unwrap()).unwrap();
        assert!(Baseline::load(&path).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn baseline_file_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("baseline.json");
        sample().save(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

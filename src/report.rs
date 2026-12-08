//! Human and JSON reports.

use std::path::Path;

use serde_json::json;

use crate::baseline::Baseline;
use crate::compare::{Change, ChangeKind, severity_rank};

pub fn label(severity: &str) -> &'static str {
    match severity {
        "high" => "ALTO",
        "medium" => "MEDIO",
        _ => "BAJO",
    }
}

pub fn print_report(
    baseline_path: &Path,
    baseline: &Baseline,
    changes: &[Change],
    current_count: usize,
    min_severity: &str,
) {
    println!("FIM: comprobación de integridad");
    println!(
        "Línea base: {} (creada {})",
        baseline_path.display(),
        baseline.created_at
    );
    println!("Raíces: {}", baseline.settings.roots.join(", "));
    println!(
        "Entradas: {} en línea base | {} actuales",
        baseline.entries.len(),
        current_count
    );
    println!();

    let threshold = severity_rank(min_severity);
    let visible: Vec<&Change> = changes
        .iter()
        .filter(|change| severity_rank(change.severity) >= threshold)
        .collect();
    if visible.is_empty() {
        println!("Sin cambios detectados.");
    } else {
        for change in &visible {
            println!(
                "[{:<6}] {:<11} {}",
                label(change.severity),
                change.kind.label(),
                change.path
            );
            for detail in &change.details {
                println!("           {detail}");
            }
        }
        println!();
    }

    let high = changes.iter().filter(|c| c.severity == "high").count();
    let medium = changes.iter().filter(|c| c.severity == "medium").count();
    let low = changes.iter().filter(|c| c.severity == "low").count();
    let changed_current = changes
        .iter()
        .filter(|c| c.kind != ChangeKind::Deleted)
        .count();
    let unchanged = current_count.saturating_sub(changed_current);
    println!("Resumen: {high} altos, {medium} medios, {low} bajos | {unchanged} sin cambios");
    if changes.is_empty() {
        println!("Resultado: integridad OK.");
    } else {
        println!("Resultado: se detectaron cambios.");
    }
}

pub fn to_json(
    baseline_path: &Path,
    baseline: &Baseline,
    changes: &[Change],
    current_count: usize,
) -> serde_json::Value {
    json!({
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "baseline": baseline_path.to_string_lossy(),
        "baseline_created_at": baseline.created_at,
        "roots": baseline.settings.roots,
        "entries_in_baseline": baseline.entries.len(),
        "entries_current": current_count,
        "summary": {
            "high": changes.iter().filter(|c| c.severity == "high").count(),
            "medium": changes.iter().filter(|c| c.severity == "medium").count(),
            "low": changes.iter().filter(|c| c.severity == "low").count(),
        },
        "changes": changes
            .iter()
            .map(|change| json!({
                "path": change.path,
                "kind": change.kind.code(),
                "severity": change.severity,
                "details": change.details,
                "old": change.old,
                "new": change.new,
            }))
            .collect::<Vec<_>>(),
    })
}

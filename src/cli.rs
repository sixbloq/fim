//! Command-line interface and command implementations.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

use crate::baseline::{Baseline, ScanSettings};
use crate::compare;
use crate::report;
use crate::scanner;

const DEFAULT_BASELINE: &str = "fim-baseline.json";

#[derive(Debug, Parser)]
#[command(
    name = "fim",
    version,
    about = "Monitor de integridad de archivos: línea base SHA-256, detección de cambios y vigilancia",
    long_about = None
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Crea la línea base inicial de una o varias rutas
    Init(InitArgs),
    /// Compara el estado actual con la línea base
    Check(CheckArgs),
    /// Actualiza la línea base aceptando el estado actual
    Update(UpdateArgs),
    /// Vigila cambios continuamente
    Watch(WatchArgs),
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// Rutas a vigilar
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Archivo de línea base
    #[arg(long, default_value = DEFAULT_BASELINE)]
    pub baseline: PathBuf,
    /// Patrón extra a excluir (repetible)
    #[arg(long = "exclude")]
    pub excludes: Vec<String>,
    /// No hashear archivos mayores de N MB (0 = sin límite)
    #[arg(long, default_value_t = 0)]
    pub max_size_mb: u64,
    /// Seguir enlaces simbólicos
    #[arg(long)]
    pub follow_links: bool,
}

#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Archivo de línea base
    #[arg(long, default_value = DEFAULT_BASELINE)]
    pub baseline: PathBuf,
    /// Guardar el informe en JSON
    #[arg(long)]
    pub json: Option<PathBuf>,
    /// Gravedad mínima mostrada
    #[arg(long, value_parser = ["low", "medium", "high"], default_value = "low")]
    pub min_severity: String,
}

#[derive(Debug, Args)]
pub struct UpdateArgs {
    /// Archivo de línea base
    #[arg(long, default_value = DEFAULT_BASELINE)]
    pub baseline: PathBuf,
    /// No pedir confirmación
    #[arg(short, long)]
    pub yes: bool,
}

#[derive(Debug, Args)]
pub struct WatchArgs {
    /// Archivo de línea base
    #[arg(long, default_value = DEFAULT_BASELINE)]
    pub baseline: PathBuf,
    /// Segundos entre comprobaciones
    #[arg(long, default_value_t = 10)]
    pub interval: u64,
}

pub fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Init(args) => init(args),
        Command::Check(args) => check(&args),
        Command::Update(args) => update(args),
        Command::Watch(args) => watch(args),
    }
}

fn init(args: InitArgs) -> Result<ExitCode> {
    let mut roots = Vec::new();
    for path in &args.paths {
        if !path.exists() {
            anyhow::bail!("la ruta {} no existe", path.display());
        }
        let canonical = std::fs::canonicalize(path)
            .with_context(|| format!("no se pudo resolver {}", path.display()))?;
        roots.push(canonical.to_string_lossy().to_string());
    }

    let settings = ScanSettings {
        roots,
        excludes: args.excludes,
        max_size_mb: args.max_size_mb,
        follow_links: args.follow_links,
    };
    let outcome = scanner::scan(&settings)?;
    let baseline = Baseline {
        version: Baseline::VERSION,
        created_at: chrono::Utc::now().to_rfc3339(),
        settings,
        entries: outcome.entries,
        skipped: outcome.skipped,
    };
    baseline.save(&args.baseline)?;

    println!("Línea base creada: {}", args.baseline.display());
    println!("Raíces: {}", baseline.settings.roots.join(", "));
    println!(
        "Archivos: {} | omitidos: {}",
        baseline.entries.len(),
        baseline.skipped.len()
    );
    Ok(ExitCode::SUCCESS)
}

fn scan_settings(baseline: &Baseline, baseline_path: &PathBuf) -> ScanSettings {
    let mut settings = baseline.settings.clone();
    if let Ok(absolute) = std::path::absolute(baseline_path) {
        settings
            .excludes
            .push(absolute.to_string_lossy().to_string());
    }
    settings
}

fn check(args: &CheckArgs) -> Result<ExitCode> {
    let baseline = Baseline::load(&args.baseline)?;
    let outcome = scanner::scan(&scan_settings(&baseline, &args.baseline))?;
    let changes = compare::compare(&baseline, &outcome.entries);
    report::print_report(
        &args.baseline,
        &baseline,
        &changes,
        outcome.entries.len(),
        &args.min_severity,
    );
    if let Some(json_path) = &args.json {
        let payload = report::to_json(&args.baseline, &baseline, &changes, outcome.entries.len());
        std::fs::write(json_path, serde_json::to_string_pretty(&payload)? + "\n")?;
        println!("Informe JSON guardado en {}", json_path.display());
    }
    Ok(if changes.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn update(args: UpdateArgs) -> Result<ExitCode> {
    let baseline = Baseline::load(&args.baseline)?;
    if !args.yes
        && !confirm(&format!(
            "¿Sobrescribir la línea base {} con el estado actual?",
            args.baseline.display()
        ))?
    {
        println!("Cancelado.");
        return Ok(ExitCode::SUCCESS);
    }
    let outcome = scanner::scan(&scan_settings(&baseline, &args.baseline))?;
    let updated = Baseline {
        version: Baseline::VERSION,
        created_at: chrono::Utc::now().to_rfc3339(),
        settings: baseline.settings,
        entries: outcome.entries,
        skipped: outcome.skipped,
    };
    updated.save(&args.baseline)?;
    println!(
        "Línea base actualizada: {} ({} archivos)",
        args.baseline.display(),
        updated.entries.len()
    );
    Ok(ExitCode::SUCCESS)
}

fn watch(args: WatchArgs) -> Result<ExitCode> {
    let baseline = Baseline::load(&args.baseline)?;
    let settings = scan_settings(&baseline, &args.baseline);
    loop {
        let outcome = scanner::scan(&settings)?;
        let changes = compare::compare(&baseline, &outcome.entries);
        let now = chrono::Local::now().format("%H:%M:%S");
        if changes.is_empty() {
            println!("[{now}] sin cambios ({} archivos)", outcome.entries.len());
        } else {
            println!("[{now}] {} cambio(s):", changes.len());
            for change in &changes {
                println!(
                    "  [{:<6}] {:<11} {}",
                    report::label(change.severity),
                    change.kind.label(),
                    change.path
                );
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(args.interval.max(1)));
    }
}

fn confirm(prompt: &str) -> Result<bool> {
    print!("{prompt} [s/N]: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(matches!(
        line.trim().to_lowercase().as_str(),
        "s" | "si" | "sí" | "y" | "yes"
    ))
}

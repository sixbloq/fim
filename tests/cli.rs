use std::path::Path;
use std::process::{Command, Output};

fn fim(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fim"))
        .args(args)
        .output()
        .expect("no se pudo ejecutar fim")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn init(dir: &Path, baseline: &Path) {
    let output = fim(&[
        "init",
        dir.to_str().unwrap(),
        "--baseline",
        baseline.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn clean_check_after_init() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "hola").unwrap();
    let baseline = dir.path().join("baseline.json");
    init(dir.path(), &baseline);

    let output = fim(&["check", "--baseline", baseline.to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("integridad OK"));
}

#[test]
fn detects_modified_new_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("mod.txt"), "hola").unwrap();
    std::fs::write(dir.path().join("del.txt"), "borrar").unwrap();
    let baseline = dir.path().join("baseline.json");
    init(dir.path(), &baseline);

    std::fs::write(dir.path().join("mod.txt"), "adios!").unwrap();
    std::fs::write(dir.path().join("new.txt"), "nuevo").unwrap();
    std::fs::remove_file(dir.path().join("del.txt")).unwrap();

    let output = fim(&["check", "--baseline", baseline.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(text.contains("MODIFICADO"));
    assert!(text.contains("NUEVO"));
    assert!(text.contains("BORRADO"));
    assert!(text.contains("se detectaron cambios"));
}

#[cfg(unix)]
#[test]
fn detects_permission_change() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("key.txt");
    std::fs::write(&file, "secreto").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let baseline = dir.path().join("baseline.json");
    init(dir.path(), &baseline);

    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let output = fim(&["check", "--baseline", baseline.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("permisos"));
}

#[test]
fn update_accepts_current_state() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "hola").unwrap();
    let baseline = dir.path().join("baseline.json");
    init(dir.path(), &baseline);

    std::fs::write(dir.path().join("a.txt"), "cambiado").unwrap();
    let update = fim(&["update", "--baseline", baseline.to_str().unwrap(), "--yes"]);
    assert!(update.status.success(), "{}", stderr(&update));

    let output = fim(&["check", "--baseline", baseline.to_str().unwrap()]);
    assert!(output.status.success());
}

#[test]
fn json_report_is_written() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "hola").unwrap();
    let baseline = dir.path().join("baseline.json");
    let json = dir.path().join("report.json");
    init(dir.path(), &baseline);
    std::fs::write(dir.path().join("b.txt"), "nuevo").unwrap();

    let output = fim(&[
        "check",
        "--baseline",
        baseline.to_str().unwrap(),
        "--json",
        json.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    let payload = std::fs::read_to_string(&json).unwrap();
    assert!(payload.contains("\"changes\""));
    assert!(payload.contains("\"kind\": \"new\""));
}

#[test]
fn init_with_missing_path_fails() {
    let dir = tempfile::tempdir().unwrap();
    let baseline = dir.path().join("baseline.json");
    let output = fim(&[
        "init",
        dir.path().join("no-existe").to_str().unwrap(),
        "--baseline",
        baseline.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("no existe"));
}

#[test]
fn excludes_are_respected() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();
    std::fs::write(dir.path().join("node_modules/pkg/index.js"), "x").unwrap();
    std::fs::write(dir.path().join("main.rs"), "fn main() {}").unwrap();
    let baseline = dir.path().join("baseline.json");
    init(dir.path(), &baseline);

    let payload = std::fs::read_to_string(&baseline).unwrap();
    assert!(payload.contains("main.rs"));
    assert!(!payload.contains("node_modules"));
}

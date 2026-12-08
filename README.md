# FIM — File Integrity Monitor

**English** | [Español](README.es.md)

[![CI](https://github.com/sixbloq/fim/actions/workflows/ci.yml/badge.svg)](https://github.com/sixbloq/fim/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/rust-1.85%2B-orange)
![Platforms](https://img.shields.io/badge/platform-linux%20%7C%20macos%20%7C%20windows-lightgrey)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

A fast file integrity monitor written in Rust. It records a trusted baseline
of your files (SHA-256, size, permissions, owner, mtime, symlink targets) and
later tells you exactly what changed: modified, new or deleted files, plus
permission or ownership changes.

It is the classic "did someone touch my files?" tool, useful for:

- Detecting tampering in configs, binaries or web roots.
- Checking a machine after an incident.
- Watching a directory continuously while you work.

## Features

- **JSON baseline** with per-file SHA-256, size, permissions, owner and mtime.
- **Parallel hashing** with rayon: fast on big trees.
- **Precise diff**: content, size, permissions, owner and symlink target
  changes are reported separately.
- **Severity levels**: high (content/permissions/owner), medium (new/deleted),
  low (mtime only).
- **Continuous watch mode** (`fim watch`).
- **JSON reports** for automation.
- **Sensible excludes** (`.git`, `node_modules`, caches...) plus your own
  patterns; virtual filesystems are skipped when scanning `/`.
- **Protected baseline** (`0600` on Unix).
- **Exit codes** ready for cron/CI: `0` clean, `1` changes, `2` error.
- Cross-platform code (Linux is the tested platform).

## Installation

Requires Rust 1.85+.

```bash
git clone https://github.com/sixbloq/fim.git
cd fim
cargo build --release
install -m755 target/release/fim ~/.local/bin/fim
```

Or `cargo install --path .`.

## Quick start

```bash
# 1. Create a baseline of the paths you trust
fim init /etc/ssh /etc/nginx --baseline nginx-baseline.json

# 2. Later, compare the current state with it
fim check --baseline nginx-baseline.json

# 3. Save the report as JSON
fim check --baseline nginx-baseline.json --json report.json

# 4. Accept legitimate changes
fim update --baseline nginx-baseline.json --yes

# 5. Watch continuously (every 30 seconds)
fim watch --baseline nginx-baseline.json --interval 30
```

### Sample output

```
FIM: comprobación de integridad
Línea base: fim-baseline.json (creada 2026-12-08T09:16:50+00:00)
Raíces: /tmp/opencode/fim-demo
Entradas: 3 en línea base | 3 actuales

[ALTO  ] MODIFICADO  /tmp/opencode/fim-demo/config/app.conf
           contenido (sha256)
           permisos 644 -> 600
[MEDIO ] BORRADO     /tmp/opencode/fim-demo/.env
           archivo eliminado
[MEDIO ] NUEVO       /tmp/opencode/fim-demo/bin/nuevo.sh
           archivo nuevo

Resumen: 1 altos, 2 medios, 0 bajos | 1 sin cambios
Resultado: se detectaron cambios.
```

CLI messages are currently in Spanish.

## Commands

| Command | Description |
| --- | --- |
| `fim init <PATH...>` | Create the baseline of one or more paths |
| `fim check` | Compare the current state with the baseline |
| `fim update` | Overwrite the baseline with the current state |
| `fim watch` | Check continuously every N seconds |

### Options

`init`: `--baseline FILE`, `--exclude PATTERN` (repeatable), `--max-size-mb N`,
`--follow-links`.

`check`: `--baseline FILE`, `--json FILE`, `--min-severity low|medium|high`.

`update`: `--baseline FILE`, `--yes`.

`watch`: `--baseline FILE`, `--interval SECONDS` (default 10).

The baseline defaults to `fim-baseline.json` in the current directory.

## How it works

1. `init` walks the given roots, hashes every regular file with SHA-256 and
   stores the metadata in a JSON baseline.
2. `check` re-scans the same roots and compares entry by entry.
3. A change in the hash, permissions, owner or symlink target is **high**; a
   new or deleted file is **medium**; only an mtime change is **low**.

Exclusion patterns: a pattern containing `/` matches as a path substring;
otherwise it matches any path component (e.g. `node_modules`).

## Automating with cron

```cron
# Every hour, keep a log of changes under /etc
0 * * * * /usr/local/bin/fim check --baseline /var/lib/fim/etc.json >> /var/log/fim.log 2>&1
```

The exit code `1` lets you alert only when something changed.

## Security notes

- The baseline tells you what is trusted: keep it outside the monitored
  directory or on read-only media. An attacker who can edit the baseline can
  hide changes.
- Run as root (or with the right permissions) to hash every file; otherwise
  unreadable files are recorded with an error field.
- SHA-256 detects content changes, not malicious content by itself: pair it
  with reviews and backups.
- The baseline contains file paths and hashes, not file contents, but it may
  still reveal sensitive names: protect it (`0600`).

## Limitations

- Tracks files and symlinks, not directories.
- No ACLs or extended attributes (only mode, uid and gid).
- `watch` polls; it does not use inotify/fanotify.
- The baseline is not signed (see the security notes).
- Following symlinks can escape the scanned roots.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Project layout:

```
src/
├── main.rs      # entry point
├── cli.rs       # clap commands and dispatch
├── baseline.rs  # baseline model and persistence
├── scanner.rs   # walking, hashing and metadata
├── compare.rs   # baseline vs current diff
└── report.rs    # text and JSON reports
tests/
└── cli.rs       # end-to-end tests
```

## Legal notice

Use it only on systems you own or administer.

## License

MIT. See [LICENSE](LICENSE).

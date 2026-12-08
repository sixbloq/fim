# FIM — Monitor de Integridad de Archivos

**Español** | [English](README.md)

[![CI](https://github.com/sixbloq/fim/actions/workflows/ci.yml/badge.svg)](https://github.com/sixbloq/fim/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/rust-1.85%2B-orange)
![Platforms](https://img.shields.io/badge/plataformas-linux%20%7C%20macos%20%7C%20windows-lightgrey)
[![License: MIT](https://img.shields.io/badge/licencia-MIT-yellow.svg)](LICENSE)

Monitor de integridad de archivos rápido, escrito en Rust. Registra una línea
base de confianza de tus archivos (SHA-256, tamaño, permisos, propietario,
mtime y destino de enlaces) y después te dice exactamente qué cambió: archivos
modificados, nuevos o borrados, además de cambios de permisos o propietario.

Es la herramienta clásica de "¿alguien tocó mis archivos?", útil para:

- Detectar manipulación en configuraciones, binarios o raíces web.
- Revisar una máquina tras un incidente.
- Vigilar un directorio en tiempo real mientras trabajas.

## Características

- **Línea base JSON** con SHA-256, tamaño, permisos, propietario y mtime por archivo.
- **Hashing en paralelo** con rayon: rápido en árboles grandes.
- **Diff preciso**: contenido, tamaño, permisos, propietario y destino de enlaces
  se informan por separado.
- **Niveles de gravedad**: alto (contenido/permisos/propietario), medio
  (nuevo/borrado) y bajo (solo mtime).
- **Modo vigilancia continua** (`fim watch`).
- **Informes JSON** para automatizar.
- **Exclusiones sensatas** (`.git`, `node_modules`, cachés...) más tus propios
  patrones; los sistemas de archivos virtuales se omiten al escanear `/`.
- **Línea base protegida** (`0600` en Unix).
- **Códigos de salida** listos para cron/CI: `0` limpio, `1` cambios, `2` error.
- Código multiplataforma (Linux es la plataforma testeada).

## Instalación

Requiere Rust 1.85+.

```bash
git clone https://github.com/sixbloq/fim.git
cd fim
cargo build --release
install -m755 target/release/fim ~/.local/bin/fim
```

O `cargo install --path .`.

## Inicio rápido

```bash
# 1. Crea la línea base de las rutas que consideras de confianza
fim init /etc/ssh /etc/nginx --baseline nginx-baseline.json

# 2. Más tarde, compara el estado actual con ella
fim check --baseline nginx-baseline.json

# 3. Guarda el informe en JSON
fim check --baseline nginx-baseline.json --json report.json

# 4. Acepta cambios legítimos
fim update --baseline nginx-baseline.json --yes

# 5. Vigila continuamente (cada 30 segundos)
fim watch --baseline nginx-baseline.json --interval 30
```

### Ejemplo de salida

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

## Comandos

| Comando | Descripción |
| --- | --- |
| `fim init <RUTA...>` | Crea la línea base de una o varias rutas |
| `fim check` | Compara el estado actual con la línea base |
| `fim update` | Sobrescribe la línea base con el estado actual |
| `fim watch` | Comprueba continuamente cada N segundos |

### Opciones

`init`: `--baseline ARCHIVO`, `--exclude PATRÓN` (repetible), `--max-size-mb N`,
`--follow-links`.

`check`: `--baseline ARCHIVO`, `--json ARCHIVO`, `--min-severity low|medium|high`.

`update`: `--baseline ARCHIVO`, `--yes`.

`watch`: `--baseline ARCHIVO`, `--interval SEGUNDOS` (10 por defecto).

La línea base es `fim-baseline.json` en el directorio actual por defecto.

## Cómo funciona

1. `init` recorre las raíces indicadas, calcula el SHA-256 de cada archivo
   regular y guarda los metadatos en una línea base JSON.
2. `check` vuelve a escanear las mismas raíces y compara entrada por entrada.
3. Un cambio de hash, permisos, propietario o destino de enlace es **alto**; un
   archivo nuevo o borrado es **medio**; solo un cambio de mtime es **bajo**.

Patrones de exclusión: si el patrón contiene `/` se compara como subcadena de la
ruta; si no, se compara con cualquier componente de la ruta (p. ej.
`node_modules`).

## Automatizar con cron

```cron
# Cada hora, registra los cambios de /etc
0 * * * * /usr/local/bin/fim check --baseline /var/lib/fim/etc.json >> /var/log/fim.log 2>&1
```

El código de salida `1` permite alertar solo cuando algo cambió.

## Notas de seguridad

- La línea base define lo que es de confianza: guárdala fuera del directorio
  vigilado o en un medio de solo lectura. Un atacante que pueda editarla puede
  ocultar cambios.
- Ejecútalo como root (o con los permisos adecuados) para hashear todos los
  archivos; si no, los ilegibles quedan registrados con un campo de error.
- SHA-256 detecta cambios de contenido, no contenido malicioso por sí mismo:
  combínalo con revisiones y copias de seguridad.
- La línea base contiene rutas y hashes, no contenidos, pero puede revelar
  nombres sensibles: protégela (`0600`).

## Limitaciones

- Rastrea archivos y enlaces, no directorios.
- Sin ACLs ni atributos extendidos (solo modo, uid y gid).
- `watch` hace polling; no usa inotify/fanotify.
- La línea base no está firmada (ver notas de seguridad).
- Seguir enlaces puede salir de las raíces escaneadas.

## Desarrollo

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Estructura del proyecto:

```
src/
├── main.rs      # punto de entrada
├── cli.rs       # comandos clap y despacho
├── baseline.rs  # modelo y persistencia de la línea base
├── scanner.rs   # recorrido, hashing y metadatos
├── compare.rs   # diff línea base vs estado actual
└── report.rs    # informes de texto y JSON
tests/
└── cli.rs       # tests end-to-end
```

## Aviso legal

Úsalo solo en sistemas que te pertenezcan o administres.

## Licencia

MIT. Ver [LICENSE](LICENSE).

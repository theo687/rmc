# rust-matrix-client

## Starten

Voraussetzung ist Rust 1.96 oder neuer (`rustup update stable`).

```powershell
cargo run --release -p rmc-desktop            # echter Server
cargo run --release -p rmc-desktop -- --demo  # Testdaten, inkl. 10.000 Nachrichten
```

Unter Linux braucht der Build zusätzlich Systempakete (Ubuntu 24.04):

```sh
sudo apt-get install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig-dev
```

## Fertige Programme

Build-Läufe und Releases liefern die Programme einzeln, ohne Archiv: `rmc-desktop-…` ist die App, `rmc-cli-…` das Kommandozeilenwerkzeug. Unter Linux nach dem Herunterladen einmal ausführbar machen:

```sh
chmod +x rmc-desktop-linux-x86_64
```

## Release erstellen

Das Release baut nichts neu, sondern übernimmt die Programme aus dem Build-Lauf nach dem Merge auf `main`.

Auf GitHub unter **Actions → Release → Run workflow** starten. Ohne Angabe heißt der Tag wie die Version in `Cargo.toml`, z. B. `v0.1.0`. Alternativ einen Tag `v*` auf einen bereits gebauten Commit von `main` pushen.

Die Build-Artefakte bleiben 30 Tage erhalten. Danach den Build-Lauf auf `main` neu starten.

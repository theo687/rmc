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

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

## Widgets

Der Knopf „Widgets“ in der Kopfzeile eines Raums listet die Widgets des Raums
(wie in Element). Wer Raumdaten ändern darf, kann dort welche hinzufügen und
entfernen. Adressen müssen mit `https://` beginnen.

Eingebettet im Fenster laufen Widgets nur unter Windows (WebView2, bei
Windows 11 schon dabei). Unter Linux öffnet der Client sie im Browser, dort ohne
Verbindung zum Raum. Noch nicht unterstützt: Sticker-Auswahl und Element Call.

## Fertige Programme

Unter Windows reicht `rmc-setup-windows-x86_64.exe`: Der Installer richtet die App für den angemeldeten Benutzer ein (ohne Administratorrechte), mit Startmenüeintrag und Deinstallation. Ein späterer Installer aktualisiert die vorhandene Installation. Anmeldung und Einstellungen bleiben beim Deinstallieren erhalten. Da der Installer nicht signiert ist, meldet sich Windows SmartScreen: „Weitere Informationen“ → „Trotzdem ausführen“.

## Updates

Die App sucht beim Start nach einem neueren Release (abschaltbar unter Einstellungen → Updates). „Vorabversionen erhalten“ bietet auch Pre-Releases an. Eine per Installer eingerichtete App lädt den Installer, prüft die SHA-256-Prüfsumme, installiert und startet neu. Bei einzeln heruntergeladenen Programmen öffnet sie die Release-Seite.

Beim Veröffentlichen (Actions → Release → Run workflow) entsteht eine Vorabversion mit dem Tag `vX.Y.Z-pre.<Laufnummer>`. Mit dem Haken „stable“ entsteht das stabile Release `vX.Y.Z`; danach die Version in `Cargo.toml` erhöhen.

## Programme

Build-Läufe und Releases liefern die Programme einzeln, ohne Archiv: `rmc-desktop-…` ist die App, `rmc-cli-…` das Kommandozeilenwerkzeug. Unter Linux nach dem Herunterladen einmal ausführbar machen:

```sh
chmod +x rmc-desktop-linux-x86_64
```

## Release erstellen

Das Release baut nichts neu, sondern übernimmt die Programme aus dem Build-Lauf nach dem Merge auf `main`.

Auf GitHub unter **Actions → Release → Run workflow** starten (Vorabversion oder „stable“, siehe [Updates](#updates)). Alternativ einen Tag `v*` auf einen bereits gebauten Commit von `main` pushen; mit Zusatz wie `v0.2.0-beta` gilt er als Vorabversion.

Die Build-Artefakte bleiben 30 Tage erhalten. Danach den Build-Lauf auf `main` neu starten.

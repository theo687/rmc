# rmc-cli

Headless-Testwerkzeug für `rmc-core`.

```powershell
cargo run -p rmc-cli -- --data-dir .rmc-data
```

Danach z. B. `login https://matrix.example.org benutzer`, `rooms`, `open 0`,
`send Hallo`. `quit` beendet, `restore` lädt beim nächsten Start die Sitzung.

Das Passwort wird abgefragt oder aus `RMC_PASSWORD` gelesen.

Zugriffstoken und Store-Passwort liegen im Anmeldeinformationsspeicher des
Betriebssystems (Windows: Credential Manager, Linux: Secret Service), der
SDK-Store ist damit verschlüsselt. In Containern ohne Schlüsselspeicher legt
`RMC_INSECURE_SECRETS=1` die Geheimnisse im Klartext in `<data-dir>` ab.

Verschlüsselung: `backup` richtet das Schlüssel-Backup ein und zeigt einmalig den
Wiederherstellungsschlüssel. Ein neues Gerät wird entweder mit `verify` (auf dem
alten Gerät `accept`, dann auf beiden `match`) oder mit `recover` freigeschaltet.

## Lokaler Testserver

```sh
docker run --rm --name tuwunel-test -p 127.0.0.1:8008:8008 \
  -e TUWUNEL_SERVER_NAME=localhost -e TUWUNEL_DATABASE_PATH=/var/lib/tuwunel \
  -e TUWUNEL_ADDRESS=0.0.0.0 -e TUWUNEL_ALLOW_REGISTRATION=true \
  -e TUWUNEL_REGISTRATION_TOKEN=testtoken -e TUWUNEL_ALLOW_FEDERATION=false \
  jevolk/tuwunel:latest
```

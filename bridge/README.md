# claude-matrix-bridge

Kleiner MCP-Server, über den Claude dir per Matrix schreibt und deine Antworten liest.

| Werkzeug | Zweck |
|---|---|
| `send_message` | Nachricht (Markdown) in den gemeinsamen Raum |
| `read_messages` | deine Nachrichten lesen, optional ab `after_event_id` |

## Einrichtung auf dem Pi

**1. Tailscale vorbereiten** (Admin Console): MagicDNS und HTTPS müssen aktiv sein, und die
Policy muss Funnel erlauben:

```json
"nodeAttrs": [{ "target": ["autogroup:member"], "attr": ["funnel"] }]
```

Dann einen reusable Auth-Key erzeugen (ohne Tags).

**2. Bot-Account anlegen** (Container-Name deines Synapse und Pfad zur Config ggf. anpassen):

```bash
docker exec -it synapse register_new_matrix_user -c /data/homeserver.yaml \
  -u claude --no-admin http://localhost:8008
```

**3. Stack starten:**

```bash
git clone https://github.com/theo687/rust-matrix-client.git
cd rust-matrix-client/bridge
cp .env.example .env && chmod 600 .env && nano .env
mkdir -p /home/theo/claude-matrix-bridge/tailscale
docker compose version          # muss >= 2.23 sein
docker compose up -d --build    # der erste Rust-Build dauert auf dem Pi einige Minuten
docker compose logs -f claude-matrix-bridge
```

Danach in der Admin Console beim Node `claude-matrix-bridge` die Key-Expiry deaktivieren und in
Element die Einladung in den Raum **Claude** annehmen.

**4. Von außen testen** (Handy im Mobilfunk, Tailscale aus):
`https://claude-matrix-bridge.whale-wezen.ts.net/healthz` zeigt `ok`.
Das öffentliche DNS kann beim ersten Mal bis zu 10 Minuten brauchen.

**5. In Claude eintragen:** <https://claude.ai/customize/connectors> → *Add* →
*Add custom connector*

- URL: `https://claude-matrix-bridge.whale-wezen.ts.net/mcp`
- Sign-in method: **API key**, Send as **Authorization: Bearer**, Wert = `BRIDGE_API_KEY`
- Bei beiden Werkzeugen die Berechtigung auf dauerhaft erlauben stellen

## Grenzen

- **Keine Ende-zu-Ende-Verschlüsselung.** Der Raum ist bewusst unverschlüsselt. Schaltest du die
  Verschlüsselung ein, kann die Bridge ihn nicht mehr nutzen.
- **Antworten wecken Claude nicht.** Claude sieht sie erst beim nächsten Aufruf von `read_messages`.
- **Freigabe-Abfragen** bleiben in der Claude-App.

## Sicherheit

- Die URL ist öffentlich, und der Hostname taucht in den öffentlichen Zertifikatslogs auf.
  Ohne gültigen Schlüssel gibt es nur `401` (einzige Ausnahme: `/healthz`).
- Die Bridge gibt Claude ausschließlich Nachrichten von `MATRIX_OWNER_ID` weiter.
- Der Node `claude-matrix-bridge` ist ein normales Mitglied deines Tailnets. Mit der
  Standard-Policy (alles darf alles) könnte jemand, der den Container übernimmt, auch deine anderen
  Geräte erreichen. Wer das begrenzen will, schränkt den Node in der Tailscale-Policy auf den
  Synapse-Host (Port 443) ein.
- Schlüssel wechseln: neuen Wert in `.env`, `docker compose up -d`, Connector in Claude aktualisieren.

## Fehlersuche

| Symptom | Ursache |
|---|---|
| Log: `Login am Homeserver fehlgeschlagen` | Passwort falsch, oder der Sidecar erreicht Synapse nicht (Tailscale-Policy) |
| `403` auf `/mcp` | Node heißt z.B. `claude-matrix-bridge-1`: alten Node in der Admin Console löschen |
| `/healthz` von außen nicht erreichbar | Funnel in der Policy nicht erlaubt, oder DNS noch nicht verteilt |
| Sidecar startet nicht | `sudo modprobe tun` |
| Bridge ohne Netz, nachdem der Sidecar neu erstellt wurde | `docker compose up -d --force-recreate` |

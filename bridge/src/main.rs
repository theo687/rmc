//! MCP-Server, über den Claude Nachrichten in genau einen Matrix-Raum schreibt
//! und die Antworten genau einer Person liest.

mod matrix;

use std::{env, sync::Arc};

use anyhow::{Context, Result, ensure};
use axum::{
    Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::Response,
    routing::get,
};
use rmcp::{
    ServerHandler,
    handler::server::wrapper::Parameters,
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};

use matrix::Matrix;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct SendParams {
    /// Nachrichtentext, Markdown ist erlaubt.
    text: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ReadParams {
    /// Nur Nachrichten liefern, die nach diesem Event kamen (event_id aus einem früheren Aufruf).
    after_event_id: Option<String>,
    /// Höchstzahl der Nachrichten (Standard 20, maximal 50).
    limit: Option<u32>,
}

#[derive(Clone)]
struct Bridge {
    matrix: Arc<Matrix>,
}

#[tool_router]
impl Bridge {
    #[tool(
        description = "Sendet eine Matrix-Nachricht an den Besitzer dieser Bridge. Gibt die event_id zurück."
    )]
    async fn send_message(&self, Parameters(p): Parameters<SendParams>) -> Result<String, String> {
        if p.text.trim().is_empty() {
            return Err("Der Text ist leer.".into());
        }
        self.matrix
            .send(&p.text)
            .await
            .map_err(|e| format!("{e:#}"))
    }

    #[tool(
        description = "Liest die Nachrichten des Besitzers aus dem gemeinsamen Matrix-Raum, älteste zuerst, als JSON."
    )]
    async fn read_messages(&self, Parameters(p): Parameters<ReadParams>) -> Result<String, String> {
        let limit = p.limit.unwrap_or(20).clamp(1, 50) as usize;
        let messages = self
            .matrix
            .read(p.after_event_id.as_deref(), limit)
            .await
            .map_err(|e| format!("{e:#}"))?;
        serde_json::to_string(&messages).map_err(|e| e.to_string())
    }
}

#[tool_handler(
    instructions = "Benachrichtigungskanal zum Besitzer über Matrix. Sparsam senden: Ergebnisse, Rückfragen, Blocker."
)]
impl ServerHandler for Bridge {}

/// Vergleich ohne frühen Abbruch, damit die Antwortzeit nichts über den Schlüssel verrät.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn require_key(
    State(key): State<Arc<str>>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    match token {
        Some(t) if same_secret(t.as_bytes(), key.as_bytes()) => Ok(next.run(req).await),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

fn required(name: &str) -> Result<String> {
    env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .with_context(|| format!("Umgebungsvariable {name} fehlt"))
}

/// Healthcheck ohne wget/curl: das Binary fragt sich selbst.
async fn healthcheck(listen: &str) -> Result<()> {
    let port = listen.rsplit(':').next().context("LISTEN ohne Port")?;
    reqwest::get(format!("http://127.0.0.1:{port}/healthz"))
        .await?
        .error_for_status()?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let listen = env::var("LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck(&listen).await;
    }

    let api_key: Arc<str> = required("BRIDGE_API_KEY")?.into();
    ensure!(
        api_key.len() >= 32,
        "BRIDGE_API_KEY muss mindestens 32 Zeichen haben (openssl rand -hex 32)"
    );
    let public_host = required("PUBLIC_HOSTNAME")?;

    let matrix = Arc::new(
        Matrix::connect(
            &required("MATRIX_HOMESERVER")?,
            &required("MATRIX_BOT_USER")?,
            &required("MATRIX_BOT_PASSWORD")?,
            &required("MATRIX_OWNER_ID")?,
        )
        .await?,
    );

    // Zustandslos, damit ein Neustart der Bridge keine Claude-Sitzung zerreißt.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_allowed_hosts([public_host, "localhost".into(), "127.0.0.1".into()]);
    let mcp = StreamableHttpService::new(
        move || {
            Ok(Bridge {
                matrix: matrix.clone(),
            })
        },
        LocalSessionManager::default().into(),
        config,
    );

    let app = Router::new()
        .nest_service("/mcp", mcp)
        .layer(middleware::from_fn_with_state(api_key, require_key))
        // Nach dem Layer registriert, also ohne Schlüssel erreichbar.
        .route("/healthz", get(|| async { "ok" }));

    let listener = tokio::net::TcpListener::bind(&listen).await?;
    eprintln!("Bridge lauscht auf {listen}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    use tokio::signal::unix::{SignalKind, signal};
    match signal(SignalKind::terminate()) {
        Ok(mut term) => {
            tokio::select! {
                _ = term.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        }
        Err(_) => {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::same_secret;

    #[test]
    fn secret_comparison() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"abcd"));
        assert!(!same_secret(b"", b"a"));
    }
}

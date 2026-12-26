//! Kleiner Ausschnitt der Matrix Client-Server-API, bewusst ohne Ende-zu-Ende-Verschlüsselung.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use pulldown_cmark::{Event, Options, Parser, html};
use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use serde_json::{Value, json};

/// Feste Device-ID, damit nicht jeder Neustart ein weiteres Gerät anlegt.
const DEVICE_ID: &str = "CLAUDEBRIDGE";

#[derive(serde::Serialize)]
pub struct Message {
    pub event_id: String,
    /// Unix-Zeit in Millisekunden laut Homeserver.
    pub timestamp_ms: u64,
    pub text: String,
}

pub struct Matrix {
    http: Client,
    base: Url,
    token: String,
    owner: String,
    room: String,
    txn: AtomicU64,
}

impl Matrix {
    pub async fn connect(
        homeserver: &str,
        user: &str,
        password: &str,
        owner: &str,
    ) -> Result<Self> {
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        let base = Url::parse(homeserver).context("MATRIX_HOMESERVER ist keine URL")?;
        let mut matrix = Self {
            http,
            base,
            token: String::new(),
            owner: owner.to_owned(),
            room: String::new(),
            txn: AtomicU64::new(0),
        };

        let login = matrix
            .call(matrix.request(Method::POST, &["login"])?.json(&json!({
                "type": "m.login.password",
                "identifier": { "type": "m.id.user", "user": user },
                "password": password,
                "device_id": DEVICE_ID,
                "initial_device_display_name": "Claude Bridge",
            })))
            .await
            .context("Login am Homeserver fehlgeschlagen")?;
        matrix.token = str_field(&login, "access_token")?;
        let bot_id = str_field(&login, "user_id")?;
        ensure!(
            bot_id != matrix.owner,
            "Bot und Besitzer müssen verschiedene Accounts sein"
        );

        matrix.room = matrix.find_or_create_room(&bot_id).await?;
        eprintln!("Angemeldet als {bot_id}, Raum {}", matrix.room);
        Ok(matrix)
    }

    /// Baut eine Anfrage an `/_matrix/client/v3/...`; jedes Segment wird URL-kodiert.
    fn request(&self, method: Method, segments: &[&str]) -> Result<RequestBuilder> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .ok()
            .context("MATRIX_HOMESERVER taugt nicht als Basis-URL")?
            .pop_if_empty()
            .extend(["_matrix", "client", "v3"])
            .extend(segments);
        let request = self.http.request(method, url);
        Ok(if self.token.is_empty() {
            request
        } else {
            request.bearer_auth(&self.token)
        })
    }

    async fn call(&self, request: RequestBuilder) -> Result<Value> {
        let response = request.send().await?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or_default();
        if !status.is_success() {
            bail!(
                "Matrix antwortet {status}: {}",
                body["error"].as_str().unwrap_or("ohne Fehlertext")
            );
        }
        Ok(body)
    }

    /// Liefert `None`, wenn der Homeserver den Eintrag nicht kennt (404).
    async fn get_optional(&self, segments: &[&str]) -> Result<Option<Value>> {
        let response = self.request(Method::GET, segments)?.send().await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Ok(Some(response.error_for_status()?.json().await?))
    }

    /// Merkt sich den Raum im `m.direct`-Account-Data des Bots, braucht also kein Volume.
    async fn find_or_create_room(&self, bot_id: &str) -> Result<String> {
        let direct_path = ["user", bot_id, "account_data", "m.direct"];
        let mut direct = self
            .get_optional(&direct_path)
            .await?
            .unwrap_or_else(|| json!({}));

        let joined = self
            .call(self.request(Method::GET, &["joined_rooms"])?)
            .await?;
        let known = direct[&self.owner].as_array().cloned().unwrap_or_default();
        for room in known.iter().rev().filter_map(Value::as_str) {
            let is_joined = joined["joined_rooms"]
                .as_array()
                .is_some_and(|rooms| rooms.iter().any(|r| r == room));
            if !is_joined {
                continue;
            }
            let member = self
                .get_optional(&["rooms", room, "state", "m.room.member", &self.owner])
                .await?;
            if member.is_some_and(|m| m["membership"] == "join" || m["membership"] == "invite") {
                self.ensure_unencrypted(room).await?;
                return Ok(room.to_owned());
            }
        }

        let created = self
            .call(self.request(Method::POST, &["createRoom"])?.json(&json!({
                "name": "Claude",
                // trusted: der Besitzer bekommt dieselben Rechte im Raum wie der Bot.
                "preset": "trusted_private_chat",
                "is_direct": true,
                "invite": [self.owner],
            })))
            .await
            .context("Raum konnte nicht angelegt werden")?;
        let room = str_field(&created, "room_id")?;

        let mut rooms = known;
        rooms.push(json!(room));
        direct[&self.owner] = Value::Array(rooms);
        self.call(self.request(Method::PUT, &direct_path)?.json(&direct))
            .await?;
        self.ensure_unencrypted(&room).await?;
        Ok(room)
    }

    async fn ensure_unencrypted(&self, room: &str) -> Result<()> {
        let state = self
            .get_optional(&["rooms", room, "state", "m.room.encryption", ""])
            .await?;
        ensure!(
            state.is_none(),
            "Raum {room} ist verschlüsselt, die Bridge kann das nicht. \
             Raum in Element verlassen und die Bridge neu starten."
        );
        Ok(())
    }

    pub async fn send(&self, text: &str) -> Result<String> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let txn = format!("{nanos}-{}", self.txn.fetch_add(1, Ordering::Relaxed));
        // m.text statt m.notice: Notices lösen standardmäßig keine Push-Benachrichtigung aus.
        let sent = self
            .call(
                self.request(
                    Method::PUT,
                    &["rooms", &self.room, "send", "m.room.message", &txn],
                )?
                .json(&json!({
                    "msgtype": "m.text",
                    "body": text,
                    "format": "org.matrix.custom.html",
                    "formatted_body": to_html(text),
                })),
            )
            .await?;
        str_field(&sent, "event_id")
    }

    /// Die neuesten `limit` Nachrichten des Besitzers; mit `after` die ältesten ungelesenen danach.
    pub async fn read(&self, after: Option<&str>, limit: usize) -> Result<Vec<Message>> {
        // Rückwärts blättern, bis `after` erreicht ist (höchstens 500 Events).
        let mut found = Vec::new();
        let mut from: Option<String> = None;
        'pages: for _ in 0..5 {
            let mut request = self
                .request(Method::GET, &["rooms", &self.room, "messages"])?
                .query(&[("dir", "b"), ("limit", "100")]);
            if let Some(from) = &from {
                request = request.query(&[("from", from)]);
            }
            let page = self.call(request).await?;
            for event in page["chunk"].as_array().into_iter().flatten() {
                if after.is_some_and(|id| event["event_id"] == id) {
                    break 'pages;
                }
                found.extend(owner_message(event, &self.owner));
            }
            if after.is_none() && found.len() >= limit {
                break;
            }
            match page["end"].as_str() {
                Some(end) => from = Some(end.to_owned()),
                None => break,
            }
        }
        found.reverse();
        if after.is_some() {
            found.truncate(limit);
        } else {
            found.drain(..found.len().saturating_sub(limit));
        }
        Ok(found)
    }
}

/// Nur Nachrichten des Besitzers kommen durch. Alles andere im Raum erreicht Claude nie.
fn owner_message(event: &Value, owner: &str) -> Option<Message> {
    if event["sender"] != owner {
        return None;
    }
    let text = match event["type"].as_str()? {
        "m.room.message" => event["content"]["body"].as_str()?,
        // Nicht still verschlucken: sonst sähe es aus, als käme keine Antwort.
        "m.room.encrypted" => "[verschlüsselte Nachricht, für die Bridge nicht lesbar]",
        _ => return None,
    };
    Some(Message {
        event_id: event["event_id"].as_str()?.to_owned(),
        timestamp_ms: event["origin_server_ts"].as_u64()?,
        text: text.to_owned(),
    })
}

fn to_html(markdown: &str) -> String {
    // Rohes HTML im Text wird als Text angezeigt statt ausgeführt.
    let events = Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

fn str_field(value: &Value, key: &str) -> Result<String> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .with_context(|| format!("Feld {key} fehlt in der Matrix-Antwort"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_owner_messages_pass() {
        let mut event = json!({
            "type": "m.room.message", "sender": "@theo:example.org",
            "event_id": "$1", "origin_server_ts": 5, "content": { "body": "hallo" }
        });
        assert_eq!(
            owner_message(&event, "@theo:example.org").unwrap().text,
            "hallo"
        );
        event["sender"] = json!("@mallory:example.org");
        assert!(owner_message(&event, "@theo:example.org").is_none());
    }

    #[test]
    fn raw_html_is_escaped() {
        let out = to_html("**a** <img src=x>");
        assert!(out.contains("<strong>a</strong>"));
        assert!(!out.contains("<img"));
    }
}

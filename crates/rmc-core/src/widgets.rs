//! Widgets eines Raums: eingebettete Webanwendungen, wie Element sie anlegt.
//!
//! Die Liste steht in den Statusereignissen `im.vector.modular.widgets` (und
//! `m.widget`). Die Widget-API selbst übernimmt der `WidgetDriver` des SDK; die
//! Oberfläche reicht nur die JSON-Nachrichten zwischen Seite und Treiber durch.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, anyhow, bail};
use matrix_sdk::Room;
use matrix_sdk::ruma::api::client::state::get_state_events;
use matrix_sdk::ruma::events::StateEventType;
use matrix_sdk::widget::{
    Capabilities, CapabilitiesProvider, ClientProperties, WidgetDriver, WidgetDriverHandle,
    WidgetSettings,
};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::task::{AbortHandle, JoinSet};
use url::Url;

use crate::engine::{Events, emit, report};
use crate::{CoreEvent, RoomWidget};

/// Unter diesem Typ legt Element Widgets an.
const ELEMENT_TYPE: &str = "im.vector.modular.widgets";
const SPEC_TYPE: &str = "m.widget";
const CLIENT_ID: &str = "rust-matrix-client";

type Shared<T> = Arc<Mutex<T>>;

fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lässt nur `https` zu; `http` nur zum eigenen Rechner.
pub fn check_widget_url(url: &str) -> Result<(), &'static str> {
    let url = Url::parse(url.trim()).map_err(|_| "Das ist keine gültige Adresse.")?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    match url.scheme() {
        "https" if url.host_str().is_some() => Ok(()),
        "http" if local => Ok(()),
        _ => Err("Widgets brauchen eine Adresse mit https://"),
    }
}

/// Die Fähigkeiten, die ein Widget verlangt, in Worten.
fn describe(capabilities: &Capabilities) -> Vec<String> {
    let names = serde_json::to_value(capabilities).unwrap_or_default();
    names
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(describe_one)
        .collect()
}

fn describe_one(capability: &str) -> String {
    let (name, filter) = capability.split_once(':').unwrap_or((capability, ""));
    let what = match name {
        "org.matrix.msc2762.send.event" => "Nachrichten in diesem Raum senden",
        "org.matrix.msc2762.receive.event" => "Nachrichten dieses Raums lesen",
        "org.matrix.msc2762.send.state_event" => "Raumdaten ändern",
        "org.matrix.msc2762.receive.state_event" => "Raumdaten lesen",
        "org.matrix.msc3819.send.to_device" => "Nachrichten an Geräte senden",
        "org.matrix.msc3819.receive.to_device" => "Nachrichten an dein Gerät empfangen",
        "org.matrix.msc4157.send.delayed_event" => "Zeitversetzt senden",
        "org.matrix.msc4157.update_delayed_event" => "Zeitversetzte Nachrichten ändern",
        "org.matrix.msc4039.download_file" => "Dateien herunterladen",
        "io.element.requires_client" => "Nur innerhalb eines Matrix-Clients laufen",
        other => other,
    };
    if filter.is_empty() {
        what.to_owned()
    } else {
        format!("{what} ({filter})")
    }
}

/// Liest ein Widget aus einem Statusereignis. Entfernte Widgets haben einen
/// leeren Inhalt und fallen heraus.
fn parse(event: &Value) -> Option<RoomWidget> {
    let kind = event.get("type")?.as_str()?;
    if kind != ELEMENT_TYPE && kind != SPEC_TYPE {
        return None;
    }
    let id = event.get("state_key")?.as_str()?;
    let content = event.get("content")?;
    let text = |key: &str| content.get(key).and_then(Value::as_str);
    let mut url = text("url")?.to_owned();
    // Eigene Platzhalter des Widgets, z. B. `$domain` bei Jitsi. Die mit
    // `$matrix_` und `$org.matrix.` füllt das SDK.
    if let Some(data) = content.get("data").and_then(Value::as_object) {
        let mut keys: Vec<&String> = data.keys().collect();
        // Längere Namen zuerst, sonst zerlegt `$a` auch `$ab`.
        keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
        for key in keys {
            if key.starts_with("matrix_") || key.starts_with("org.") {
                continue;
            }
            let value = match &data[key] {
                Value::String(value) => value.clone(),
                Value::Number(value) => value.to_string(),
                Value::Bool(value) => value.to_string(),
                _ => continue,
            };
            let encoded: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
            url = url.replace(&format!("${key}"), &encoded.replace('+', "%20"));
        }
    }
    let kind = text("type").unwrap_or("m.custom");
    let name = text("name")
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(kind);
    let added_by = event
        .get("sender")
        .and_then(Value::as_str)
        .or_else(|| text("creatorUserId"))
        .unwrap_or_default();
    Some(RoomWidget {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: kind.to_owned(),
        url,
        added_by: added_by.to_owned(),
        wait_for_load: content
            .get("waitForIframeLoad")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    })
}

/// Holt die Widgets vom Server: der Sync liefert diese Statusereignisse nicht mit.
async fn fetch(room: &Room) -> Result<Vec<RoomWidget>> {
    let request = get_state_events::v3::Request::new(room.room_id().to_owned());
    let response = room.client().send(request).await?;
    let mut widgets = BTreeMap::new();
    for raw in response.room_state {
        let Ok(event) = raw.deserialize_as_unchecked::<Value>() else {
            continue;
        };
        if let Some(widget) = parse(&event) {
            widgets.insert(widget.id.clone(), widget);
        }
    }
    let mut widgets: Vec<RoomWidget> = widgets.into_values().collect();
    widgets.sort_by_key(|widget| widget.name.to_lowercase());
    Ok(widgets)
}

async fn may_manage(room: &Room) -> bool {
    room.power_levels_or_default()
        .await
        .user_can_send_state(room.own_user_id(), StateEventType::from(ELEMENT_TYPE))
}

/// Meldet Liste und Recht.
pub(crate) async fn load(room: Room, events: Events) {
    let room_id = room.room_id().to_string();
    let (widgets, error) = match fetch(&room).await {
        Ok(widgets) => (widgets, None),
        Err(error) => (Vec::new(), Some(format!("{error:#}"))),
    };
    let can_manage = may_manage(&room).await;
    emit(
        &events,
        CoreEvent::Widgets {
            room_id,
            widgets,
            can_manage,
            error,
        },
    );
}

pub(crate) async fn add(room: Room, name: String, url: String, events: Events) {
    let result = async {
        let url = url.trim();
        check_widget_url(url).map_err(|error| anyhow!(error))?;
        let id = format!("{CLIENT_ID}-{}", crate::store::random_hex()?);
        let content = json!({
            "id": id,
            "type": "m.custom",
            "name": name.trim(),
            "url": url,
            "creatorUserId": room.own_user_id(),
            "data": {},
        });
        room.send_state_event_raw(ELEMENT_TYPE, &id, content)
            .await?;
        anyhow::Ok(())
    };
    if let Err(error) = result.await {
        report(&events, "Widget nicht hinzugefügt", format!("{error:#}"));
    }
    load(room, events).await;
}

pub(crate) async fn remove(room: Room, widget_id: String, events: Events) {
    let result = async {
        // Beide Typen leeren; welcher das Widget angelegt hat, ist egal.
        room.send_state_event_raw(ELEMENT_TYPE, &widget_id, json!({}))
            .await?;
        if room
            .get_state_event(SPEC_TYPE.into(), &widget_id)
            .await?
            .is_some()
        {
            room.send_state_event_raw(SPEC_TYPE, &widget_id, json!({}))
                .await?;
        }
        anyhow::Ok(())
    };
    if let Err(error) = result.await {
        report(&events, "Widget nicht entfernt", format!("{error:#}"));
    }
    load(room, events).await;
}

/// Fragt die Oberfläche, was das Widget darf.
struct Ask {
    session: u64,
    events: Events,
    pending: Shared<Option<oneshot::Sender<bool>>>,
    /// Schon erlaubt, etwa vor einem Neuladen der Seite.
    allowed: Shared<Vec<String>>,
}

impl CapabilitiesProvider for Ask {
    async fn acquire_capabilities(&self, capabilities: Capabilities) -> Capabilities {
        let items = describe(&capabilities);
        {
            let allowed = lock(&self.allowed);
            if items.iter().all(|item| allowed.contains(item)) {
                return capabilities;
            }
        }
        let (answer, decided) = oneshot::channel();
        *lock(&self.pending) = Some(answer);
        emit(
            &self.events,
            CoreEvent::WidgetCapabilities {
                session: self.session,
                items: items.clone(),
            },
        );
        if decided.await.unwrap_or(false) {
            lock(&self.allowed).extend(items);
            capabilities
        } else {
            Capabilities::default()
        }
    }
}

/// Ein geöffnetes Widget.
struct Open {
    room: Room,
    settings: WidgetSettings,
    /// Läuft, sobald die Seite geladen ist.
    driver: Option<(Arc<WidgetDriverHandle>, AbortHandle)>,
    pending: Shared<Option<oneshot::Sender<bool>>>,
    allowed: Shared<Vec<String>>,
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Some((_, task)) = self.driver.take() {
            task.abort();
        }
    }
}

/// Die geöffneten Widgets nach der Nummer, die die Oberfläche vergibt.
#[derive(Default)]
pub(crate) struct Sessions(HashMap<u64, Open>);

impl Sessions {
    /// Meldet die Adresse, die die Oberfläche laden soll.
    pub fn start(
        &mut self,
        session: u64,
        room: Room,
        widget: RoomWidget,
        dark: bool,
        tasks: &mut JoinSet<()>,
        events: Events,
    ) -> Result<()> {
        check_widget_url(&widget.url).map_err(|error| anyhow!(error))?;
        let settings = WidgetSettings::new(widget.id, !widget.wait_for_load, &widget.url)
            .context("ungültige Widget-Adresse")?;
        self.0.insert(
            session,
            Open {
                room: room.clone(),
                settings: settings.clone(),
                driver: None,
                pending: Shared::default(),
                allowed: Shared::default(),
            },
        );
        tasks.spawn(async move {
            match page_url(&settings, &room, dark).await {
                Ok(url) => emit(&events, CoreEvent::WidgetReady { session, url }),
                Err(error) => report(&events, "Widget nicht geöffnet", format!("{error:#}")),
            }
        });
        Ok(())
    }

    /// Die Seite ist geladen: Treiber (neu) starten.
    pub fn loaded(&mut self, session: u64, tasks: &mut JoinSet<()>, events: Events) {
        let Some(open) = self.0.get_mut(&session) else {
            return;
        };
        if let Some((_, task)) = open.driver.take() {
            task.abort();
        }
        let (driver, handle) = WidgetDriver::new(open.settings.clone());
        let handle = Arc::new(handle);
        let ask = Ask {
            session,
            events: events.clone(),
            pending: open.pending.clone(),
            allowed: open.allowed.clone(),
        };
        let room = open.room.clone();
        let outgoing = handle.clone();
        let task = tasks.spawn(async move {
            let forward = async {
                while let Some(message) = outgoing.recv().await {
                    emit(&events, CoreEvent::WidgetMessage { session, message });
                }
            };
            tokio::select! {
                _ = driver.run(room, ask) => {}
                () = forward => {}
            }
        });
        open.driver = Some((handle, task));
    }

    /// Nachricht der Seite an den Treiber.
    pub fn message(&self, session: u64, message: String) {
        if let Some((handle, _)) = self.0.get(&session).and_then(|open| open.driver.as_ref()) {
            handle.send(message);
        }
    }

    pub fn answer(&self, session: u64, allow: bool) -> Result<()> {
        let Some(open) = self.0.get(&session) else {
            bail!("Das Widget ist nicht mehr geöffnet");
        };
        if let Some(answer) = lock(&open.pending).take() {
            let _ = answer.send(allow);
        }
        Ok(())
    }

    pub fn stop(&mut self, session: u64) {
        self.0.remove(&session);
    }
}

async fn page_url(settings: &WidgetSettings, room: &Room, dark: bool) -> Result<String> {
    let theme = if dark { "dark" } else { "light" };
    let props = ClientProperties::new(
        CLIENT_ID,
        language_tags::LanguageTag::parse("de").ok(),
        Some(theme.to_owned()),
    );
    let url = settings.generate_webview_url(room, props).await?;
    Ok(with_host_parameters(url, settings.widget_id()).into())
}

/// `widgetId` und `parentUrl` erwartet die Widget-API in der Adresse. Die Seite
/// läuft ohne umgebenden Rahmen, ihr Gegenüber hat also ihren eigenen Ursprung.
fn with_host_parameters(mut url: Url, widget_id: &str) -> Url {
    let has = |url: &Url, name: &str| url.query_pairs().any(|(key, _)| key == name);
    if !has(&url, "widgetId") {
        url.query_pairs_mut().append_pair("widgetId", widget_id);
    }
    if !has(&url, "parentUrl") {
        let origin = url.origin().ascii_serialization();
        url.query_pairs_mut().append_pair("parentUrl", &origin);
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(content: Value) -> Value {
        json!({ "type": ELEMENT_TYPE, "state_key": "w1", "sender": "@a:x", "content": content })
    }

    #[test]
    fn parses_widgets_and_fills_their_own_placeholders() {
        let widget = parse(&event(json!({
            "type": "jitsi",
            "url": "https://x.test/jitsi?c=$conf&cc=$confId&u=$matrix_user_id",
            "data": { "conf": "a b", "confId": "lang" },
        })))
        .unwrap();
        assert_eq!(widget.name, "jitsi");
        assert_eq!(
            widget.url,
            "https://x.test/jitsi?c=a%20b&cc=lang&u=$matrix_user_id"
        );
        assert!(widget.wait_for_load);
    }

    #[test]
    fn removed_and_unrelated_events_are_skipped() {
        assert_eq!(parse(&event(json!({}))), None);
        let topic = json!({ "type": "m.room.topic", "state_key": "", "content": { "url": "u" } });
        assert_eq!(parse(&topic), None);
    }

    #[test]
    fn only_secure_addresses() {
        assert!(check_widget_url("https://pad.example.org/p/a").is_ok());
        assert!(check_widget_url("http://localhost:8000").is_ok());
        for url in [
            "http://example.org",
            "file:///etc/passwd",
            "javascript:1",
            "pad",
        ] {
            assert!(check_widget_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn adds_host_parameters_once() {
        let url = Url::parse("https://w.test:8443/a?widgetId=fest#/x").unwrap();
        assert_eq!(
            with_host_parameters(url, "neu").as_str(),
            "https://w.test:8443/a?widgetId=fest&parentUrl=https%3A%2F%2Fw.test%3A8443#/x"
        );
    }

    #[test]
    fn capabilities_read_as_sentences() {
        assert_eq!(
            describe_one("org.matrix.msc2762.send.event:m.room.message#m.text"),
            "Nachrichten in diesem Raum senden (m.room.message#m.text)"
        );
        assert_eq!(describe_one("x.unbekannt"), "x.unbekannt");
    }
}

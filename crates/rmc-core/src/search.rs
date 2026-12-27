//! Nachrichtensuche ohne eigenen Index.
//!
//! Unverschlüsselte Räume durchsucht der Server. Für verschlüsselte Räume
//! bleibt nur, was schon im (verschlüsselten) Event-Cache liegt.

use std::collections::HashMap;

use anyhow::Result;
use matrix_sdk::ruma::api::client::filter::RoomEventFilter;
use matrix_sdk::ruma::api::client::search::search_events::v3::{
    Categories, Criteria, OrderBy, Request,
};
use matrix_sdk::ruma::events::room::message::Relation;
use matrix_sdk::ruma::events::{AnySyncMessageLikeEvent, AnySyncTimelineEvent, AnyTimelineEvent};
use matrix_sdk::ruma::{OwnedEventId, OwnedRoomId, RoomId};
use matrix_sdk::{Client, Room};
use matrix_sdk_base::event_cache::store::EventCacheStoreLockState;

use crate::CoreEvent;
use crate::SearchHit;
use crate::engine::{Events, emit, report};
use crate::timeline::message_text;

const MAX_HITS: usize = 50;

pub(crate) async fn run(client: Client, query: String, room_id: Option<String>, events: Events) {
    let (results, incomplete) = match search(&client, &query, room_id.as_deref()).await {
        Ok(found) => found,
        Err(error) => {
            report(&events, "Suche fehlgeschlagen", format!("{error:#}"));
            (Vec::new(), true)
        }
    };
    emit(
        &events,
        CoreEvent::SearchResults {
            query,
            results,
            incomplete,
        },
    );
}

async fn search(
    client: &Client,
    query: &str,
    room_id: Option<&str>,
) -> Result<(Vec<SearchHit>, bool)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok((Vec::new(), false));
    }
    let rooms: Vec<Room> = match room_id {
        Some(id) => client.get_room(&RoomId::parse(id)?).into_iter().collect(),
        None => client.joined_rooms(),
    };
    let (encrypted, plain): (Vec<Room>, Vec<Room>) = rooms
        .into_iter()
        .partition(|room| room.encryption_state().is_encrypted());

    // Nach Ereignis, damit nichts doppelt erscheint.
    let mut hits: HashMap<OwnedEventId, SearchHit> = HashMap::new();
    // Verschlüsselte Räume sind nie nachweislich vollständig.
    let mut incomplete = !encrypted.is_empty();

    if !plain.is_empty() {
        let ids = plain.iter().map(|room| room.room_id().to_owned()).collect();
        match server_search(client, query.trim(), ids, &mut hits).await {
            Ok(more) => incomplete |= more,
            Err(error) => {
                // Dann wenigstens aus dem Cache.
                incomplete = true;
                for room in &plain {
                    cache_search(client, room, &needle, &mut hits).await?;
                }
                if hits.is_empty() {
                    return Err(error);
                }
            }
        }
    }
    for room in &encrypted {
        cache_search(client, room, &needle, &mut hits).await?;
    }

    let mut results: Vec<SearchHit> = hits.into_values().collect();
    results.sort_by_key(|hit| std::cmp::Reverse(hit.timestamp_ms));
    incomplete |= results.len() > MAX_HITS;
    results.truncate(MAX_HITS);
    for hit in &mut results {
        if let Ok(id) = RoomId::parse(&hit.room_id)
            && let Some(room) = client.get_room(&id)
            && let Ok(user) = matrix_sdk::ruma::UserId::parse(&hit.sender_name)
        {
            hit.sender_name = match room.get_member_no_sync(&user).await {
                Ok(Some(member)) => member.name().to_owned(),
                _ => user.localpart().to_owned(),
            };
        }
    }
    Ok((results, incomplete))
}

/// Liefert `true`, wenn der Server noch weitere Treffer hat.
async fn server_search(
    client: &Client,
    query: &str,
    rooms: Vec<OwnedRoomId>,
    hits: &mut HashMap<OwnedEventId, SearchHit>,
) -> Result<bool> {
    let mut filter = RoomEventFilter::default();
    filter.rooms = Some(rooms);
    filter.limit = Some((MAX_HITS as u32).into());
    let mut criteria = Criteria::new(query.to_owned());
    criteria.filter = filter;
    criteria.order_by = Some(OrderBy::Recent);
    let mut categories = Categories::new();
    categories.room_events = Some(criteria);
    let response = client.send(Request::new(categories)).await?;
    let found = response.search_categories.room_events;
    for result in found.results {
        let Some(Ok(AnyTimelineEvent::MessageLike(event))) =
            result.result.map(|raw| raw.deserialize())
        else {
            continue;
        };
        let matrix_sdk::ruma::events::AnyMessageLikeEvent::RoomMessage(message) = event else {
            continue;
        };
        let Some(original) = message.as_original() else {
            continue;
        };
        let (event_id, msgtype) = match &original.content.relates_to {
            Some(Relation::Replacement(edit)) => (&edit.event_id, &edit.new_content.msgtype),
            _ => (&original.event_id, &original.content.msgtype),
        };
        hits.insert(
            event_id.clone(),
            SearchHit {
                room_id: original.room_id.to_string(),
                event_id: event_id.to_string(),
                // Wird nach dem Kürzen durch den Anzeigenamen ersetzt.
                sender_name: original.sender.to_string(),
                body: message_text(msgtype),
                timestamp_ms: original.origin_server_ts.get().into(),
            },
        );
    }
    Ok(found.next_batch.is_some())
}

async fn cache_search(
    client: &Client,
    room: &Room,
    needle: &str,
    hits: &mut HashMap<OwnedEventId, SearchHit>,
) -> Result<()> {
    let stored = match client.event_cache_store().lock().await? {
        EventCacheStoreLockState::Clean(store) | EventCacheStoreLockState::Dirty(store) => {
            store
                .get_room_events(room.room_id(), Some("m.room.message"), None)
                .await?
        }
    };
    let messages: Vec<_> = stored
        .iter()
        .filter_map(|event| match event.raw().deserialize().ok()? {
            AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(message)) => {
                message.as_original().cloned()
            }
            _ => None,
        })
        .collect();
    // Die neueste Bearbeitung ersetzt den ursprünglichen Text.
    let mut edits: HashMap<&OwnedEventId, _> = HashMap::new();
    for message in &messages {
        if let Some(Relation::Replacement(edit)) = &message.content.relates_to {
            let newer = edits
                .get(&edit.event_id)
                .is_none_or(|(ts, _)| *ts < message.origin_server_ts);
            if newer {
                edits.insert(
                    &edit.event_id,
                    (message.origin_server_ts, &edit.new_content.msgtype),
                );
            }
        }
    }
    for message in &messages {
        if matches!(message.content.relates_to, Some(Relation::Replacement(_))) {
            continue;
        }
        let msgtype = edits
            .get(&message.event_id)
            .map_or(&message.content.msgtype, |(_, new)| new);
        let body = message_text(msgtype);
        if !body.to_lowercase().contains(needle) {
            continue;
        }
        hits.insert(
            message.event_id.clone(),
            SearchHit {
                room_id: room.room_id().to_string(),
                event_id: message.event_id.to_string(),
                sender_name: message.sender.to_string(),
                body,
                timestamp_ms: message.origin_server_ts.get().into(),
            },
        );
    }
    Ok(())
}

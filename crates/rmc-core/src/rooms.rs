//! Raumliste: Diffs des `RoomListService` in eigene Typen übersetzen.

use std::pin::pin;
use std::sync::Arc;

use futures_util::StreamExt;
use matrix_sdk::Room;
use matrix_sdk::latest_events::LatestEventValue;
use matrix_sdk::ruma::OwnedMxcUri;
use matrix_sdk::ruma::events::room::message::{MessageType, Relation, RoomMessageEventContent};
use matrix_sdk::ruma::events::{AnySyncMessageLikeEvent, AnySyncTimelineEvent};
use matrix_sdk_ui::RoomListService;
use matrix_sdk_ui::room_list_service::filters::{
    new_filter_all, new_filter_any, new_filter_deduplicate_versions, new_filter_invite,
    new_filter_non_left, new_filter_not, new_filter_space,
};

use crate::engine::{Events, emit, report};
use crate::timeline::{map_diff, message_text};
use crate::{CoreEvent, RoomSummary};

/// Obergrenze der gemeldeten Räume. Die Liste virtualisiert die Oberfläche.
const MAX_ROOMS: usize = 5_000;

pub(crate) async fn watch(service: Arc<RoomListService>, events: Events) {
    let list = match service.all_rooms().await {
        Ok(list) => list,
        Err(error) => return report(&events, "Raumliste", error),
    };
    let (stream, controller) = list.entries_with_dynamic_adapters(MAX_ROOMS);
    controller.set_filter(Box::new(new_filter_all(vec![
        Box::new(new_filter_non_left()),
        // Spaces kommen über `CoreEvent::Spaces`; Einladungen in Spaces müssen
        // trotzdem sichtbar sein.
        Box::new(new_filter_any(vec![
            Box::new(new_filter_invite()),
            Box::new(new_filter_not(Box::new(new_filter_space()))),
        ])),
        Box::new(new_filter_deduplicate_versions()),
    ])));

    let mut stream = pin!(stream);
    while let Some(diffs) = stream.next().await {
        let mut mapped = Vec::with_capacity(diffs.len());
        for diff in diffs {
            mapped.push(map_diff(diff, |item| summarize(item.into_inner())).await);
        }
        emit(&events, CoreEvent::RoomList(mapped));
    }
}

async fn summarize(room: Room) -> RoomSummary {
    let name = match room.cached_display_name() {
        Some(name) => name.to_string(),
        None => match room.display_name().await {
            Ok(name) => name.to_string(),
            Err(_) => room.room_id().to_string(),
        },
    };
    let server_counts = room.unread_notification_counts();
    let latest = room.latest_event();
    let (last_sender, last_is_own) = sender(&room, &latest).await;
    let is_direct = room.is_direct().await.unwrap_or(false);
    let mut avatar_url = room.avatar_url();
    // Direktnachrichten haben meist kein eigenes Raumbild.
    if avatar_url.is_none() && is_direct {
        avatar_url = partner_avatar(&room).await;
    }
    RoomSummary {
        id: room.room_id().to_string(),
        name,
        avatar_url: avatar_url.map(|url| url.to_string()),
        unread: room
            .num_unread_messages()
            .max(server_counts.notification_count),
        mentions: room
            .num_unread_mentions()
            .max(server_counts.highlight_count),
        last_message: preview(&latest),
        last_sender,
        last_is_own,
        last_activity_ms: room.latest_event_timestamp().map(|ts| ts.get().into()),
        is_direct,
        is_encrypted: room.encryption_state().is_encrypted(),
        is_invite: room.state() == matrix_sdk::RoomState::Invited,
        is_favourite: room.is_favourite(),
    }
}

/// Bild des Gegenübers einer Direktnachricht. Sind mehrere dabei, etwa mit
/// einem Bridge-Bot, zählt die Person, mit der der Chat angelegt wurde.
async fn partner_avatar(room: &Room) -> Option<OwnedMxcUri> {
    let heroes = room.heroes().await;
    let partner = match heroes.as_slice() {
        [only] => only,
        several => {
            let targets = room.direct_targets();
            several.iter().find(|hero| {
                targets
                    .iter()
                    .any(|target| target.as_str() == hero.user_id.as_str())
            })?
        }
    };
    if partner.avatar_url.is_some() {
        return partner.avatar_url.clone();
    }
    // Die Kurzangaben des Servers kommen manchmal ohne Bild.
    let member = room.get_member_no_sync(&partner.user_id).await.ok()??;
    member.avatar_url().map(ToOwned::to_owned)
}

/// Anzeigename des Absenders der Vorschau und ob es das eigene Konto ist.
async fn sender(room: &Room, latest: &LatestEventValue) -> (Option<String>, bool) {
    let user_id = match latest {
        LatestEventValue::Remote(event) => event.sender(),
        LatestEventValue::LocalIsSending(_)
        | LatestEventValue::LocalCannotBeSent(_)
        | LatestEventValue::LocalHasBeenSent { .. } => Some(room.own_user_id().to_owned()),
        _ => None,
    };
    let Some(user_id) = user_id else {
        return (None, false);
    };
    let name = match room.get_member_no_sync(&user_id).await {
        Ok(Some(member)) => member.name().to_owned(),
        _ => user_id.localpart().to_owned(),
    };
    (Some(name), user_id == room.own_user_id())
}

fn preview(latest: &LatestEventValue) -> Option<String> {
    let msgtype: MessageType = match latest {
        LatestEventValue::Remote(event) => match event.raw().deserialize().ok()? {
            AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(message)) => {
                current_msgtype(&message.as_original()?.content)
            }
            _ => return None,
        },
        LatestEventValue::LocalIsSending(local)
        | LatestEventValue::LocalCannotBeSent(local)
        | LatestEventValue::LocalHasBeenSent { value: local, .. } => {
            match local.content.deserialize().ok()? {
                matrix_sdk::ruma::events::AnyMessageLikeEventContent::RoomMessage(content) => {
                    current_msgtype(&content)
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(message_text(&msgtype))
}

/// Bei Bearbeitungen der neue Inhalt statt des Fallbacks mit `* `.
fn current_msgtype(content: &RoomMessageEventContent) -> MessageType {
    match &content.relates_to {
        Some(Relation::Replacement(edit)) => edit.new_content.msgtype.clone(),
        _ => content.msgtype.clone(),
    }
}

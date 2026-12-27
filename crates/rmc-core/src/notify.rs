//! Benachrichtigungen nach den Push-Regeln des Kontos.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use matrix_sdk::Client;
use matrix_sdk::deserialized_responses::RawAnySyncOrStrippedTimelineEvent;
use matrix_sdk::ruma::events::{AnySyncMessageLikeEvent, AnySyncTimelineEvent};
use matrix_sdk::ruma::{MilliSecondsSinceUnixEpoch, OwnedEventId};

use crate::engine::{Events, emit};
use crate::timeline::shown_message;
use crate::{CoreEvent, Notification};

/// So viele gemeldete Ereignisse werden gegen Doppelte vorgehalten.
const REMEMBERED: usize = 500;
/// Spielraum für abweichende Uhren zwischen Server und Rechner.
const CLOCK_SKEW_MS: u64 = 5_000;

#[derive(Default)]
struct Seen {
    set: HashSet<OwnedEventId>,
    order: VecDeque<OwnedEventId>,
}

impl Seen {
    fn insert(&mut self, id: OwnedEventId) -> bool {
        if !self.set.insert(id.clone()) {
            return false;
        }
        self.order.push_back(id);
        if self.order.len() > REMEMBERED
            && let Some(old) = self.order.pop_front()
        {
            self.set.remove(&old);
        }
        true
    }
}

pub(crate) async fn register(client: &Client, events: Events) {
    // Alles davor ist Rückstand, auch wenn es jetzt erst ankommt.
    let since = u64::from(MilliSecondsSinceUnixEpoch::now().get()).saturating_sub(CLOCK_SKEW_MS);
    let seen = Arc::new(Mutex::new(Seen::default()));
    client
        .register_notification_handler(move |notification, room, client| {
            let events = events.clone();
            let seen = seen.clone();
            async move {
                let RawAnySyncOrStrippedTimelineEvent::Sync(raw) = &notification.event else {
                    return;
                };
                let Ok(AnySyncTimelineEvent::MessageLike(event)) = raw.deserialize() else {
                    return;
                };
                if u64::from(event.origin_server_ts().get()) < since
                    || Some(event.sender()) == client.user_id()
                {
                    return;
                }
                let body = match &event {
                    AnySyncMessageLikeEvent::RoomMessage(message) => {
                        let Some(original) = message.as_original() else {
                            return;
                        };
                        // Bearbeitungen sind keine neue Nachricht.
                        let Some(body) = shown_message(&original.content) else {
                            return;
                        };
                        body
                    }
                    AnySyncMessageLikeEvent::RoomEncrypted(_) => {
                        "Verschlüsselte Nachricht".to_owned()
                    }
                    AnySyncMessageLikeEvent::Sticker(_) => "[Sticker]".to_owned(),
                    _ => return,
                };
                let new = seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(event.event_id().to_owned());
                if !new {
                    return;
                }
                let sender_name = match room.get_member_no_sync(event.sender()).await {
                    Ok(Some(member)) => member.name().to_owned(),
                    _ => event.sender().localpart().to_owned(),
                };
                let room_name = match room.display_name().await {
                    Ok(name) => name.to_string(),
                    Err(_) => room.room_id().to_string(),
                };
                emit(
                    &events,
                    CoreEvent::Notification(Notification {
                        room_id: room.room_id().to_string(),
                        room_name,
                        sender_name,
                        body,
                        is_mention: notification.actions.iter().any(|a| a.is_highlight()),
                    }),
                );
            }
        })
        .await;
}

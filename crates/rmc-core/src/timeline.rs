//! Geöffnete Räume: Timeline abonnieren, blättern, senden.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, anyhow, bail};
use futures_util::{StreamExt, pin_mut};
use matrix_sdk::Client;
use matrix_sdk::room::edit::EditedContent;
use matrix_sdk::ruma::api::client::receipt::create_receipt::v3::ReceiptType;
use matrix_sdk::ruma::events::room::message::{MessageType, Relation, RoomMessageEventContent};
use matrix_sdk::ruma::events::{AnySyncStateEvent, AnySyncTimelineEvent, SyncStateEvent};
use matrix_sdk::ruma::room_version_rules::RoomVersionRules;
use matrix_sdk::ruma::{OwnedRoomId, RoomId, UserId};
use matrix_sdk_ui::RoomListService;
use matrix_sdk_ui::eyeball_im::VectorDiff;
use matrix_sdk_ui::timeline::{
    EventSendState, EventTimelineItem, MembershipChange, MsgLikeKind, RoomExt, Timeline,
    TimelineDetails, TimelineItem as SdkItem, TimelineItemContent, TimelineItemKind,
    TimelineReadReceiptTracking, VirtualTimelineItem, default_event_filter,
};
use tokio::task::JoinSet;

use crate::engine::{Events, emit, report};
use crate::html;
use crate::markdown;
use crate::media;
use crate::{
    CoreEvent, ListDiff, Message, Reaction, ReplyPreview, SendState, TimelineItem, TimelineKind,
};

pub(crate) struct OpenRoom {
    room_id: OwnedRoomId,
    timeline: Arc<Timeline>,
    /// Wird beim Schließen des Raums verworfen und bricht damit alles ab.
    tasks: std::sync::Mutex<JoinSet<()>>,
}

impl OpenRoom {
    pub(crate) async fn open(
        client: &Client,
        rooms: &RoomListService,
        room_id: &str,
        events: Events,
    ) -> Result<Self> {
        let room_id = RoomId::parse(room_id)?;
        let room = client
            .get_room(&room_id)
            .ok_or_else(|| anyhow!("Raum {room_id} ist unbekannt"))?;
        rooms.set_room_subscriptions(&[&room_id]).await;
        let timeline = Arc::new(
            room.timeline_builder()
                .event_filter(is_shown)
                .track_read_marker_and_receipts(TimelineReadReceiptTracking::MessageLikeEvents)
                .build()
                .await?,
        );

        let mut tasks = JoinSet::new();
        tasks.spawn(forward(timeline.clone(), room_id.clone(), events));
        Ok(Self {
            room_id,
            timeline,
            tasks: tasks.into(),
        })
    }

    pub(crate) fn room_id(&self) -> &RoomId {
        &self.room_id
    }

    /// Startet eine Aufgabe, die mit dem Raum endet.
    fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        let mut tasks = self.tasks.lock().unwrap_or_else(|e| e.into_inner());
        // Ergebnisse beendeter Aufgaben nicht ansammeln.
        while tasks.try_join_next().is_some() {}
        tasks.spawn(task);
    }

    pub(crate) fn fetch_thumbnail(&self, key: String, events: Events) {
        let timeline = self.timeline.clone();
        let room_id = self.room_id.to_string();
        self.spawn(async move {
            let data = match media::thumbnail(&timeline, &key).await {
                Ok(data) => data.map(Arc::new),
                Err(error) => {
                    report(&events, "Vorschau nicht geladen", format!("{error:#}"));
                    None
                }
            };
            emit(&events, CoreEvent::Thumbnail { room_id, key, data });
        });
    }

    pub(crate) fn save_attachment(&self, key: String, path: PathBuf, events: Events) {
        let timeline = self.timeline.clone();
        let room_id = self.room_id.to_string();
        self.spawn(async move {
            match media::save(&timeline, &key, &path).await {
                Ok(()) => emit(&events, CoreEvent::AttachmentSaved { room_id, key, path }),
                Err(error) => report(&events, "Anhang nicht gespeichert", format!("{error:#}")),
            }
        });
    }

    pub(crate) fn send_file(&self, path: PathBuf, events: Events) {
        let timeline = self.timeline.clone();
        self.spawn(async move {
            if let Err(error) = media::send_file(&timeline, path).await {
                report(&events, "Datei nicht gesendet", format!("{error:#}"));
            }
        });
    }

    pub(crate) fn paginate_back(&self, count: u16, events: Events) {
        let timeline = self.timeline.clone();
        let room_id = self.room_id.to_string();
        self.spawn(async move {
            let progress = |loading, reached_start| CoreEvent::Pagination {
                room_id: room_id.clone(),
                loading,
                reached_start,
            };
            emit(&events, progress(true, false));
            let reached_start = match timeline.paginate_backwards(count).await {
                Ok(reached_start) => reached_start,
                Err(error) => {
                    report(&events, "Verlauf nicht geladen", error);
                    false
                }
            };
            emit(&events, progress(false, reached_start));
        });
    }

    pub(crate) async fn send_text(&self, body: String, reply_to: Option<String>) -> Result<()> {
        match reply_to {
            None => {
                let content = RoomMessageEventContent::from(markdown::message_content(body));
                self.timeline.send(content.into()).await?;
            }
            Some(key) => {
                let event_id = self
                    .event(&key)
                    .await?
                    .event_id()
                    .map(ToOwned::to_owned)
                    .ok_or_else(|| anyhow!("Die Nachricht ist noch nicht gesendet"))?;
                let content = markdown::message_content(body);
                self.timeline.send_reply(content, event_id).await?;
            }
        }
        Ok(())
    }

    pub(crate) async fn edit_text(&self, key: &str, body: String) -> Result<()> {
        let event = self.event(key).await?;
        if !is_editable_text(&event) {
            bail!("Nur eigene Textnachrichten lassen sich bearbeiten");
        }
        let content = markdown::message_content(body);
        self.timeline
            .edit(&event.identifier(), EditedContent::RoomMessage(content))
            .await?;
        Ok(())
    }

    pub(crate) async fn toggle_reaction(&self, key: &str, reaction: &str) -> Result<()> {
        let event = self.event(key).await?;
        self.timeline
            .toggle_reaction(&event.identifier(), reaction)
            .await?;
        Ok(())
    }

    /// Das Ereignis zu einem `TimelineItem::key`.
    async fn event(&self, key: &str) -> Result<EventTimelineItem> {
        find_event(&self.timeline, key).await
    }
}

pub(crate) async fn find_event(timeline: &Timeline, key: &str) -> Result<EventTimelineItem> {
    timeline
        .items()
        .await
        .iter()
        .find(|item| item.unique_id().0 == key)
        .and_then(|item| item.as_event().cloned())
        .ok_or_else(|| anyhow!("Die Nachricht ist nicht mehr da"))
}

/// `is_editable` gilt auch für Bilder und Umfragen; hier zählt nur Text.
fn is_editable_text(event: &EventTimelineItem) -> bool {
    event.is_editable()
        && matches!(
            event.content(),
            TimelineItemContent::MsgLike(content) if matches!(
                &content.kind,
                MsgLikeKind::Message(message) if matches!(
                    message.msgtype(),
                    MessageType::Text(_) | MessageType::Emote(_) | MessageType::Notice(_)
                )
            )
        )
}

async fn forward(timeline: Arc<Timeline>, room_id: OwnedRoomId, events: Events) {
    let own_user = timeline.room().own_user_id().to_owned();
    let (items, stream) = timeline.subscribe().await;
    let send = |diffs| {
        emit(
            &events,
            CoreEvent::Timeline {
                room_id: room_id.to_string(),
                diffs,
            },
        );
    };
    send(vec![ListDiff::Reset {
        values: items.iter().map(|item| convert(item, &own_user)).collect(),
    }]);
    mark_read(&timeline).await;

    pin_mut!(stream);
    while let Some(diffs) = stream.next().await {
        let mut mapped = Vec::with_capacity(diffs.len());
        for diff in diffs {
            mapped.push(map_diff(diff, |item| std::future::ready(convert(&item, &own_user))).await);
        }
        send(mapped);
        mark_read(&timeline).await;
    }
}

/// Ein geöffneter Raum gilt als gelesen.
async fn mark_read(timeline: &Timeline) {
    // Scheitert z. B. offline; der nächste Durchlauf holt es nach.
    let _ = timeline.mark_as_read(ReceiptType::Read).await;
}

/// `VectorDiff` 1:1 in [`ListDiff`] übersetzen.
pub(crate) async fn map_diff<S: Clone, T, F>(
    diff: VectorDiff<S>,
    mut convert: impl FnMut(S) -> F,
) -> ListDiff<T>
where
    F: Future<Output = T>,
{
    async fn all<S, T, F: Future<Output = T>>(
        values: impl IntoIterator<Item = S>,
        convert: &mut impl FnMut(S) -> F,
    ) -> Vec<T> {
        let mut out = Vec::new();
        for value in values {
            out.push(convert(value).await);
        }
        out
    }

    match diff {
        VectorDiff::Append { values } => ListDiff::Append {
            values: all(values, &mut convert).await,
        },
        VectorDiff::Clear => ListDiff::Clear,
        VectorDiff::PushFront { value } => ListDiff::PushFront {
            value: convert(value).await,
        },
        VectorDiff::PushBack { value } => ListDiff::PushBack {
            value: convert(value).await,
        },
        VectorDiff::PopFront => ListDiff::PopFront,
        VectorDiff::PopBack => ListDiff::PopBack,
        VectorDiff::Insert { index, value } => ListDiff::Insert {
            index,
            value: convert(value).await,
        },
        VectorDiff::Set { index, value } => ListDiff::Set {
            index,
            value: convert(value).await,
        },
        VectorDiff::Remove { index } => ListDiff::Remove { index },
        VectorDiff::Truncate { length } => ListDiff::Truncate { length },
        VectorDiff::Reset { values } => ListDiff::Reset {
            values: all(values, &mut convert).await,
        },
    }
}

/// Jedes SDK-Element ergibt genau ein Element, sonst stimmen die Indizes nicht.
fn convert(item: &SdkItem, own_user: &UserId) -> TimelineItem {
    let kind = match item.kind() {
        TimelineItemKind::Event(event) => convert_event(event, own_user),
        TimelineItemKind::Virtual(VirtualTimelineItem::DateDivider(ts)) => {
            TimelineKind::DayDivider {
                timestamp_ms: ts.get().into(),
            }
        }
        TimelineItemKind::Virtual(VirtualTimelineItem::ReadMarker) => TimelineKind::ReadMarker,
        TimelineItemKind::Virtual(VirtualTimelineItem::TimelineStart) => {
            notice("Beginn des Verlaufs")
        }
    };
    TimelineItem {
        key: item.unique_id().0.clone(),
        kind,
    }
}

fn notice(text: impl Into<String>) -> TimelineKind {
    TimelineKind::Notice { text: text.into() }
}

/// Von den Zustandsereignissen erscheinen nur Änderungen der Mitgliedschaft;
/// Raumeinstellungen und Profiländerungen würden den Verlauf zudecken.
fn is_shown(event: &AnySyncTimelineEvent, rules: &RoomVersionRules) -> bool {
    let relevant = match event {
        AnySyncTimelineEvent::State(AnySyncStateEvent::RoomMember(SyncStateEvent::Original(
            member,
        ))) => member
            .unsigned
            .prev_content
            .as_ref()
            .is_none_or(|previous| previous.membership != member.content.membership),
        AnySyncTimelineEvent::State(_) => false,
        AnySyncTimelineEvent::MessageLike(_) => true,
    };
    relevant && default_event_filter(event, rules)
}

fn membership_text(name: &str, change: Option<MembershipChange>) -> String {
    use MembershipChange as C;
    match change {
        Some(C::Joined | C::InvitationAccepted) => format!("{name} ist beigetreten"),
        Some(C::Left) => format!("{name} hat den Raum verlassen"),
        Some(C::Invited) => format!("{name} wurde eingeladen"),
        Some(C::InvitationRejected) => format!("{name} hat die Einladung abgelehnt"),
        Some(C::InvitationRevoked) => format!("Einladung für {name} zurückgezogen"),
        Some(C::Kicked) => format!("{name} wurde entfernt"),
        Some(C::Banned | C::KickedAndBanned) => format!("{name} wurde gesperrt"),
        Some(C::Unbanned) => format!("Sperre für {name} aufgehoben"),
        Some(C::Knocked) => format!("{name} möchte beitreten"),
        _ => format!("Mitgliedschaft von {name} geändert"),
    }
}

fn convert_event(event: &EventTimelineItem, own_user: &UserId) -> TimelineKind {
    let sender_name = display_name(event.sender(), event.sender_profile());
    let content = match event.content() {
        TimelineItemContent::MsgLike(content) => content,
        TimelineItemContent::MembershipChange(change) => {
            let name = change
                .display_name()
                .unwrap_or_else(|| change.user_id().localpart().to_owned());
            return notice(membership_text(&name, change.change()));
        }
        _ => return notice(format!("Nicht unterstütztes Ereignis von {sender_name}")),
    };
    let (body, edited) = match &content.kind {
        MsgLikeKind::Message(message) => (message_text(message.msgtype()), message.is_edited()),
        MsgLikeKind::Redacted => return notice("Nachricht gelöscht"),
        MsgLikeKind::UnableToDecrypt(_) => {
            return notice(format!(
                "Nachricht von {sender_name} kann nicht entschlüsselt werden"
            ));
        }
        MsgLikeKind::Sticker(sticker) => (format!("[Sticker] {}", sticker.content().body), false),
        _ => return notice(format!("Nicht unterstützte Nachricht von {sender_name}")),
    };

    let reply_to = content
        .in_reply_to
        .as_ref()
        .map(|reply| match &reply.event {
            TimelineDetails::Ready(original) => ReplyPreview {
                sender_name: display_name(&original.sender, &original.sender_profile),
                body: match &original.content {
                    TimelineItemContent::MsgLike(like) => match &like.kind {
                        MsgLikeKind::Message(message) => message_text(message.msgtype()),
                        _ => String::new(),
                    },
                    _ => String::new(),
                },
            },
            _ => ReplyPreview {
                sender_name: String::new(),
                body: String::new(),
            },
        });

    TimelineKind::Message(Message {
        sender_id: event.sender().to_string(),
        sender_name,
        sender_avatar: match event.sender_profile() {
            TimelineDetails::Ready(profile) => profile.avatar_url.as_ref().map(ToString::to_string),
            _ => None,
        },
        body,
        formatted: match &content.kind {
            MsgLikeKind::Message(message) => html::formatted_body(message.msgtype()),
            _ => None,
        },
        timestamp_ms: event.timestamp().get().into(),
        is_own: event.is_own(),
        edited,
        editable: is_editable_text(event),
        send_state: match event.send_state() {
            Some(EventSendState::NotSentYet { .. }) => SendState::Pending,
            Some(EventSendState::SendingFailed { .. }) => SendState::Failed,
            Some(EventSendState::Sent { .. }) | None => SendState::Sent,
        },
        reactions: event
            .reactions()
            .iter()
            .map(|(key, senders)| Reaction {
                key: key.clone(),
                count: senders.len().try_into().unwrap_or(u32::MAX),
                mine: senders.contains_key(own_user),
            })
            .collect(),
        reply_to,
        attachment: match &content.kind {
            MsgLikeKind::Message(message) => media::describe(message.msgtype()),
            _ => None,
        },
    })
}

fn display_name(
    sender: &UserId,
    profile: &TimelineDetails<matrix_sdk_ui::timeline::Profile>,
) -> String {
    match profile {
        TimelineDetails::Ready(profile) => match &profile.display_name {
            Some(name) if profile.display_name_ambiguous => format!("{name} ({sender})"),
            Some(name) => name.clone(),
            None => sender.localpart().to_owned(),
        },
        _ => sender.localpart().to_owned(),
    }
}

/// Der anzuzeigende Text einer Nachricht; `None` für Bearbeitungen, deren
/// Fallback mit `* ` beginnt.
pub(crate) fn shown_message(content: &RoomMessageEventContent) -> Option<String> {
    match content.relates_to {
        Some(Relation::Replacement(_)) => None,
        _ => Some(message_text(&content.msgtype)),
    }
}

pub(crate) fn message_text(msgtype: &MessageType) -> String {
    let body = msgtype.body();
    match msgtype {
        MessageType::Image(_) => format!("[Bild] {body}"),
        MessageType::File(_) => format!("[Datei] {body}"),
        MessageType::Audio(_) => format!("[Audio] {body}"),
        MessageType::Video(_) => format!("[Video] {body}"),
        MessageType::Location(_) => format!("[Standort] {body}"),
        _ => body.to_owned(),
    }
}

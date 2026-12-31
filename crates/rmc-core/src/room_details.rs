//! Raumeinstellungen: Stand eines Raums beobachten und ändern.

use std::cmp::Reverse;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures_util::future::join;
use matrix_sdk::notification_settings::{
    IsEncrypted, IsOneToOne, NotificationSettings, RoomNotificationMode,
};
use matrix_sdk::room::RoomMemberRole;
use matrix_sdk::ruma::UserId;
use matrix_sdk::ruma::api::error::ErrorBody;
use matrix_sdk::ruma::events::{AnySyncStateEvent, StateEventType, room::member::MembershipState};
use matrix_sdk::{Client, Room, RoomMemberships};
use tokio::sync::Notify;

use crate::engine::{Events, emit, report};
use crate::media;
use crate::{
    CoreEvent, Member, MemberRole, NotificationMode, ProfileChange, RoomChange, RoomDetails,
    RoomRights,
};

const MAX_AVATAR: u64 = 10 * 1024 * 1024;
/// Viele Beitritte auf einmal lösen nur ein Neuladen der Mitglieder aus.
const MEMBER_DELAY: Duration = Duration::from_millis(250);

/// Weckt die Beobachter auf, wenn ihr Stand veraltet ist.
#[derive(Default)]
pub(crate) struct Stale {
    details: Notify,
    members: Notify,
}

/// Meldet Einstellungen und Mitglieder, jetzt und bei jeder Änderung.
pub(crate) async fn watch(
    room: Room,
    settings: Arc<NotificationSettings>,
    stale: Arc<Stale>,
    events: Events,
) {
    let client = room.client();
    let handler = room.add_event_handler({
        let stale = stale.clone();
        move |event: AnySyncStateEvent| {
            stale.details.notify_one();
            if matches!(
                event,
                AnySyncStateEvent::RoomMember(_)
                    | AnySyncStateEvent::RoomPowerLevels(_)
                    | AnySyncStateEvent::RoomCreate(_)
            ) {
                stale.members.notify_one();
            }
            async {}
        }
    });
    // Meldet den Handler ab, sobald diese Aufgabe endet.
    let _guard = client.event_handler_drop_guard(handler);
    join(
        watch_details(&room, &settings, &stale, &events),
        watch_members(&room, &stale, &events),
    )
    .await;
}

async fn watch_details(
    room: &Room,
    settings: &NotificationSettings,
    stale: &Stale,
    events: &Events,
) {
    let mut info = room.subscribe_info();
    let mut rules = settings.subscribe_to_changes();
    let mut last = None;
    loop {
        let details = details(room, settings).await;
        if last.as_ref() != Some(&details) {
            emit(events, CoreEvent::RoomDetails(details.clone()));
            last = Some(details);
        }
        tokio::select! {
            next = info.next() => if next.is_none() { return },
            // Auch nach verpassten Meldungen wird einfach neu gelesen.
            _ = rules.recv() => {}
            () = stale.details.notified() => {}
        }
    }
}

async fn details(room: &Room, settings: &NotificationSettings) -> RoomDetails {
    let levels = room.power_levels_or_default().await;
    let may = |kind| levels.user_can_send_state(room.own_user_id(), kind);
    // Unbekannt ist nicht dasselbe wie unverschlüsselt.
    let encryption = room
        .latest_encryption_state()
        .await
        .ok()
        .filter(|state| !state.is_unknown())
        .map(|state| state.is_encrypted());
    let members = room.active_members_count();
    let default = settings
        .get_default_room_notification_mode(
            IsEncrypted::from(encryption.unwrap_or(false)),
            IsOneToOne::from(members == 2),
        )
        .await;
    let own = settings
        .get_user_defined_room_notification_mode(room.room_id())
        .await;
    RoomDetails {
        room_id: room.room_id().to_string(),
        name: room.name().filter(|name| !name.is_empty()),
        topic: room.topic().filter(|topic| !topic.is_empty()),
        avatar_url: room.avatar_url().map(|url| url.to_string()),
        // Mit weiteren Mitgliedern ist es kein Gespräch zu zweit mehr.
        is_direct: members <= 2 && room.is_direct().await.unwrap_or(false),
        is_favourite: room.is_favourite(),
        is_encrypted: encryption,
        member_count: members,
        notifications: own.unwrap_or(default).into(),
        default_notifications: default.into(),
        rights: RoomRights {
            name: may(StateEventType::RoomName),
            topic: may(StateEventType::RoomTopic),
            avatar: may(StateEventType::RoomAvatar),
            encryption: may(StateEventType::RoomEncryption),
            invite: levels.user_can_invite(room.own_user_id()),
        },
    }
}

async fn watch_members(room: &Room, stale: &Stale, events: &Events) {
    let mut last = None;
    loop {
        let list = match room.members(RoomMemberships::ACTIVE).await {
            Ok(list) => list,
            Err(error) => {
                report(events, "Mitglieder nicht geladen", explain(&error.into()));
                // Besser die bekannten als keine.
                room.members_no_sync(RoomMemberships::ACTIVE)
                    .await
                    .unwrap_or_default()
            }
        };
        let levels = room.power_levels_or_default().await;
        let own = room.own_user_id();
        let mut members: Vec<Member> = list
            .iter()
            .map(|member| {
                let user_id = member.user_id();
                Member {
                    user_id: user_id.to_string(),
                    name: member.name().to_owned(),
                    avatar_url: member.avatar_url().map(ToString::to_string),
                    role: match RoomMemberRole::suggested_role_for_power_level(
                        levels.for_user(user_id),
                    ) {
                        RoomMemberRole::Creator | RoomMemberRole::Administrator => {
                            MemberRole::Admin
                        }
                        RoomMemberRole::Moderator => MemberRole::Moderator,
                        RoomMemberRole::User => MemberRole::Member,
                    },
                    is_invited: *member.membership() == MembershipState::Invite,
                    is_own: user_id == own,
                    removable: user_id != own && levels.user_can_kick_user(own, user_id),
                }
            })
            .collect();
        sort_members(&mut members);
        if last.as_ref() != Some(&members) {
            emit(
                events,
                CoreEvent::RoomMembers {
                    room_id: room.room_id().to_string(),
                    members: members.clone(),
                },
            );
            last = Some(members);
        }
        stale.members.notified().await;
        tokio::time::sleep(MEMBER_DELAY).await;
    }
}

/// Wer den Raum verwaltet, steht oben, Eingeladene stehen unten.
fn sort_members(members: &mut [Member]) {
    members.sort_by_cached_key(|member| {
        (
            member.is_invited,
            Reverse(member.role),
            member.name.to_lowercase(),
            member.user_id.clone(),
        )
    });
}

/// Führt eine Änderung aus und meldet ihren Ausgang.
pub(crate) async fn change(
    room: Room,
    settings: Arc<NotificationSettings>,
    stale: Arc<Stale>,
    change: RoomChange,
    events: Events,
) {
    let result = apply(&room, &settings, &change).await;
    // Eigene Push-Regeln meldet das SDK erst mit dem nächsten Sync.
    stale.details.notify_one();
    emit(
        &events,
        CoreEvent::RoomChanged {
            room_id: room.room_id().to_string(),
            change,
            error: result.err().map(|error| explain(&error)),
        },
    );
}

async fn apply(room: &Room, settings: &NotificationSettings, change: &RoomChange) -> Result<()> {
    match change {
        RoomChange::Profile { name, topic } => {
            if let Some(name) = name {
                room.set_name(name.clone()).await?;
            }
            if let Some(topic) = topic {
                room.set_room_topic(topic).await?;
            }
        }
        RoomChange::Avatar(Some(path)) => upload_avatar(room, path).await?,
        RoomChange::Avatar(None) => {
            room.remove_avatar().await?;
        }
        RoomChange::Notifications(Some(mode)) => {
            settings
                .set_room_notification_mode(room.room_id(), (*mode).into())
                .await?;
        }
        RoomChange::Notifications(None) => {
            settings
                .delete_user_defined_room_rules(room.room_id())
                .await?;
        }
        RoomChange::Favourite(favourite) => room.set_is_favourite(*favourite, None).await?,
        RoomChange::Invite(user_id) => {
            let Ok(user_id) = UserId::parse(user_id) else {
                bail!("„{user_id}“ ist keine gültige Matrix-ID");
            };
            room.invite_user_by_id(&user_id).await?;
        }
        RoomChange::Remove(user_id) => room.kick_user(&UserId::parse(user_id)?, None).await?,
        RoomChange::Ban(user_id) => room.ban_user(&UserId::parse(user_id)?, None).await?,
        RoomChange::Unban(user_id) => room.unban_user(&UserId::parse(user_id)?, None).await?,
        RoomChange::EnableEncryption => room.enable_encryption().await?,
    }
    Ok(())
}

async fn upload_avatar(room: &Room, path: &Path) -> Result<()> {
    let (mime, data) = read_avatar(path).await?;
    room.upload_avatar(&mime, data, None).await?;
    Ok(())
}

/// Bilddatei für ein Raum- oder Profilbild, mit erkanntem Typ.
async fn read_avatar(path: &Path) -> Result<(mime_guess::Mime, Vec<u8>)> {
    let unreadable = || format!("{} ist nicht lesbar", path.display());
    let size = tokio::fs::metadata(path)
        .await
        .with_context(unreadable)?
        .len();
    if size > MAX_AVATAR {
        bail!("Das Bild ist größer als {} MB", MAX_AVATAR / 1024 / 1024);
    }
    let data = tokio::fs::read(path).await.with_context(unreadable)?;
    let Some(mime) = media::image_mime(&data) else {
        bail!("Als Bild gehen nur PNG, JPEG, GIF und WebP");
    };
    Ok((mime, data))
}

pub(crate) async fn change_profile(client: Client, change: ProfileChange, events: Events) {
    let result = apply_profile(&client, &change).await;
    let changed = result.is_ok();
    emit(
        &events,
        CoreEvent::ProfileChanged {
            change,
            error: result.err().map(|error| explain(&error)),
        },
    );
    if changed {
        crate::engine::own_profile(client, events).await;
    }
}

async fn apply_profile(client: &Client, change: &ProfileChange) -> Result<()> {
    let account = client.account();
    match change {
        ProfileChange::Name(name) => account.set_display_name(Some(name)).await?,
        ProfileChange::Avatar(Some(path)) => {
            let (mime, data) = read_avatar(path).await?;
            account.upload_avatar(&mime, data).await?;
        }
        ProfileChange::Avatar(None) => account.set_avatar_url(None).await?,
    }
    Ok(())
}

/// Manche Server stellen dem Text den Fehlercode voran.
fn without_code(message: &str) -> &str {
    match message.split_once(": ") {
        Some((code, text)) if code.starts_with("M_") && !code.contains(' ') => text,
        _ => message,
    }
}

/// Fehler für die Anzeige. Bei Ablehnungen zählt nur, was der Server sagt.
fn explain(error: &anyhow::Error) -> String {
    let refusal = error
        .downcast_ref::<matrix_sdk::Error>()
        .and_then(|error| error.as_client_api_error());
    match refusal {
        Some(refusal) => match &refusal.body {
            ErrorBody::Standard(body) => {
                format!("Der Server hat abgelehnt: {}", without_code(&body.message))
            }
            _ => format!("Der Server hat abgelehnt ({})", refusal.status_code),
        },
        None => format!("{error:#}"),
    }
}

impl From<RoomNotificationMode> for NotificationMode {
    fn from(mode: RoomNotificationMode) -> Self {
        match mode {
            RoomNotificationMode::AllMessages => Self::All,
            RoomNotificationMode::MentionsAndKeywordsOnly => Self::Mentions,
            RoomNotificationMode::Mute => Self::Muted,
        }
    }
}

impl From<NotificationMode> for RoomNotificationMode {
    fn from(mode: NotificationMode) -> Self {
        match mode {
            NotificationMode::All => Self::AllMessages,
            NotificationMode::Mentions => Self::MentionsAndKeywordsOnly,
            NotificationMode::Muted => Self::Mute,
        }
    }
}

/// Eigene Push-Regeln, einmal je Sitzung: neue Regeln gelten hier sofort und
/// nicht erst, wenn sie mit dem nächsten Sync zurückkommen.
pub(crate) async fn notification_settings(client: &Client) -> Arc<NotificationSettings> {
    Arc::new(client.notification_settings().await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_are_sorted_by_role_and_name() {
        let member = |name: &str, role, is_invited| Member {
            user_id: format!("@{name}:x"),
            name: name.into(),
            avatar_url: None,
            role,
            is_invited,
            is_own: false,
            removable: false,
        };
        let mut members = [
            member("zoe", MemberRole::Member, true),
            member("Ben", MemberRole::Member, false),
            member("anna", MemberRole::Member, false),
            member("mira", MemberRole::Moderator, false),
            member("tom", MemberRole::Admin, false),
        ];
        sort_members(&mut members);
        let names = members.each_ref().map(|member| member.name.as_str());
        assert_eq!(names, ["tom", "mira", "anna", "Ben", "zoe"]);
    }

    #[test]
    fn error_codes_are_not_shown() {
        assert_eq!(without_code("M_FORBIDDEN: Nein"), "Nein");
        assert_eq!(without_code("Grund: Nein"), "Grund: Nein");
    }

    #[test]
    fn local_errors_keep_their_text() {
        let error = anyhow::anyhow!("innen").context("außen");
        assert_eq!(explain(&error), "außen: innen");
    }
}

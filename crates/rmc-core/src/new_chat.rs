//! Neue Unterhaltungen: Direktnachricht, Raum anlegen, beitreten, Personen suchen.

use anyhow::{Context, Result, anyhow, bail};
use matrix_sdk::ruma::api::client::room::{Visibility, create_room};
use matrix_sdk::ruma::api::error::ErrorKind;
use matrix_sdk::ruma::events::InitialStateEvent;
use matrix_sdk::ruma::events::room::encryption::RoomEncryptionEventContent;
use matrix_sdk::ruma::{
    MatrixToUri, MatrixUri, OwnedRoomOrAliasId, OwnedServerName, RoomOrAliasId, UserId,
    matrix_uri::MatrixId,
};
use matrix_sdk::{Client, Room};

use crate::engine::{Events, emit};
use crate::{CoreEvent, NewRoom, NewRoomRequest, UserHit};

const SEARCH_LIMIT: u64 = 20;

/// Öffnet die vorhandene Direktnachricht mit der Person oder legt eine an.
pub(crate) async fn direct(client: Client, user_id: String, events: Events) {
    let result = async {
        let user = UserId::parse(user_id.trim())
            .context("Eine Matrix-ID sieht so aus: @name:server.org")?;
        if client.user_id() == Some(&user) {
            bail!("Das bist du selbst.");
        }
        if let Some(room) = client.get_dm_room(&user) {
            return Ok(room);
        }
        // Sonst entstünde bei einem Tippfehler ein Raum, dem nie jemand beitritt.
        if let Err(error) = client.account().fetch_user_profile_of(&user).await
            && error.client_api_error_kind() == Some(&ErrorKind::NotFound)
        {
            bail!("{user} gibt es nicht.");
        }
        Ok(client.create_dm(&user).await?)
    };
    finish(result.await, events);
}

pub(crate) async fn create(client: Client, request: NewRoomRequest, events: Events) {
    let result = async {
        let name = request.name.trim();
        if name.is_empty() {
            bail!("Der Raum braucht einen Namen.");
        }
        let mut room = create_room::v3::Request::new();
        room.name = Some(name.to_owned());
        let topic = request.topic.trim();
        room.topic = (!topic.is_empty()).then(|| topic.to_owned());
        if request.public {
            room.preset = Some(create_room::v3::RoomPreset::PublicChat);
            room.visibility = Visibility::Private;
            let alias = request.alias.trim().trim_start_matches('#');
            // Eine vollständige Adresse wird auf den lokalen Teil gekürzt.
            let alias = alias.split_once(':').map_or(alias, |(local, _)| local);
            room.room_alias_name = (!alias.is_empty()).then(|| alias.to_owned());
        } else {
            room.preset = Some(create_room::v3::RoomPreset::PrivateChat);
            if request.encrypted {
                room.initial_state = vec![
                    InitialStateEvent::with_empty_state_key(
                        RoomEncryptionEventContent::with_recommended_defaults(),
                    )
                    .to_raw_any(),
                ];
            }
        }
        Ok(client.create_room(room).await?)
    };
    finish(result.await, events);
}

pub(crate) async fn join(client: Client, target: String, events: Events) {
    let result = async {
        let (room, via) = parse_target(&target)?;
        Ok(client.join_room_by_id_or_alias(&room, &via).await?)
    };
    finish(result.await, events);
}

fn finish(result: Result<Room>, events: Events) {
    let result = result
        .map(|room| NewRoom {
            room_id: room.room_id().to_string(),
            is_space: room.is_space(),
        })
        .map_err(|error| format!("{error:#}"));
    emit(&events, CoreEvent::NewChatFinished(result));
}

/// Raumadresse, Raum-ID oder Einladungslink (`matrix.to`, `matrix:`).
fn parse_target(input: &str) -> Result<(OwnedRoomOrAliasId, Vec<OwnedServerName>)> {
    let input = input.trim();
    let from_id = |id: &MatrixId| match id {
        MatrixId::Room(room) => Some(OwnedRoomOrAliasId::from(room.clone())),
        MatrixId::RoomAlias(alias) => Some(OwnedRoomOrAliasId::from(alias.clone())),
        MatrixId::Event(room, _) => Some(room.clone()),
        _ => None,
    };
    let link = if let Ok(uri) = MatrixToUri::parse(input) {
        from_id(uri.id()).map(|room| (room, uri.via().to_vec()))
    } else if let Ok(uri) = MatrixUri::parse(input) {
        from_id(uri.id()).map(|room| (room, uri.via().to_vec()))
    } else {
        RoomOrAliasId::parse(input)
            .ok()
            .map(|room| (room, Vec::new()))
    };
    link.ok_or_else(|| {
        anyhow!(
            "Gib eine Adresse wie #raum:server.org, eine Raum-ID oder einen Einladungslink ein."
        )
    })
}

/// Sucht im Nutzerverzeichnis des Servers.
pub(crate) async fn search_users(client: Client, query: String, events: Events) {
    let result = client
        .search_users(query.trim(), SEARCH_LIMIT)
        .await
        .map(|response| {
            response
                .results
                .into_iter()
                .filter(|user| client.user_id() != Some(&user.user_id))
                .map(|user| UserHit {
                    name: user
                        .display_name
                        .unwrap_or_else(|| user.user_id.localpart().to_owned()),
                    user_id: user.user_id.to_string(),
                    avatar_url: user.avatar_url.map(|url| url.to_string()),
                })
                .collect()
        })
        .map_err(|error| error.to_string());
    emit(&events, CoreEvent::UserResults { query, result });
}

#[cfg(test)]
mod tests {
    use super::parse_target;

    #[test]
    fn accepts_addresses_ids_and_links() {
        for (input, room) in [
            (" #kueche:example.org ", "#kueche:example.org"),
            ("!abc:example.org", "!abc:example.org"),
            (
                "https://matrix.to/#/%23kueche:example.org",
                "#kueche:example.org",
            ),
            ("matrix:r/kueche:example.org", "#kueche:example.org"),
        ] {
            assert_eq!(parse_target(input).unwrap().0.as_str(), room, "{input}");
        }
        let (_, via) = parse_target("https://matrix.to/#/!abc:a.org?via=b.org").unwrap();
        assert_eq!(via[0].as_str(), "b.org");
    }

    #[test]
    fn rejects_people_and_free_text() {
        assert!(parse_target("kueche").is_err());
        assert!(parse_target("https://matrix.to/#/@anna:example.org").is_err());
    }
}

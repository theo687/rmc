//! Erwähnungen: wer gemeint ist und wo das im Text steht.

use std::ops::Range;
use std::time::Duration;

use matrix_sdk::ruma::matrix_uri::MatrixId;
use matrix_sdk::ruma::{MatrixToUri, MatrixUri, OwnedUserId, UserId};
use matrix_sdk::{Room, RoomMemberships};
use matrix_sdk_ui::timeline::{EventTimelineItem, Message as SdkMessage};

use crate::html;

/// So lange darf das Nachladen der Mitgliederliste das Senden aufhalten.
const MEMBERS_TIMEOUT: Duration = Duration::from_secs(3);

/// Woran Erwähnungen im Text einer Nachricht zu erkennen sind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentionNames {
    /// Eigene Nutzer-ID. Fehlt bei eigenen Nachrichten: sich selbst hebt man
    /// nicht hervor.
    pub own_id: Option<String>,
    /// Namen ohne `@` und ob damit das eigene Konto gemeint ist.
    pub names: Vec<(String, bool)>,
}

impl MentionNames {
    /// Alle Erwähnungen in reinem Text, einschließlich `@`, und ob das eigene
    /// Konto gemeint ist.
    pub fn find(&self, text: &str) -> Vec<(Range<usize>, bool)> {
        scan(text, &self.names)
            .into_iter()
            .map(|(range, &me)| (range, me))
            .collect()
    }

    /// Ob `user` das eigene Konto ist.
    pub(crate) fn is_me(&self, user: &UserId) -> bool {
        self.own_id.as_deref() == Some(user.as_str())
    }
}

/// Sucht `@name` an Wortgrenzen, ohne Rücksicht auf Groß- und Kleinschreibung.
/// Passen mehrere Namen, gewinnt der längste.
fn scan<'a, T>(text: &str, names: &'a [(String, T)]) -> Vec<(Range<usize>, &'a T)> {
    let mut found: Vec<(Range<usize>, &T)> = Vec::new();
    for (at, _) in text.match_indices('@') {
        let inside_word = text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        let inside_previous = found.last().is_some_and(|(range, _)| at < range.end);
        if inside_word || inside_previous {
            continue;
        }
        let rest = &text[at + 1..];
        let best = names
            .iter()
            .filter_map(|(name, target)| Some((prefix_len(rest, name)?, target)))
            .filter(|(len, _)| {
                !rest[*len..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
            .max_by_key(|(len, _)| *len);
        if let Some((len, target)) = best {
            found.push((at..at + 1 + len, target));
        }
    }
    found
}

/// Bytelänge des Anfangs von `text`, der `name` entspricht.
fn prefix_len(text: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let mut rest = text.chars();
    for expected in name.chars() {
        let actual = rest.next()?;
        if actual != expected && !actual.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    Some(text.len() - rest.as_str().len())
}

/// Nutzer hinter einem `matrix.to`- oder `matrix:`-Link.
pub(crate) fn linked_user(href: &str) -> Option<OwnedUserId> {
    let id = match MatrixToUri::parse(href) {
        Ok(uri) => uri.id().clone(),
        Err(_) => MatrixUri::parse(href).ok()?.id().clone(),
    };
    match id {
        MatrixId::User(user) => Some(user),
        _ => None,
    }
}

/// Ob die Nachricht das eigene Konto erwähnt und woran das im Text zu sehen ist.
pub(crate) async fn describe(
    event: &EventTimelineItem,
    message: &SdkMessage,
    room: &Room,
) -> (bool, MentionNames) {
    let own_user = room.own_user_id();
    let from_other = !event.is_own();
    let mut found = MentionNames {
        own_id: from_other.then(|| own_user.to_string()),
        names: Vec::new(),
    };
    let mentioned = match message.mentions() {
        Some(mentions) => {
            for user in &mentions.user_ids {
                let me = from_other && user == own_user;
                add_names(&mut found.names, room, user, me).await;
            }
            // Den ganzen Raum darf nicht jeder rufen.
            let everyone = mentions.room
                && room
                    .power_levels_or_default()
                    .await
                    .user_can_trigger_room_notification(event.sender());
            if everyone {
                found.names.push(("room".to_owned(), from_other));
            }
            from_other && (everyone || mentions.user_ids.contains(own_user))
        }
        // Ältere Clients schicken kein `m.mentions`: dann zählen der Link auf
        // das eigene Konto und die Push-Regeln.
        None => {
            let linked = html::formatted_body(message.msgtype())
                .is_some_and(|html| html::links_to(&html, own_user));
            let mut own = MentionNames {
                own_id: found.own_id.clone(),
                names: Vec::new(),
            };
            add_names(&mut own.names, room, own_user, true).await;
            // Neuere Server haben keine Push-Regel mehr für Namen im Text.
            let named = !own.find(message.body()).is_empty();
            let mentioned = from_other && (linked || named || event.is_highlighted());
            if mentioned {
                found = own;
            }
            mentioned
        }
    };
    (mentioned, found)
}

async fn add_names(names: &mut Vec<(String, bool)>, room: &Room, user: &UserId, me: bool) {
    if let Ok(Some(member)) = room.get_member_no_sync(user).await
        && let Some(name) = member.display_name()
    {
        names.push((bare(name).to_owned(), me));
    }
    names.push((user.localpart().to_owned(), me));
    names.push((bare(user.as_str()).to_owned(), me));
}

fn bare(name: &str) -> &str {
    name.trim().trim_start_matches('@')
}

/// Wen man in einem Raum mit `@name` erwähnen kann.
#[derive(Clone, Debug, Default)]
pub(crate) struct Directory(Vec<(String, OwnedUserId)>);

impl Directory {
    /// Lädt die Mitglieder nur, wenn `text` überhaupt jemanden erwähnen könnte.
    pub(crate) async fn load(room: &Room, text: &str) -> Self {
        if !text.contains('@') {
            return Self::default();
        }
        let wanted = RoomMemberships::ACTIVE;
        let members = match tokio::time::timeout(MEMBERS_TIMEOUT, room.members(wanted)).await {
            Ok(Ok(members)) => members,
            // Ohne Netz zählt, wer schon bekannt ist.
            _ => room.members_no_sync(wanted).await.unwrap_or_default(),
        };
        Self::new(
            members
                .iter()
                .filter(|member| member.user_id() != room.own_user_id())
                .map(|member| (member.display_name(), member.user_id())),
        )
    }

    fn new<'a>(members: impl Iterator<Item = (Option<&'a str>, &'a UserId)>) -> Self {
        let mut names: Vec<(String, OwnedUserId)> = Vec::new();
        for (display_name, user) in members {
            let mut own = vec![bare(user.as_str()), user.localpart()];
            own.extend(display_name.map(bare));
            own.sort_unstable();
            own.dedup();
            names.extend(
                own.into_iter()
                    .map(|name| (name.to_owned(), user.to_owned())),
            );
        }
        // Ein Name, den mehrere tragen, erwähnt niemanden, statt den Falschen.
        let lower: Vec<String> = names.iter().map(|(name, _)| name.to_lowercase()).collect();
        let shared = |index: usize| {
            lower
                .iter()
                .zip(&names)
                .any(|(name, (_, user))| *name == lower[index] && *user != names[index].1)
        };
        Self(
            (0..names.len())
                .filter(|&index| !lower[index].is_empty() && !shared(index))
                .map(|index| names[index].clone())
                .collect(),
        )
    }

    /// Fundstellen und die Gemeinten.
    pub(crate) fn find(&self, text: &str) -> Vec<(Range<usize>, &OwnedUserId)> {
        scan(text, &self.0)
    }

    #[cfg(test)]
    pub(crate) fn of(members: &[(&str, &str)]) -> Self {
        let users: Vec<(&str, OwnedUserId)> = members
            .iter()
            .map(|(name, id)| (*name, UserId::parse(*id).unwrap()))
            .collect();
        Self::new(users.iter().map(|(name, id)| (Some(*name), &**id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[(&str, bool)]) -> MentionNames {
        MentionNames {
            own_id: Some("@du:demo".into()),
            names: names.iter().map(|(n, me)| ((*n).into(), *me)).collect(),
        }
    }

    fn texts<'a>(names: &MentionNames, text: &'a str) -> Vec<(&'a str, bool)> {
        names
            .find(text)
            .into_iter()
            .map(|(range, me)| (&text[range], me))
            .collect()
    }

    #[test]
    fn finds_names_at_word_boundaries() {
        let names = names(&[("du", true), ("Ben", false), ("Jörg Öl", false)]);
        assert_eq!(
            texts(&names, "@du und @ben, auch @JÖRG öl!"),
            [("@du", true), ("@ben", false), ("@JÖRG öl", false)]
        );
        assert_eq!(texts(&names, "@dunkel, mail@du.de, @Benno, @, du"), []);
    }

    #[test]
    fn the_longest_name_wins() {
        let names = names(&[("anna", false), ("anna:demo", false), ("anna lena", true)]);
        assert_eq!(
            texts(&names, "@anna:demo @anna lena @anna"),
            [
                ("@anna:demo", false),
                ("@anna lena", true),
                ("@anna", false)
            ]
        );
    }

    #[test]
    fn recognises_links_to_people_only() {
        for link in [
            "https://matrix.to/#/@anna:demo",
            "https://matrix.to/#/%40anna%3Ademo",
            "matrix:u/anna:demo",
        ] {
            assert_eq!(linked_user(link).unwrap(), "@anna:demo", "{link}");
        }
        for link in [
            "https://matrix.to/#/#raum:demo",
            "https://example.org/@anna",
        ] {
            assert_eq!(linked_user(link), None, "{link}");
        }
    }

    #[test]
    fn shared_names_mention_nobody() {
        let members = Directory::of(&[("Anna", "@a:demo"), ("anna", "@b:demo")]);
        assert!(members.find("@Anna").is_empty());
        assert_eq!(members.find("@a").len(), 1);
        assert_eq!(members.find("hallo @b:demo!")[0].1, "@b:demo");
    }
}

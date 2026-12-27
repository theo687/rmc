//! Testdaten ohne Server, inklusive Lasttest mit 10.000 Nachrichten.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use rmc_core::{
    Attachment, AttachmentKind, Command, CoreEvent, Emoji, ListDiff, MentionNames, Message,
    Reaction, RecoveryState, ReplyPreview, RoomSummary, SearchHit, Secret, SendState, SessionState,
    Space, SyncState, TimelineItem, TimelineKind, VerificationState,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::{app::CommandSink, format};

const LOAD_TEST_MESSAGES: usize = 10_000;
/// Raum der Testdaten.
struct DemoRoom {
    id: &'static str,
    name: &'static str,
    /// Letzte Nachricht, ihr Absender und ihr Alter in Minuten.
    preview: &'static str,
    sender: &'static str,
    age: u64,
    unread: u64,
    mentions: u64,
    encrypted: bool,
}

const ROOMS: [DemoRoom; 6] = [
    DemoRoom {
        id: "!pi:demo",
        name: "Raspberry Pi",
        preview: "Läuft wieder, jede Nacht um drei.",
        sender: "Du",
        age: 17,
        unread: 0,
        mentions: 0,
        encrypted: true,
    },
    DemoRoom {
        id: "!team:demo",
        name: "Projektteam",
        preview: "@du liest du noch gegen?",
        sender: "Ben",
        age: 29,
        unread: 4,
        mentions: 1,
        encrypted: false,
    },
    DemoRoom {
        id: "!anna:demo",
        name: "Anna",
        preview: "Bis später!",
        sender: "Du",
        age: 15,
        unread: 0,
        mentions: 0,
        encrypted: true,
    },
    DemoRoom {
        id: "!geo:demo",
        name: "Geopolitik",
        preview: "Neuer Artikel liegt im Raum.",
        sender: "Mira",
        age: 115,
        unread: 1,
        mentions: 0,
        encrypted: false,
    },
    DemoRoom {
        id: "!ai:demo",
        name: "Agentische Systeme",
        preview: "@du so startet er:",
        sender: "Anna",
        age: 1440,
        unread: 0,
        mentions: 0,
        encrypted: true,
    },
    DemoRoom {
        id: LOAD_TEST_ROOM,
        name: "Lasttest (10.000 Nachrichten)",
        preview: "#10000 Kurzes Update.",
        sender: "Anna",
        age: 1530,
        unread: 0,
        mentions: 0,
        encrypted: true,
    },
];
/// Hier darf man auch Nachrichten anderer löschen.
const MODERATED_ROOM: &str = "!team:demo";
const LOAD_TEST_ROOM: &str = "!load:demo";
const BODIES: [&str; 6] = [
    "Kurzes Update.",
    "Äpfel, Öl und Übermut: Umlaute und ß werden sauber dargestellt.",
    "Emoji-Test 🚀🎉👨‍👩‍👧 läuft.",
    "Eine längere Nachricht, die über mehrere Zeilen umbricht, damit die Liste Zeilen \
     unterschiedlicher Höhe messen muss. Dabei soll das Scrollen flüssig bleiben und die \
     Position beim Nachladen stabil sein. Markiere den Text und kopiere ihn.",
    "Zeile eins\nZeile zwei\nZeile drei",
    "https://matrix.org",
];

const DEMO_IMAGE: &[u8] = include_bytes!("../assets/demo.jpg");

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

const FORMATTED: &str = "<h3>Stand zum Release</h3>\
    <p><strong>Fett</strong>, <em>kursiv</em>, <u>unterstrichen</u>, <del>gestrichen</del>, \
    <code>inline_code()</code> und ein <a href=\"https://matrix.org\">Link</a>.</p>\
    <ul><li>erster Punkt</li><li>zweiter Punkt<ol><li>verschachtelt</li></ol></li></ul>\
    <blockquote><p>Ein Zitat</p></blockquote>\
    <pre><code class=\"language-rust\">fn main() {\n    println!(\"Hallo\");\n}\n</code></pre>\
    <table><thead><tr><th>Ziel</th><th>Status</th></tr></thead>\
    <tbody><tr><td>Windows</td><td>ok</td></tr></tbody></table>\
    <p><a href=\"https://matrix.to/#/@ben:demo\">Ben</a> und @du sind erwähnt.</p>\
    <p><span data-mx-spoiler=\"Ende\">Der Gärtner war es.</span> 👍</p>";

/// Woran Erwähnungen in den Testgesprächen zu erkennen sind.
fn mention_names(is_own: bool) -> MentionNames {
    let mut names: Vec<_> = ["Anna", "Ben", "Mira"]
        .map(|name| (name.to_owned(), false))
        .into();
    names.push(("du".into(), !is_own));
    MentionNames {
        own_id: (!is_own).then(|| "@du:demo".into()),
        names,
    }
}

fn message(room: &str, index: usize, count: usize, now: u64) -> TimelineItem {
    let (sender_id, sender_name, is_own) = match (index / 3) % 3 {
        0 => ("@anna:demo", "Anna", false),
        1 => ("@ben:demo", "Ben", false),
        _ => ("@du:demo", "Du", true),
    };
    TimelineItem {
        key: format!("{room}-{index}"),
        kind: TimelineKind::Message(Message {
            sender_id: sender_id.into(),
            sender_name: sender_name.into(),
            sender_avatar: None,
            body: format!(
                "#{} {}",
                index + 1,
                BODIES[(index * 7 + index / 5) % BODIES.len()]
            ),
            // Die letzte Nachricht zeigt, was an Formatierung möglich ist.
            formatted: (index + 1 == count).then(|| FORMATTED.into()),
            mentioned: !is_own && index + 1 == count,
            mention_names: mention_names(is_own),
            timestamp_ms: now - (count - index) as u64 * 60_000,
            is_own,
            edited: index % 37 == 5,
            editable: is_own,
            send_state: SendState::Sent,
            reactions: if index % 11 == 4 {
                vec![Reaction {
                    key: "👍".into(),
                    count: 2,
                    mine: index.is_multiple_of(2),
                }]
            } else {
                Vec::new()
            },
            reply_to: (index % 23 == 7).then(|| ReplyPreview {
                sender_name: "Anna".into(),
                body: "Kurzes Update.".into(),
            }),
            attachment: (index % 41 == 9).then(|| Attachment {
                kind: AttachmentKind::File,
                filename: "Bericht.pdf".into(),
                mime: Some("application/pdf".into()),
                size: Some(482_000),
                width: None,
                height: None,
            }),
        }),
    }
}

/// Eine Nachricht der Testgespräche; alles Übrige ergibt sich daraus.
fn say(from: &str, now: u64, minutes: u64, body: &str) -> Message {
    let sender_id = format!("@{}:demo", from.to_lowercase());
    let is_own = from == "Du";
    let mention_names = mention_names(is_own);
    Message {
        sender_id,
        sender_name: from.into(),
        sender_avatar: None,
        body: body.into(),
        formatted: None,
        mentioned: mention_names.find(body).iter().any(|&(_, me)| me),
        mention_names,
        timestamp_ms: now - minutes * 60_000,
        is_own,
        edited: false,
        editable: is_own,
        send_state: SendState::Sent,
        reactions: Vec::new(),
        reply_to: None,
        attachment: None,
    }
}

fn reaction(key: &str, count: u32, mine: bool) -> Reaction {
    Reaction {
        key: key.into(),
        count,
        mine,
    }
}

fn report() -> Option<Attachment> {
    Some(Attachment {
        kind: AttachmentKind::File,
        filename: "Bericht.pdf".into(),
        mime: Some("application/pdf".into()),
        size: Some(482_000),
        width: None,
        height: None,
    })
}

const AGENT_CODE: &str = "@du so startet er:\n\n```python\nfrom agent import Agent\n\n\
                          for step in Agent(\"prüfer\").run():\n    print(step)\n```\n\n\
                          Oder kurz:\n\n```\nmake run\n```";

/// Gespräche und die Stelle, ab der sie ungelesen sind.
fn messages(room: &str, now: u64) -> (Vec<Message>, Option<usize>) {
    let say = |from: &str, minutes, body: &str| say(from, now, minutes, body);
    match room {
        "!pi:demo" => (
            vec![
                say(
                    "Ben",
                    1473,
                    "Der Pi läuft seit gestern dauerhaft über 70 Grad. Hat jemand am Gehäuse \
                     etwas geändert?",
                ),
                Message {
                    edited: true,
                    ..say(
                        "Du",
                        1466,
                        "Der Lüfter hing. Neu eingesetzt, seitdem ist Ruhe.",
                    )
                },
                Message {
                    attachment: Some(Attachment {
                        kind: AttachmentKind::Image,
                        filename: "gehaeuse.jpg".into(),
                        mime: Some("image/jpeg".into()),
                        size: Some(DEMO_IMAGE.len() as u64),
                        width: Some(720),
                        height: Some(440),
                    }),
                    ..say("Du", 1465, "gehaeuse.jpg")
                },
                Message {
                    reactions: vec![reaction("👍", 2, true), reaction("🎉", 1, false)],
                    ..say("Anna", 54, "Sauber, das sind gut 20 Grad weniger.")
                },
                say(
                    "Anna",
                    53,
                    "Im Bericht stehen die Messwerte der letzten Woche:",
                ),
                Message {
                    attachment: report(),
                    ..say("Anna", 53, "Bericht.pdf")
                },
                Message {
                    reply_to: Some(ReplyPreview {
                        sender_name: "Anna".into(),
                        body: "Sauber, das sind gut 20 Grad weniger.".into(),
                    }),
                    ..say(
                        "Ben",
                        23,
                        "@du dann können wir das Backup wieder einschalten, oder?",
                    )
                },
                say("Du", 17, "Läuft wieder, jede Nacht um drei."),
            ],
            Some(6),
        ),
        "!team:demo" => (
            vec![
                say(
                    "Ben",
                    37,
                    "Der Bericht ist fertig. Ich habe die Zahlen aus dem letzten Treffen ergänzt.",
                ),
                Message {
                    attachment: report(),
                    ..say("Ben", 37, "Bericht.pdf")
                },
                say("Du", 34, "Danke @Ben, ich lese den Bericht gleich."),
                Message {
                    reactions: vec![reaction("👀", 1, false)],
                    ..say(
                        "Anna",
                        31,
                        "Die Einleitung gefällt mir. Nur die Überschrift auf Seite zwei ist noch \
                         zu lang.",
                    )
                },
                say("Ben", 29, "@du liest du noch gegen?"),
            ],
            Some(3),
        ),
        "!anna:demo" => (
            vec![
                say("Anna", 51, "Hast du heute Abend Zeit?"),
                say("Du", 48, "Ja, ab sieben. Soll ich etwas mitbringen?"),
                Message {
                    reactions: vec![reaction("😂", 1, true)],
                    ..say("Anna", 44, "Nur gute Laune.")
                },
                Message {
                    send_state: SendState::Failed,
                    ..say("Du", 42, "Bin unterwegs, kein Empfang.")
                },
                Message {
                    send_state: SendState::Pending,
                    ..say("Du", 15, "Bis später!")
                },
            ],
            None,
        ),
        "!geo:demo" => (
            vec![say("Mira", 115, "Neuer Artikel liegt im Raum.")],
            Some(0),
        ),
        "!ai:demo" => (
            vec![
                say("Anna", 1455, "Der zweite Agent prüft jetzt den ersten."),
                Message {
                    reactions: vec![reaction("😂", 2, false)],
                    ..say("Du", 1450, "Und wer prüft den zweiten?")
                },
                Message {
                    formatted: rmc_core::markdown_html(AGENT_CODE),
                    ..say("Anna", 1440, AGENT_CODE)
                },
            ],
            None,
        ),
        _ => (Vec::new(), None),
    }
}

/// Timeline eines Raums samt Tagen, Lesemarke und Hinweis.
fn conversation(room: &str, now: u64) -> Vec<TimelineItem> {
    let item = |key: String, kind| TimelineItem {
        key: format!("{room}-{key}"),
        kind,
    };
    let (messages, unread_from) = messages(room, now);
    if messages.is_empty() {
        return vec![item(
            "hinweis".into(),
            TimelineKind::Notice {
                text: "Du bist dem Raum beigetreten.".into(),
            },
        )];
    }
    let mut items = Vec::new();
    let mut last_day = String::new();
    for (index, message) in messages.into_iter().enumerate() {
        let timestamp_ms = message.timestamp_ms;
        let day = format::day(timestamp_ms);
        if day != last_day {
            last_day = day;
            items.push(item(
                format!("tag-{index}"),
                TimelineKind::DayDivider { timestamp_ms },
            ));
        }
        if unread_from == Some(index) {
            items.push(item("gelesen".into(), TimelineKind::ReadMarker));
        }
        items.push(item(index.to_string(), TimelineKind::Message(message)));
    }
    items
}

fn rooms() -> Vec<RoomSummary> {
    let now = now_ms();
    ROOMS
        .iter()
        .map(|room| RoomSummary {
            id: room.id.into(),
            name: room.name.into(),
            avatar_url: (room.name == "Raspberry Pi").then(|| "mxc://demo/bild".into()),
            unread: room.unread,
            mentions: room.mentions,
            last_message: Some(room.preview.into()),
            last_sender: Some(room.sender.into()),
            last_is_own: room.sender == "Du",
            last_activity_ms: Some(now - room.age * 60_000),
            is_direct: room.name == "Anna",
            is_encrypted: room.encrypted,
            is_invite: false,
        })
        .collect()
}

/// Timelines der geöffneten Räume, damit Bearbeiten und Reagieren wirken.
#[derive(Default)]
struct Demo {
    timelines: HashMap<String, Vec<TimelineItem>>,
    sent: usize,
    joined: Vec<String>,
    left: Vec<String>,
}

impl Demo {
    /// Ändert eine Nachricht und liefert das passende `Set`-Diff.
    fn change(
        &mut self,
        room_id: String,
        key: &str,
        apply: impl FnOnce(&mut Message),
    ) -> Vec<CoreEvent> {
        let Some(items) = self.timelines.get_mut(&room_id) else {
            return Vec::new();
        };
        let Some(index) = items.iter().position(|item| item.key == key) else {
            return Vec::new();
        };
        let TimelineKind::Message(message) = &mut items[index].kind else {
            return Vec::new();
        };
        apply(message);
        let value = items[index].clone();
        vec![CoreEvent::Timeline {
            room_id,
            diffs: vec![ListDiff::Set { index, value }],
        }]
    }
}

impl Demo {
    /// Ersetzt eine Nachricht durch den Platzhalter; nicht gesendete verschwinden.
    fn delete(&mut self, room_id: String, key: &str) -> Vec<CoreEvent> {
        let Some(items) = self.timelines.get_mut(&room_id) else {
            return Vec::new();
        };
        let Some(index) = items.iter().position(|item| item.key == key) else {
            return Vec::new();
        };
        let TimelineKind::Message(message) = &items[index].kind else {
            return Vec::new();
        };
        if !message.is_own && room_id != MODERATED_ROOM {
            return vec![CoreEvent::Error {
                message: "In diesem Raum darfst du nur eigene Nachrichten löschen".into(),
            }];
        }
        let diff = if message.send_state == SendState::Sent {
            let value = TimelineItem {
                key: key.to_owned(),
                kind: TimelineKind::Notice {
                    text: "Nachricht gelöscht".into(),
                },
            };
            ListDiff::Set { index, value }
        } else {
            ListDiff::Remove { index }
        };
        diff.clone().apply(items);
        vec![CoreEvent::Timeline {
            room_id,
            diffs: vec![diff],
        }]
    }
}

fn toggle(reactions: &mut Vec<Reaction>, key: String) {
    match reactions.iter().position(|reaction| reaction.key == key) {
        Some(index) => {
            let reaction = &mut reactions[index];
            reaction.mine = !reaction.mine;
            reaction.count = if reaction.mine {
                reaction.count + 1
            } else {
                reaction.count - 1
            };
            if reaction.count == 0 {
                reactions.remove(index);
            }
        }
        None => reactions.push(Reaction {
            key,
            count: 1,
            mine: true,
        }),
    }
}

/// Raumliste samt einer Einladung, abzüglich verlassener Räume.
fn room_list(joined: &[String], left: &[String]) -> CoreEvent {
    let mut values = rooms();
    values.push(RoomSummary {
        id: "!einladung:demo".into(),
        name: "Lesekreis".into(),
        avatar_url: None,
        unread: 0,
        mentions: 0,
        last_message: None,
        last_sender: None,
        last_is_own: false,
        last_activity_ms: None,
        is_direct: false,
        is_encrypted: false,
        is_invite: true,
    });
    for room in &mut values {
        room.is_invite &= !joined.contains(&room.id);
    }
    values.retain(|room| !left.contains(&room.id));
    CoreEvent::RoomList(vec![ListDiff::Reset { values }])
}

fn respond(command: Command, demo: &mut Demo) -> Vec<CoreEvent> {
    let login = |device_verified, recovery| {
        vec![
            CoreEvent::Session(SessionState::LoggedIn {
                user_id: "@du:demo".into(),
            }),
            CoreEvent::Sync(SyncState::Running),
            room_list(&[], &[]),
            CoreEvent::Spaces(vec![Space {
                id: "!technik:demo".into(),
                name: "Technik".into(),
                avatar_url: None,
                level: 0,
                room_ids: vec!["!pi:demo".into(), "!ai:demo".into()],
            }]),
            CoreEvent::Encryption {
                device_verified,
                recovery,
            },
        ]
    };
    match command {
        Command::RestoreSession => login(false, RecoveryState::Incomplete),
        // Zeigt nach dem Abmelden den anderen Fall: noch kein Backup.
        Command::Login { .. } => login(true, RecoveryState::Disabled),
        Command::Logout => vec![CoreEvent::Session(SessionState::LoggedOut)],
        Command::OpenRoom { room_id } => {
            let now = now_ms();
            let values = if room_id == LOAD_TEST_ROOM {
                (0..LOAD_TEST_MESSAGES)
                    .map(|i| message(&room_id, i, LOAD_TEST_MESSAGES, now))
                    .collect::<Vec<_>>()
            } else {
                conversation(&room_id, now)
            };
            demo.timelines.insert(room_id.clone(), values.clone());
            vec![
                CoreEvent::Timeline {
                    diffs: vec![ListDiff::Reset { values }],
                    room_id: room_id.clone(),
                },
                CoreEvent::RoomPermissions {
                    delete_others: room_id == MODERATED_ROOM,
                    room_id: room_id.clone(),
                },
                CoreEvent::Pagination {
                    room_id,
                    loading: false,
                    reached_start: true,
                },
            ]
        }
        Command::SendText {
            room_id,
            body,
            reply_to,
        } => {
            demo.sent += 1;
            let reply_to = reply_to.and_then(|key| {
                let item = demo
                    .timelines
                    .get(&room_id)?
                    .iter()
                    .find(|i| i.key == key)?;
                match &item.kind {
                    TimelineKind::Message(message) => Some(ReplyPreview {
                        sender_name: message.sender_name.clone(),
                        body: message.body.clone(),
                    }),
                    _ => None,
                }
            });
            let value = TimelineItem {
                key: format!("{room_id}-sent-{}", demo.sent),
                kind: TimelineKind::Message(Message {
                    formatted: rmc_core::markdown_html(&body),
                    reply_to,
                    ..say("Du", now_ms(), 0, &body)
                }),
            };
            if let Some(items) = demo.timelines.get_mut(&room_id) {
                items.push(value.clone());
            }
            vec![CoreEvent::Timeline {
                room_id,
                diffs: vec![ListDiff::PushBack { value }],
            }]
        }
        Command::RequestVerification | Command::AcceptVerification => {
            let emojis = [
                ("🐶", "Dog"),
                ("🔑", "Key"),
                ("🚀", "Rocket"),
                ("🌍", "Globe"),
                ("🎩", "Hat"),
                ("🍕", "Pizza"),
                ("🎸", "Guitar"),
            ]
            .map(|(symbol, description)| Emoji {
                symbol: symbol.into(),
                description: description.into(),
            });
            vec![CoreEvent::Verification(VerificationState::Emojis(
                emojis.into(),
            ))]
        }
        Command::ConfirmVerification | Command::Recover { .. } => vec![
            CoreEvent::Verification(VerificationState::Done),
            CoreEvent::Encryption {
                device_verified: true,
                recovery: RecoveryState::Enabled,
            },
        ],
        Command::CancelVerification => {
            vec![CoreEvent::Verification(VerificationState::Cancelled {
                reason: "Vom Nutzer abgebrochen".into(),
            })]
        }
        Command::EnableRecovery => vec![
            CoreEvent::RecoveryKey {
                key: Secret("EsTD 4mQ7 rK2x Wn8p Yc5v Hb3t Lg9s Zf6j Qa1d Xe4u Ro7k Ti2w".into()),
            },
            CoreEvent::Encryption {
                device_verified: true,
                recovery: RecoveryState::Enabled,
            },
        ],
        Command::DeleteMessage { room_id, key } => demo.delete(room_id, &key),
        Command::EditText { room_id, key, body } => demo.change(room_id, &key, |message| {
            message.formatted = rmc_core::markdown_html(&body);
            message.body = body;
            message.edited = true;
        }),
        Command::ToggleReaction {
            room_id,
            key,
            reaction,
        } => demo.change(room_id, &key, |message| {
            toggle(&mut message.reactions, reaction);
        }),
        Command::AcceptInvite { room_id } => {
            demo.joined.push(room_id);
            vec![room_list(&demo.joined, &demo.left)]
        }
        Command::LeaveRoom { room_id } => {
            demo.left.push(room_id);
            vec![room_list(&demo.joined, &demo.left)]
        }
        Command::FetchThumbnail { room_id, key } => vec![CoreEvent::Thumbnail {
            room_id,
            key,
            data: Some(Arc::new(DEMO_IMAGE.to_vec())),
        }],
        Command::SaveAttachment {
            room_id, key, path, ..
        } => vec![CoreEvent::AttachmentSaved { room_id, key, path }],
        Command::Search { query, room_id } => {
            let needle = query.to_lowercase();
            let results = demo
                .timelines
                .iter()
                .filter(|(id, _)| room_id.as_ref().is_none_or(|room| room == *id))
                .flat_map(|(id, items)| items.iter().map(move |item| (id, item)))
                .filter_map(|(id, item)| {
                    let TimelineKind::Message(message) = &item.kind else {
                        return None;
                    };
                    message
                        .body
                        .to_lowercase()
                        .contains(&needle)
                        .then(|| SearchHit {
                            room_id: id.clone(),
                            event_id: item.key.clone(),
                            sender_name: message.sender_name.clone(),
                            body: message.body.clone(),
                            timestamp_ms: message.timestamp_ms,
                        })
                })
                .take(50)
                .collect();
            vec![CoreEvent::SearchResults {
                query,
                results,
                incomplete: false,
            }]
        }
        Command::FetchAvatar { url } => vec![CoreEvent::Avatar {
            url,
            data: Some(Arc::new(DEMO_IMAGE.to_vec())),
        }],
        Command::SendFile { .. }
        | Command::CloseRoom { .. }
        | Command::PaginateBack { .. }
        | Command::Shutdown => Vec::new(),
    }
}

/// Ersatz für den Kern: beantwortet jeden Befehl sofort mit Testdaten.
pub fn start() -> (CommandSink, UnboundedReceiver<CoreEvent>) {
    let (events, receiver) = unbounded_channel();
    let demo = RefCell::new(Demo::default());
    let sink: CommandSink = Rc::new(move |command| {
        for event in respond(command, &mut demo.borrow_mut()) {
            // Schlägt nur beim Beenden fehl.
            let _ = events.send(event);
        }
    });
    (sink, receiver)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(demo: &mut Demo, room_id: &str) {
        let room_id = room_id.into();
        respond(Command::OpenRoom { room_id }, demo);
    }

    fn delete(demo: &mut Demo, room_id: &str, index: usize) -> Vec<CoreEvent> {
        let key = demo.timelines[room_id][index].key.clone();
        let room_id = room_id.into();
        respond(Command::DeleteMessage { room_id, key }, demo)
    }

    fn position(demo: &Demo, room_id: &str, wanted: impl Fn(&Message) -> bool) -> usize {
        demo.timelines[room_id]
            .iter()
            .position(|item| matches!(&item.kind, TimelineKind::Message(m) if wanted(m)))
            .unwrap()
    }

    #[test]
    fn deleted_messages_leave_a_placeholder() {
        let mut demo = Demo::default();
        open(&mut demo, "!pi:demo");
        let own = position(&demo, "!pi:demo", |m| m.is_own);
        let count = demo.timelines["!pi:demo"].len();
        delete(&mut demo, "!pi:demo", own);
        assert_eq!(demo.timelines["!pi:demo"].len(), count);
        assert!(matches!(
            &demo.timelines["!pi:demo"][own].kind,
            TimelineKind::Notice { text } if text == "Nachricht gelöscht"
        ));
    }

    #[test]
    fn unsent_messages_disappear() {
        let mut demo = Demo::default();
        open(&mut demo, "!anna:demo");
        let failed = position(&demo, "!anna:demo", |m| m.send_state == SendState::Failed);
        let count = demo.timelines["!anna:demo"].len();
        delete(&mut demo, "!anna:demo", failed);
        assert_eq!(demo.timelines["!anna:demo"].len(), count - 1);
    }

    #[test]
    fn foreign_messages_need_the_right_to_delete() {
        let mut demo = Demo::default();
        for (room_id, allowed) in [("!pi:demo", false), (MODERATED_ROOM, true)] {
            open(&mut demo, room_id);
            let foreign = position(&demo, room_id, |m| !m.is_own);
            let refused = matches!(
                delete(&mut demo, room_id, foreign).as_slice(),
                [CoreEvent::Error { .. }]
            );
            assert_eq!(refused, !allowed, "{room_id}");
        }
    }
}

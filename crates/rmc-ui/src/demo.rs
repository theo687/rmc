//! Testdaten ohne Server, inklusive Lasttest mit 10.000 Nachrichten.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use rmc_core::{
    Attachment, AttachmentKind, Command, CoreEvent, Emoji, ListDiff, Message, Reaction,
    RecoveryState, ReplyPreview, RoomSummary, SearchHit, Secret, SendState, SessionState, Space,
    SyncState, TimelineItem, TimelineKind, VerificationState,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::app::CommandSink;

const LOAD_TEST_MESSAGES: usize = 10_000;
const ROOMS: [(&str, &str); 6] = [
    ("!load:demo", "Lasttest (10.000 Nachrichten)"),
    ("!team:demo", "Projektteam"),
    ("!pi:demo", "Raspberry Pi"),
    ("!geo:demo", "Geopolitik"),
    ("!ai:demo", "Agentische Systeme"),
    ("!anna:demo", "Anna"),
];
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

/// Letzte Nachricht und ihr Alter in Minuten je Raum.
const PREVIEWS: [&str; 6] = [
    "Kurzes Update.",
    "@du bringst du wieder den Kuchen mit? 🍰",
    "Das neue Gehäuse passt perfekt.",
    "Neuer Artikel zum Thema, sehr lesenswert.",
    "Zeile eins\nZeile zwei",
    "Bis morgen!",
];
const AGES: [u64; 6] = [1, 5, 95, 1500, 4400, 21_000];

/// Gespräch für die übrigen Räume: Absender (`d` bist du), Minuten vor jetzt, Text.
const CONVERSATION: [(&str, u64, &str); 13] = [
    (
        "anna",
        1512,
        "Guten Morgen! Ich habe die Notizen vom Treffen aufgeräumt.",
    ),
    (
        "anna",
        1511,
        "Der Bericht hängt hier dran, schaut gern noch mal drüber.",
    ),
    ("ben", 1495, "Danke dir! Lese ich heute Nachmittag."),
    (
        "d",
        1490,
        "Sieht gut aus. Bei Punkt 3 fehlt mir noch eine Zahl, die trage ich nach.",
    ),
    (
        "clara",
        74,
        "Kleines Update vom Wochenende: Wir waren oben am See und hatten den \
      ganzen Weg für uns. Falls ihr im Frühjahr Zeit habt, sollten wir das zusammen \
      wiederholen. Mit dem Zug ist man in gut zwei Stunden dort.",
    ),
    ("clara", 73, "[Bild] see.jpg"),
    ("ben", 70, "Oh wie schön 😍 Ich bin dabei!"),
    (
        "d",
        66,
        "Ich auch. Vorschläge:\n1. letztes Märzwochenende\n2. Ostern\n3. einfach spontan",
    ),
    ("anna", 58, "Ostern klappt bei mir nicht, sonst alles."),
    (
        "ben",
        12,
        "Dann nehmen wir das Märzwochenende. Ich schaue nach Zügen.",
    ),
    ("ben", 11, "https://matrix.org"),
    ("anna", 6, "Perfekt, danke fürs Kümmern!"),
    ("anna", 5, "@du bringst du wieder den Kuchen mit? 🍰"),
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
    <p><span data-mx-spoiler=\"Ende\">Der Gärtner war es.</span> 👍</p>";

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
            body: format!(
                "#{} {}",
                index + 1,
                BODIES[(index * 7 + index / 5) % BODIES.len()]
            ),
            // Die letzte Nachricht zeigt, was an Formatierung möglich ist.
            formatted: (index + 1 == count).then(|| FORMATTED.into()),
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

/// Gespräch mit Tagen, Lesemarke, Hinweis, Antwort, Bild und Datei.
fn conversation(room: &str, now: u64) -> Vec<TimelineItem> {
    let item = |key: &str, kind| TimelineItem {
        key: format!("{room}-{key}"),
        kind,
    };
    let at = |minutes: u64| now - minutes * 60_000;
    let mut items = vec![
        item(
            "tag-1",
            TimelineKind::DayDivider {
                timestamp_ms: at(1512),
            },
        ),
        item(
            "hinweis",
            TimelineKind::Notice {
                text: "Clara ist dem Raum beigetreten".into(),
            },
        ),
    ];
    for (index, (sender, minutes, body)) in CONVERSATION.into_iter().enumerate() {
        match index {
            4 => items.push(item(
                "tag-2",
                TimelineKind::DayDivider {
                    timestamp_ms: at(minutes),
                },
            )),
            9 => items.push(item("gelesen", TimelineKind::ReadMarker)),
            _ => {}
        }
        let (sender_id, sender_name) = match sender {
            "anna" => ("@anna:demo", "Anna"),
            "ben" => ("@ben:demo", "Ben"),
            "clara" => ("@clara:demo", "Clara"),
            _ => ("@du:demo", "Du"),
        };
        let reaction = |key: &str, count, mine| Reaction {
            key: key.into(),
            count,
            mine,
        };
        let is_own = sender == "d";
        items.push(item(
            &index.to_string(),
            TimelineKind::Message(Message {
                sender_id: sender_id.into(),
                sender_name: sender_name.into(),
                body: body.into(),
                formatted: None,
                timestamp_ms: at(minutes),
                is_own,
                edited: index == 7,
                editable: is_own,
                send_state: SendState::Sent,
                reactions: match index {
                    5 => vec![reaction("❤️", 3, true), reaction("🏔️", 1, false)],
                    9 => vec![reaction("👍", 2, false)],
                    _ => Vec::new(),
                },
                reply_to: (index == 8).then(|| ReplyPreview {
                    sender_name: "Du".into(),
                    body: "Ich auch. Vorschläge:".into(),
                }),
                attachment: match index {
                    1 => Some(Attachment {
                        kind: AttachmentKind::File,
                        filename: "Bericht.pdf".into(),
                        mime: Some("application/pdf".into()),
                        size: Some(482_000),
                        width: None,
                        height: None,
                    }),
                    5 => Some(Attachment {
                        kind: AttachmentKind::Image,
                        filename: "see.jpg".into(),
                        mime: Some("image/jpeg".into()),
                        size: Some(DEMO_IMAGE.len() as u64),
                        width: Some(720),
                        height: Some(440),
                    }),
                    _ => None,
                },
            }),
        ));
    }
    items
}

fn rooms() -> Vec<RoomSummary> {
    let now = now_ms();
    ROOMS
        .iter()
        .enumerate()
        .map(|(index, (id, name))| RoomSummary {
            id: (*id).into(),
            name: (*name).into(),
            avatar_url: None,
            unread: if index == 1 { 4 } else { u64::from(index == 3) },
            mentions: u64::from(index == 1),
            last_message: Some(PREVIEWS[index].into()),
            last_activity_ms: Some(now - AGES[index] * 60_000),
            is_direct: *name == "Anna",
            is_encrypted: index.is_multiple_of(2),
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
    let login = || {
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
                device_verified: false,
                recovery: RecoveryState::Incomplete,
            },
        ]
    };
    match command {
        Command::RestoreSession | Command::Login { .. } => login(),
        Command::Logout => vec![CoreEvent::Session(SessionState::LoggedOut)],
        Command::OpenRoom { room_id } => {
            let now = now_ms();
            let values = if room_id == ROOMS[0].0 {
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
                CoreEvent::Pagination {
                    room_id,
                    loading: false,
                    reached_start: true,
                },
            ]
        }
        Command::SendText { room_id, body, .. } => {
            demo.sent += 1;
            let value = TimelineItem {
                key: format!("{room_id}-sent-{}", demo.sent),
                kind: TimelineKind::Message(Message {
                    sender_id: "@du:demo".into(),
                    sender_name: "Du".into(),
                    formatted: rmc_core::markdown_html(&body),
                    body,
                    timestamp_ms: now_ms(),
                    is_own: true,
                    edited: false,
                    editable: true,
                    send_state: SendState::Sent,
                    reactions: Vec::new(),
                    reply_to: None,
                    attachment: None,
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
        Command::EnableRecovery => vec![CoreEvent::RecoveryKey {
            key: Secret("DEMO 1234 5678 9abc".into()),
        }],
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

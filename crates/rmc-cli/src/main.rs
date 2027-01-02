//! Headless-Testwerkzeug für rmc-core.
//!
//! Liest Befehle zeilenweise von stdin und gibt die Ereignisse des Kerns aus.

use std::io::BufRead;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use rmc_core::{
    Command, CoreConfig, CoreEvent, CoreHandle, NotificationMode, RoomChange, RoomSummary,
    RoomWidget, Space, TimelineItem, TimelineKind, VerificationState,
};

const HELP: &str = "\
Befehle:
  login <homeserver> <benutzer>   Passwort aus RMC_PASSWORD oder Abfrage
  restore                         gespeicherte Sitzung laden
  rooms                           Raumliste anzeigen
  open <nr|raum-id>               Raum öffnen
  show                            Timeline des offenen Raums anzeigen
  more                            ältere Nachrichten laden
  send <text>                     Nachricht senden
  reply <nr> <text>               auf die Nachricht <nr> antworten
  edit <nr> <text>                eigene Nachricht ändern
  delete <nr> [grund]             Nachricht für alle löschen
  react <nr> <emoji>              Reaktion setzen oder zurücknehmen
  accept-invite <nr> | leave <nr> Einladung annehmen, Raum verlassen
  watch [nr]                      Raumeinstellungen beobachten, ohne <nr> beenden
  room-name|room-topic <nr> <text>, room-avatar <nr> [pfad]
  notify <nr> all|mentions|mute|default, favourite <nr> on|off
  invite|kick <nr> <matrix-id>, encrypt <nr>
  dm <matrix-id> | users <suche>  Direktnachricht öffnen, Personen suchen
  create|create-public <name>     Raum anlegen
  join <adresse|id|link>          Raum betreten
  spaces                          Spaces anzeigen
  widgets <nr>                    Widgets eines Raums laden
  widget-add <nr> <url> <name> | widget-remove <nr> <widget>
  widget-open <nr> <widget>, dann wie die Seite: widget-loaded,
  widget-say <json>, widget-allow | widget-deny, widget-close
  thumb <nr> | save <nr> <pfad>   Vorschau laden, Anhang speichern
  file <pfad>                     Datei senden
  search <text> | find <text>     überall bzw. im offenen Raum suchen
  close                           Raum schließen
  verify                          andere eigene Geräte um Verifizierung bitten
  accept | match | cancel         Verifizierung annehmen, Emojis bestätigen, abbrechen
  compare                         nach accept den Emoji-Vergleich selbst starten
  backup                          Schlüssel-Backup einrichten
  recover                         Backup laden (Schlüssel aus RMC_RECOVERY_KEY oder Abfrage)
  logout                          abmelden und lokale Daten löschen
  quit                            beenden";

#[derive(Default)]
struct View {
    rooms: Vec<RoomSummary>,
    open: Option<String>,
    timeline: Vec<TimelineItem>,
    spaces: Vec<Space>,
    widgets: Vec<RoomWidget>,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let data_dir = match (args.next().as_deref(), args.next()) {
        (Some("--data-dir"), Some(dir)) => PathBuf::from(dir),
        (None, _) => PathBuf::from(".rmc-data"),
        _ => {
            eprintln!("Aufruf: rmc-cli [--data-dir <verzeichnis>]\n\n{HELP}");
            std::process::exit(2);
        }
    };

    let (core, mut events) = rmc_core::start(CoreConfig { data_dir });
    let view = Arc::new(Mutex::new(View::default()));
    let printer = thread::spawn({
        let view = view.clone();
        move || {
            while let Some(event) = events.blocking_recv() {
                handle(
                    &mut view.lock().unwrap_or_else(PoisonError::into_inner),
                    event,
                );
            }
        }
    });

    println!("{HELP}");
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let (verb, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let mut view = view.lock().unwrap_or_else(PoisonError::into_inner);
        let command = match verb {
            "" => continue,
            "quit" => break,
            "login" => login(rest),
            "restore" => Some(Command::RestoreSession),
            "logout" => Some(Command::Logout),
            "edit" | "react" => rest.split_once(' ').and_then(|(number, value)| {
                let item = view.timeline.get(number.parse::<usize>().ok()?)?;
                let (room_id, key) = (view.open.clone()?, item.key.clone());
                Some(if verb == "edit" {
                    Command::EditText {
                        room_id,
                        key,
                        body: value.into(),
                    }
                } else {
                    Command::ToggleReaction {
                        room_id,
                        key,
                        reaction: value.into(),
                    }
                })
            }),
            "spaces" => {
                for space in &view.spaces {
                    println!(
                        "{}{}  ({} Räume)",
                        "  ".repeat(space.level.into()),
                        space.name,
                        space.room_ids.len()
                    );
                }
                continue;
            }
            "accept-invite" => {
                room_id(&view, rest).map(|room_id| Command::AcceptInvite { room_id })
            }
            "dm" if !rest.is_empty() => Some(Command::StartDirect {
                user_id: rest.into(),
            }),
            "create" | "create-public" if !rest.is_empty() => {
                Some(Command::CreateRoom(rmc_core::NewRoomRequest {
                    name: rest.into(),
                    topic: String::new(),
                    public: verb == "create-public",
                    encrypted: true,
                    alias: if verb == "create-public" {
                        rest.into()
                    } else {
                        String::new()
                    },
                }))
            }
            "join" if !rest.is_empty() => Some(Command::JoinRoom {
                target: rest.into(),
            }),
            "users" if !rest.is_empty() => Some(Command::SearchUsers { query: rest.into() }),
            "watch" => Some(Command::WatchRoom {
                room_id: room_id(&view, rest),
            }),
            "room-name" | "room-topic" | "room-avatar" | "notify" | "favourite" | "invite"
            | "kick" | "encrypt" => change_room(&view, verb, rest),
            "leave" => room_id(&view, rest).map(|room_id| Command::LeaveRoom { room_id }),
            "delete" => {
                let (number, reason) = rest.split_once(' ').unwrap_or((rest, ""));
                let reason = Some(reason.trim().to_owned()).filter(|r| !r.is_empty());
                item_key(&view, number).map(|(room_id, key)| Command::DeleteMessage {
                    room_id,
                    key,
                    reason,
                })
            }
            "thumb" => {
                item_key(&view, rest).map(|(room_id, key)| Command::FetchThumbnail { room_id, key })
            }
            "save" => rest.split_once(' ').and_then(|(number, path)| {
                let (room_id, key) = item_key(&view, number)?;
                Some(Command::SaveAttachment {
                    room_id,
                    key,
                    path: path.into(),
                })
            }),
            "file" if !rest.is_empty() => view.open.clone().map(|room_id| Command::SendFile {
                room_id,
                path: rest.into(),
                caption: None,
                reply_to: None,
            }),
            "search" if !rest.is_empty() => Some(Command::Search {
                query: rest.into(),
                room_id: None,
            }),
            "find" if !rest.is_empty() => view.open.clone().map(|room_id| Command::Search {
                query: rest.into(),
                room_id: Some(room_id),
            }),
            "widgets" => room_id(&view, rest).map(|room_id| Command::LoadWidgets { room_id }),
            "widget-add" => widget_add(&view, rest),
            "widget-remove" => widget(&view, rest).map(|(room_id, widget)| Command::RemoveWidget {
                room_id,
                widget_id: widget.id,
            }),
            "widget-open" => widget(&view, rest).map(|(room_id, widget)| Command::StartWidget {
                session: WIDGET_SESSION,
                room_id,
                widget,
                dark: false,
            }),
            "widget-loaded" => Some(Command::WidgetLoaded {
                session: WIDGET_SESSION,
            }),
            "widget-say" => Some(Command::WidgetMessage {
                session: WIDGET_SESSION,
                message: rest.into(),
            }),
            "widget-allow" | "widget-deny" => Some(Command::AnswerWidgetCapabilities {
                session: WIDGET_SESSION,
                allow: verb == "widget-allow",
            }),
            "widget-close" => Some(Command::StopWidget {
                session: WIDGET_SESSION,
            }),
            "avatar" if !rest.is_empty() => Some(Command::FetchAvatar { url: rest.into() }),
            "verify" => Some(Command::RequestVerification),
            "accept" => Some(Command::AcceptVerification),
            "compare" => Some(Command::CompareEmojis),
            "match" => Some(Command::ConfirmVerification),
            "cancel" => Some(Command::CancelVerification),
            "backup" => Some(Command::EnableRecovery),
            "recover" => std::env::var("RMC_RECOVERY_KEY")
                .ok()
                .or_else(|| rpassword::prompt_password("Wiederherstellungsschlüssel: ").ok())
                .map(|secret| Command::Recover { secret }),
            "rooms" => {
                print_rooms(&view.rooms);
                continue;
            }
            "show" => {
                view.timeline.iter().enumerate().for_each(print_item);
                continue;
            }
            "open" => open(&core, &mut view, rest),
            "close" => view.open.take().map(|room_id| {
                view.timeline.clear();
                Command::CloseRoom { room_id }
            }),
            "more" => view
                .open
                .clone()
                .map(|room_id| Command::PaginateBack { room_id, count: 20 }),
            "send" if !rest.is_empty() => send(&view, rest, None),
            "reply" => rest.split_once(' ').and_then(|(number, body)| {
                let item = view.timeline.get(number.parse::<usize>().ok()?)?;
                send(&view, body, Some(item.key.clone()))
            }),
            _ => None,
        };
        match command {
            Some(command) => {
                core.send(command);
            }
            None => println!("{HELP}"),
        }
    }

    core.send(Command::Shutdown);
    let _ = printer.join();
}

/// Die Kommandozeile öffnet immer nur ein Widget.
const WIDGET_SESSION: u64 = 1;

/// `<Raum-Nr> <Widget-Nr>`
fn widget(view: &View, rest: &str) -> Option<(String, RoomWidget)> {
    let (room, widget) = rest.split_once(' ')?;
    Some((
        room_id(view, room)?,
        view.widgets.get(widget.parse::<usize>().ok()?)?.clone(),
    ))
}

fn widget_add(view: &View, rest: &str) -> Option<Command> {
    let mut parts = rest.splitn(3, ' ');
    let room_id = room_id(view, parts.next()?)?;
    let url = parts.next()?.to_owned();
    Some(Command::AddWidget {
        room_id,
        url,
        name: parts.next()?.to_owned(),
    })
}

fn login(rest: &str) -> Option<Command> {
    let (homeserver, username) = rest.split_once(' ')?;
    let password = match std::env::var("RMC_PASSWORD") {
        Ok(password) => password,
        Err(_) => rpassword::prompt_password("Passwort: ").ok()?,
    };
    Some(Command::Login {
        homeserver: homeserver.into(),
        username: username.into(),
        password,
    })
}

fn open(core: &CoreHandle, view: &mut View, rest: &str) -> Option<Command> {
    let room_id = match rest.parse::<usize>() {
        Ok(number) => view.rooms.get(number)?.id.clone(),
        Err(_) if rest.starts_with('!') => rest.to_owned(),
        Err(_) => return None,
    };
    if view.open.as_ref() != Some(&room_id) {
        if let Some(previous) = view.open.replace(room_id.clone()) {
            core.send(Command::CloseRoom { room_id: previous });
        }
        view.timeline.clear();
    }
    Some(Command::OpenRoom { room_id })
}

fn room_id(view: &View, number: &str) -> Option<String> {
    Some(view.rooms.get(number.parse::<usize>().ok()?)?.id.clone())
}

/// `<Nr> <Wert>` als Änderung an einem Raum.
fn change_room(view: &View, verb: &str, rest: &str) -> Option<Command> {
    let (number, value) = rest.split_once(' ').unwrap_or((rest, ""));
    let change = match (verb, value) {
        ("encrypt", _) => RoomChange::EnableEncryption,
        ("room-topic", _) => RoomChange::Profile {
            name: None,
            topic: Some(value.into()),
        },
        ("room-avatar", "") => RoomChange::Avatar(None),
        ("room-avatar", _) => RoomChange::Avatar(Some(value.into())),
        ("favourite", "on" | "off") => RoomChange::Favourite(value == "on"),
        ("notify", "all") => RoomChange::Notifications(Some(NotificationMode::All)),
        ("notify", "mentions") => RoomChange::Notifications(Some(NotificationMode::Mentions)),
        ("notify", "mute") => RoomChange::Notifications(Some(NotificationMode::Muted)),
        ("notify", "default") => RoomChange::Notifications(None),
        (_, "") => return None,
        ("room-name", _) => RoomChange::Profile {
            name: Some(value.into()),
            topic: None,
        },
        ("invite", _) => RoomChange::Invite(value.into()),
        ("kick", _) => RoomChange::Remove(value.into()),
        _ => return None,
    };
    Some(Command::ChangeRoom {
        room_id: room_id(view, number)?,
        change,
    })
}

fn item_key(view: &View, number: &str) -> Option<(String, String)> {
    let item = view.timeline.get(number.parse::<usize>().ok()?)?;
    Some((view.open.clone()?, item.key.clone()))
}

fn send(view: &View, body: &str, reply_to: Option<String>) -> Option<Command> {
    Some(Command::SendText {
        room_id: view.open.clone()?,
        body: body.into(),
        reply_to,
    })
}

fn handle(view: &mut View, event: CoreEvent) {
    match event {
        CoreEvent::Session(state) => println!("* Sitzung: {state:?}"),
        CoreEvent::Sync(state) => println!("* Sync: {state:?}"),
        CoreEvent::RoomList(diffs) => {
            diffs
                .into_iter()
                .for_each(|diff| diff.apply(&mut view.rooms));
            println!("* Raumliste: {} Räume", view.rooms.len());
        }
        CoreEvent::Timeline { room_id, diffs } if view.open.as_ref() == Some(&room_id) => {
            diffs
                .into_iter()
                .for_each(|diff| diff.apply(&mut view.timeline));
            println!("* Timeline: {} Einträge", view.timeline.len());
            view.timeline.iter().enumerate().for_each(print_item);
        }
        CoreEvent::Timeline { .. } => {}
        CoreEvent::Pagination {
            loading,
            reached_start,
            ..
        } => println!("* Blättern: lädt={loading} Anfang erreicht={reached_start}"),
        CoreEvent::RoomPermissions { delete_others, .. } => {
            println!("* Fremde Nachrichten löschen: {delete_others}");
        }
        CoreEvent::NewChatFinished(result) => println!("* Neuer Chat: {result:?}"),
        CoreEvent::UserResults { result, .. } => println!("* Personen: {result:?}"),
        CoreEvent::RoomDetails(details) => println!("* {details:#?}"),
        CoreEvent::RoomMembers { members, .. } => {
            println!("* Mitglieder: {}", members.len());
            for member in members.iter().take(50) {
                println!(
                    "    {} {} {:?}{}{}",
                    member.name,
                    member.user_id,
                    member.role,
                    if member.is_invited { " eingeladen" } else { "" },
                    if member.removable { " entfernbar" } else { "" },
                );
            }
        }
        CoreEvent::RoomChanged { change, error, .. } => match error {
            Some(error) => println!("! {change:?}: {error}"),
            None => println!("* Geändert: {change:?}"),
        },
        CoreEvent::ProfileChanged { change, error } => match error {
            Some(error) => println!("! {change:?}: {error}"),
            None => println!("* Profil geändert: {change:?}"),
        },
        CoreEvent::Error { message } => println!("! {message}"),
        CoreEvent::Widgets {
            widgets,
            can_manage,
            error,
            ..
        } => {
            println!(
                "* Widgets: {} verwalten={can_manage} {error:?}",
                widgets.len()
            );
            for (number, widget) in widgets.iter().enumerate() {
                println!("    {number} {} {}", widget.name, widget.url);
            }
            view.widgets = widgets;
        }
        CoreEvent::WidgetReady { url, .. } => println!("* Widget-Adresse: {url}"),
        CoreEvent::WidgetMessage { message, .. } => println!("* Widget <- {message}"),
        CoreEvent::WidgetCapabilities { items, .. } => println!("* Widget bittet: {items:?}"),
        CoreEvent::Spaces(spaces) => {
            println!("* Spaces: {}", spaces.len());
            view.spaces = spaces;
        }
        CoreEvent::Thumbnail { data, .. } => match data {
            Some(data) => println!("* Vorschau: {} Bytes", data.len()),
            None => println!("* Keine Vorschau"),
        },
        CoreEvent::Image { data, .. } => match data {
            Some(data) => println!("* Bild: {} Bytes", data.len()),
            None => println!("* Bild nicht geladen"),
        },
        CoreEvent::AttachmentSaved { path, .. } => println!("* Gespeichert: {}", path.display()),
        CoreEvent::Notification(n) => println!(
            "* Benachrichtigung{}: {} in {}: {}",
            if n.is_mention { " (Erwähnung)" } else { "" },
            n.sender_name,
            n.room_name,
            n.body
        ),
        CoreEvent::SearchResults {
            results,
            incomplete,
            ..
        } => {
            println!("* Treffer: {} unvollständig={incomplete}", results.len());
            for hit in results {
                println!("    {}: {}", hit.sender_name, hit.body);
            }
        }
        CoreEvent::Avatar { url, data } => println!(
            "* Avatar {url}: {}",
            data.map_or_else(|| "nicht ladbar".into(), |d| format!("{} Bytes", d.len()))
        ),
        CoreEvent::Profile {
            display_name,
            avatar_url,
        } => println!("* Profil: {display_name:?} {avatar_url:?}"),
        // Das Testwerkzeug sucht nie nach Updates.
        CoreEvent::Update(_) => {}
        CoreEvent::Encryption {
            device_verified,
            recovery,
        } => println!("* Verschlüsselung: verifiziert={device_verified} Backup={recovery:?}"),
        CoreEvent::Verification(VerificationState::Emojis(emojis)) => {
            println!("* Emojis vergleichen, dann 'match' oder 'cancel':");
            for emoji in emojis {
                println!("    {} {}", emoji.symbol, emoji.description);
            }
        }
        CoreEvent::Verification(state) => println!("* Verifizierung: {state:?}"),
        CoreEvent::RecoveryKey { key } => println!(
            "* Wiederherstellungsschlüssel, jetzt sicher notieren: {}",
            key.0
        ),
    }
}

fn print_rooms(rooms: &[RoomSummary]) {
    for (number, room) in rooms.iter().enumerate() {
        println!(
            "{number:>3}  {}{}{}  [{} ungelesen]  {}",
            if room.is_invite { "(Einladung) " } else { "" },
            if room.is_encrypted { "🔒 " } else { "" },
            room.name,
            room.unread,
            room.last_message
                .as_ref()
                .map_or_else(String::new, |message| format!(
                    "{}: {message}",
                    room.last_sender.as_deref().unwrap_or("?")
                )),
        );
    }
}

fn print_item((number, item): (usize, &TimelineItem)) {
    let text = match &item.kind {
        TimelineKind::Message(message) => {
            let reply = message
                .reply_to
                .as_ref()
                .map(|to| format!("(zu {}: {}) ", to.sender_name, to.body))
                .unwrap_or_default();
            let mentioned = if message.mentioned {
                " (erwähnt dich)"
            } else {
                ""
            };
            let edited = if message.edited { " (bearbeitet)" } else { "" };
            let reactions: String = message
                .reactions
                .iter()
                .map(|r| format!(" {}×{}", r.key, r.count))
                .collect();
            format!(
                "{}: {reply}{}{mentioned}{edited}{reactions} [{:?}]",
                message.sender_name, message.body, message.send_state
            )
        }
        TimelineKind::DayDivider { timestamp_ms } => format!("--- Tag {timestamp_ms} ---"),
        TimelineKind::ReadMarker => "--- gelesen bis hier ---".into(),
        TimelineKind::Notice { text } => format!("({text})"),
    };
    println!("{number:>3}  {text}");
}

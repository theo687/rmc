//! Schnittstelle zwischen Kern und Oberfläche. Bewusst ohne SDK-Typen.

use std::fmt;
use std::path::PathBuf;

/// Startkonfiguration des Kerns.
#[derive(Clone, Debug)]
pub struct CoreConfig {
    /// Verzeichnis für Sitzung und SQLite-Store.
    pub data_dir: PathBuf,
}

/// Auftrag der Oberfläche an den Kern.
#[derive(Clone)]
pub enum Command {
    Login {
        /// Servername oder URL, z. B. `https://matrix.example.org`.
        homeserver: String,
        username: String,
        password: String,
    },
    /// Gespeicherte Sitzung laden. Ohne Sitzung folgt `SessionState::LoggedOut`.
    RestoreSession,
    Logout,
    OpenRoom {
        room_id: String,
    },
    CloseRoom {
        room_id: String,
    },
    /// Ältere Nachrichten eines geöffneten Raums nachladen.
    PaginateBack {
        room_id: String,
        count: u16,
    },
    SendText {
        room_id: String,
        body: String,
        /// `TimelineItem::key` der beantworteten Nachricht.
        reply_to: Option<String>,
    },
    Shutdown,
}

// Von Hand, damit das Passwort nie in Logs landet.
impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Login {
                homeserver,
                username,
                ..
            } => f
                .debug_struct("Login")
                .field("homeserver", homeserver)
                .field("username", username)
                .finish_non_exhaustive(),
            Self::RestoreSession => f.write_str("RestoreSession"),
            Self::Logout => f.write_str("Logout"),
            Self::OpenRoom { room_id } => f
                .debug_struct("OpenRoom")
                .field("room_id", room_id)
                .finish(),
            Self::CloseRoom { room_id } => f
                .debug_struct("CloseRoom")
                .field("room_id", room_id)
                .finish(),
            Self::PaginateBack { room_id, count } => f
                .debug_struct("PaginateBack")
                .field("room_id", room_id)
                .field("count", count)
                .finish(),
            Self::SendText { room_id, .. } => f
                .debug_struct("SendText")
                .field("room_id", room_id)
                .finish_non_exhaustive(),
            Self::Shutdown => f.write_str("Shutdown"),
        }
    }
}

/// Änderung des Kerns an die Oberfläche.
#[derive(Clone, Debug)]
pub enum CoreEvent {
    Session(SessionState),
    Sync(SyncState),
    /// Änderungen der Raumliste, in Reihenfolge anzuwenden.
    RoomList(Vec<ListDiff<RoomSummary>>),
    /// Änderungen der Timeline eines geöffneten Raums.
    Timeline {
        room_id: String,
        diffs: Vec<ListDiff<TimelineItem>>,
    },
    Pagination {
        room_id: String,
        loading: bool,
        reached_start: bool,
    },
    Error {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionState {
    LoggedOut,
    LoggingIn,
    LoggedIn { user_id: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncState {
    Idle,
    Running,
    Offline,
    Error,
}

/// Listenänderung, 1:1 wie `eyeball_im::VectorDiff`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListDiff<T> {
    Append { values: Vec<T> },
    Clear,
    PushFront { value: T },
    PushBack { value: T },
    PopFront,
    PopBack,
    Insert { index: usize, value: T },
    Set { index: usize, value: T },
    Remove { index: usize },
    Truncate { length: usize },
    Reset { values: Vec<T> },
}

impl<T> ListDiff<T> {
    /// Wendet die Änderung an. Indizes außerhalb der Liste werden ignoriert
    /// bzw. auf das Ende begrenzt, statt zu paniken.
    pub fn apply(self, list: &mut Vec<T>) {
        match self {
            Self::Append { values } => list.extend(values),
            Self::Clear => list.clear(),
            Self::PushFront { value } => list.insert(0, value),
            Self::PushBack { value } => list.push(value),
            Self::PopFront => {
                if !list.is_empty() {
                    list.remove(0);
                }
            }
            Self::PopBack => {
                list.pop();
            }
            Self::Insert { index, value } => list.insert(index.min(list.len()), value),
            Self::Set { index, value } => {
                if let Some(slot) = list.get_mut(index) {
                    *slot = value;
                }
            }
            Self::Remove { index } => {
                if index < list.len() {
                    list.remove(index);
                }
            }
            Self::Truncate { length } => list.truncate(length),
            Self::Reset { values } => *list = values,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomSummary {
    pub id: String,
    pub name: String,
    /// `mxc://`-URI.
    pub avatar_url: Option<String>,
    pub unread: u64,
    pub mentions: u64,
    pub last_message: Option<String>,
    /// Millisekunden seit Unix-Epoche.
    pub last_activity_ms: Option<u64>,
    pub is_direct: bool,
    pub is_encrypted: bool,
    pub is_invite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineItem {
    /// Stabil über Änderungen hinweg, eindeutig innerhalb eines Raums.
    pub key: String,
    pub kind: TimelineKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineKind {
    Message(Message),
    DayDivider {
        timestamp_ms: u64,
    },
    ReadMarker,
    /// Statusereignisse, gelöschte oder nicht entschlüsselbare Nachrichten.
    Notice {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub sender_id: String,
    pub sender_name: String,
    pub body: String,
    /// Millisekunden seit Unix-Epoche.
    pub timestamp_ms: u64,
    pub is_own: bool,
    pub edited: bool,
    pub send_state: SendState,
    pub reactions: Vec<Reaction>,
    pub reply_to: Option<ReplyPreview>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendState {
    Sent,
    Pending,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub key: String,
    pub count: u32,
    pub mine: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyPreview {
    pub sender_name: String,
    pub body: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_follows_vector_diff_semantics() {
        let mut list = vec![1, 2, 3];
        for diff in [
            ListDiff::PushFront { value: 0 },
            ListDiff::Insert { index: 2, value: 9 },
            ListDiff::Set { index: 0, value: 7 },
            ListDiff::Remove { index: 1 },
            ListDiff::PopBack,
            ListDiff::Append { values: vec![4, 5] },
            ListDiff::Truncate { length: 3 },
        ] {
            diff.apply(&mut list);
        }
        assert_eq!(list, [7, 9, 2]);
    }

    #[test]
    fn debug_hides_password() {
        let command = Command::Login {
            homeserver: "h".into(),
            username: "u".into(),
            password: "geheim".into(),
        };
        assert!(!format!("{command:?}").contains("geheim"));
    }
}

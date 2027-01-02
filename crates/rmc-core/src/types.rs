//! Schnittstelle zwischen Kern und Oberfläche. Bewusst ohne SDK-Typen.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use crate::mentions::MentionNames;

/// Startkonfiguration des Kerns.
#[derive(Clone, Debug)]
pub struct CoreConfig {
    /// Verzeichnis für Sitzung und SQLite-Store.
    pub data_dir: PathBuf,
}

/// Änderung am eigenen Profil.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileChange {
    /// Neuer Anzeigename.
    Name(String),
    /// Neues Profilbild aus dieser Datei; `None` entfernt es.
    Avatar(Option<PathBuf>),
}

/// Auftrag der Oberfläche an den Kern.
#[derive(Clone)]
pub enum Command {
    /// Nach einem neueren Release suchen; geht ohne Anmeldung.
    CheckUpdate {
        /// Auch Vorabversionen anbieten.
        prereleases: bool,
    },
    /// Den Installer des gefundenen Releases laden.
    DownloadUpdate(Update),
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
    /// Nachricht, die ein `/`-Befehl erzeugt hat.
    SendSpecial {
        room_id: String,
        kind: TextKind,
        body: String,
        reply_to: Option<String>,
    },
    /// Eigene Textnachricht ändern. `key` ist `TimelineItem::key`.
    EditText {
        room_id: String,
        key: String,
        body: String,
    },
    /// Nachricht für alle löschen: eigene immer, fremde nur mit dem Recht aus
    /// `CoreEvent::RoomPermissions`.
    DeleteMessage {
        room_id: String,
        key: String,
        /// Sichtbar für alle im Raum.
        reason: Option<String>,
    },
    /// Eigene Reaktion setzen oder, falls vorhanden, zurücknehmen.
    ToggleReaction {
        room_id: String,
        key: String,
        /// Meist ein Emoji.
        reaction: String,
    },
    /// Einladung annehmen.
    AcceptInvite {
        room_id: String,
    },
    /// Direktnachricht mit der Person öffnen oder anlegen; Antwort ist
    /// `CoreEvent::NewChatFinished`.
    StartDirect {
        user_id: String,
    },
    /// Raum anlegen; Antwort ist `CoreEvent::NewChatFinished`.
    CreateRoom(NewRoomRequest),
    /// Raum oder Space über Adresse, ID oder Einladungslink betreten; Antwort
    /// ist `CoreEvent::NewChatFinished`.
    JoinRoom {
        target: String,
    },
    /// Personen im Verzeichnis des Servers suchen; Antwort ist
    /// `CoreEvent::UserResults`. Eine neue Suche bricht die alte ab.
    SearchUsers {
        query: String,
    },
    /// Raum verlassen oder Einladung ablehnen.
    LeaveRoom {
        room_id: String,
    },
    /// Vorschaubild einer Nachricht laden; Antwort ist `CoreEvent::Thumbnail`.
    FetchThumbnail {
        room_id: String,
        key: String,
    },
    /// Anhang im Original herunterladen und unter `path` speichern.
    SaveAttachment {
        room_id: String,
        key: String,
        path: PathBuf,
    },
    /// Datei oder Bild senden.
    SendFile {
        room_id: String,
        path: PathBuf,
        /// Untertext, wie bei Textnachrichten als Markdown gedeutet.
        caption: Option<String>,
        /// `TimelineItem::key` der beantworteten Nachricht.
        reply_to: Option<String>,
    },
    /// Bild einer Nachricht im Original laden; Antwort ist `CoreEvent::Image`.
    FetchImage {
        room_id: String,
        key: String,
    },
    /// Nachrichten suchen, optional nur in einem Raum. Antwort ist
    /// `CoreEvent::SearchResults`.
    Search {
        query: String,
        room_id: Option<String>,
    },
    /// Avatarbild zu einer `mxc://`-Adresse laden; Antwort ist `CoreEvent::Avatar`.
    FetchAvatar {
        url: String,
    },
    /// Einstellungen und Mitglieder eines Raums beobachten: `CoreEvent::RoomDetails`
    /// und `CoreEvent::RoomMembers`. Ersetzt den vorherigen Raum, `None` beendet es.
    WatchRoom {
        room_id: Option<String>,
    },
    /// Raumeinstellung ändern; Antwort ist `CoreEvent::RoomChanged`.
    ChangeRoom {
        room_id: String,
        change: RoomChange,
    },
    /// Eigenes Profil ändern; Antwort ist `CoreEvent::ProfileChanged`, danach
    /// folgt bei Erfolg `CoreEvent::Profile`.
    ChangeProfile {
        change: ProfileChange,
    },
    /// Widgets eines Raums laden: `CoreEvent::Widgets`.
    LoadWidgets {
        room_id: String,
    },
    /// Widget für alle im Raum anlegen; danach folgt `CoreEvent::Widgets`.
    AddWidget {
        room_id: String,
        name: String,
        url: String,
    },
    RemoveWidget {
        room_id: String,
        widget_id: String,
    },
    /// Widget öffnen; Antwort ist `CoreEvent::WidgetReady`. `session` vergibt
    /// die Oberfläche und nennt sie bei allem Weiteren.
    StartWidget {
        session: u64,
        room_id: String,
        widget: RoomWidget,
        dark: bool,
    },
    /// Die Seite ist geladen, die Widget-API kann beginnen.
    WidgetLoaded {
        session: u64,
    },
    /// JSON der Seite an den Kern.
    WidgetMessage {
        session: u64,
        message: String,
    },
    /// Antwort auf `CoreEvent::WidgetCapabilities`.
    AnswerWidgetCapabilities {
        session: u64,
        allow: bool,
    },
    StopWidget {
        session: u64,
    },
    /// Die eigenen anderen Geräte um Verifizierung bitten.
    RequestVerification,
    /// Eine eingehende Anfrage annehmen.
    AcceptVerification,
    /// Den Emoji-Vergleich nach `AcceptVerification` selbst starten.
    CompareEmojis,
    /// Die Emojis stimmen überein.
    ConfirmVerification,
    /// Verifizierung abbrechen (auch bei abweichenden Emojis).
    CancelVerification,
    /// Schlüssel-Backup mit Wiederherstellungsschlüssel oder Passphrase laden.
    Recover {
        secret: String,
    },
    /// Cross-Signing-Geheimnisse und Schlüssel-Backup einrichten.
    EnableRecovery,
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
            Self::CheckUpdate { prereleases } => f
                .debug_struct("CheckUpdate")
                .field("prereleases", prereleases)
                .finish(),
            Self::DownloadUpdate(update) => f
                .debug_struct("DownloadUpdate")
                .field("version", &update.version)
                .finish_non_exhaustive(),
            Self::SendSpecial {
                room_id,
                kind,
                reply_to,
                ..
            } => f
                .debug_struct("SendSpecial")
                .field("room_id", room_id)
                .field("kind", kind)
                .field("reply_to", reply_to)
                .finish_non_exhaustive(),
            Self::JoinRoom { target } => {
                f.debug_struct("JoinRoom").field("target", target).finish()
            }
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
            Self::EditText { room_id, key, .. } => f
                .debug_struct("EditText")
                .field("room_id", room_id)
                .field("key", key)
                .finish_non_exhaustive(),
            Self::DeleteMessage { room_id, key, .. } => f
                .debug_struct("DeleteMessage")
                .field("room_id", room_id)
                .field("key", key)
                .finish_non_exhaustive(),
            Self::ToggleReaction { room_id, key, .. } => f
                .debug_struct("ToggleReaction")
                .field("room_id", room_id)
                .field("key", key)
                .finish_non_exhaustive(),
            Self::AcceptInvite { room_id } => f
                .debug_struct("AcceptInvite")
                .field("room_id", room_id)
                .finish(),
            Self::StartDirect { user_id } => f
                .debug_struct("StartDirect")
                .field("user_id", user_id)
                .finish(),
            Self::CreateRoom(_) => f.write_str("CreateRoom"),
            Self::SearchUsers { .. } => f.write_str("SearchUsers"),
            Self::LeaveRoom { room_id } => f
                .debug_struct("LeaveRoom")
                .field("room_id", room_id)
                .finish(),
            Self::FetchThumbnail { room_id, key } => f
                .debug_struct("FetchThumbnail")
                .field("room_id", room_id)
                .field("key", key)
                .finish(),
            Self::SaveAttachment { room_id, key, .. } => f
                .debug_struct("SaveAttachment")
                .field("room_id", room_id)
                .field("key", key)
                .finish_non_exhaustive(),
            Self::FetchImage { room_id, key } => f
                .debug_struct("FetchImage")
                .field("room_id", room_id)
                .field("key", key)
                .finish(),
            Self::SendFile { room_id, .. } => f
                .debug_struct("SendFile")
                .field("room_id", room_id)
                .finish_non_exhaustive(),
            Self::Search { room_id, .. } => f
                .debug_struct("Search")
                .field("room_id", room_id)
                .finish_non_exhaustive(),
            Self::FetchAvatar { url } => f.debug_struct("FetchAvatar").field("url", url).finish(),
            Self::WatchRoom { room_id } => f
                .debug_struct("WatchRoom")
                .field("room_id", room_id)
                .finish(),
            Self::ChangeRoom { room_id, .. } => f
                .debug_struct("ChangeRoom")
                .field("room_id", room_id)
                .finish_non_exhaustive(),
            Self::ChangeProfile { .. } => f.write_str("ChangeProfile"),
            Self::LoadWidgets { room_id } => f
                .debug_struct("LoadWidgets")
                .field("room_id", room_id)
                .finish(),
            Self::AddWidget { room_id, .. } => f
                .debug_struct("AddWidget")
                .field("room_id", room_id)
                .finish_non_exhaustive(),
            Self::RemoveWidget { room_id, widget_id } => f
                .debug_struct("RemoveWidget")
                .field("room_id", room_id)
                .field("widget_id", widget_id)
                .finish(),
            Self::StartWidget { session, .. } => f
                .debug_struct("StartWidget")
                .field("session", session)
                .finish_non_exhaustive(),
            Self::WidgetLoaded { session } => f
                .debug_struct("WidgetLoaded")
                .field("session", session)
                .finish(),
            // Der Inhalt kann Zugangsdaten des Widgets enthalten.
            Self::WidgetMessage { session, .. } => f
                .debug_struct("WidgetMessage")
                .field("session", session)
                .finish_non_exhaustive(),
            Self::AnswerWidgetCapabilities { session, allow } => f
                .debug_struct("AnswerWidgetCapabilities")
                .field("session", session)
                .field("allow", allow)
                .finish(),
            Self::StopWidget { session } => f
                .debug_struct("StopWidget")
                .field("session", session)
                .finish(),
            Self::RequestVerification => f.write_str("RequestVerification"),
            Self::AcceptVerification => f.write_str("AcceptVerification"),
            Self::CompareEmojis => f.write_str("CompareEmojis"),
            Self::ConfirmVerification => f.write_str("ConfirmVerification"),
            Self::CancelVerification => f.write_str("CancelVerification"),
            Self::Recover { .. } => f.write_str("Recover"),
            Self::EnableRecovery => f.write_str("EnableRecovery"),
            Self::Shutdown => f.write_str("Shutdown"),
        }
    }
}

/// Änderung des Kerns an die Oberfläche.
#[derive(Clone, Debug)]
pub enum CoreEvent {
    Update(UpdateState),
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
    /// Rechte des eigenen Kontos in einem geöffneten Raum; kommt nach dem
    /// Öffnen und bei jeder Änderung.
    RoomPermissions {
        room_id: String,
        /// Auch Nachrichten anderer dürfen gelöscht werden.
        delete_others: bool,
    },
    Error {
        message: String,
    },
    /// Vollständiger Stand der Spaces, ersetzt den vorherigen.
    Spaces(Vec<Space>),
    /// `data` sind die Bytes einer Bilddatei; `None`, wenn es keine Vorschau gibt.
    Thumbnail {
        room_id: String,
        key: String,
        data: Option<Arc<Vec<u8>>>,
    },
    /// Bild im Original; `None`, wenn es nicht geladen werden konnte.
    Image {
        room_id: String,
        key: String,
        data: Option<Arc<Vec<u8>>>,
    },
    AttachmentSaved {
        room_id: String,
        key: String,
        path: PathBuf,
    },
    /// Neue Nachricht, die laut Push-Regeln benachrichtigen soll.
    Notification(Notification),
    SearchResults {
        query: String,
        /// Neueste zuerst.
        results: Vec<SearchHit>,
        /// `true`, wenn es weitere Treffer geben kann, etwa in verschlüsselten
        /// Räumen, deren Verlauf nur teilweise vorliegt.
        incomplete: bool,
    },
    /// Quadratisches Bild zu `url`; `None`, wenn es nicht geladen werden konnte.
    Avatar {
        url: String,
        data: Option<Arc<Vec<u8>>>,
    },
    /// Das eigene Konto, nach der Anmeldung.
    Profile {
        display_name: Option<String>,
        /// `mxc://`-URI.
        avatar_url: Option<String>,
    },
    /// Stand des mit `WatchRoom` beobachteten Raums, auch nach jeder Änderung.
    RoomDetails(RoomDetails),
    /// Alle beigetretenen und eingeladenen Mitglieder, wie sie anzuzeigen sind.
    RoomMembers {
        room_id: String,
        members: Vec<Member>,
    },
    /// Ausgang von `ChangeRoom`.
    RoomChanged {
        room_id: String,
        change: RoomChange,
        /// Grund, falls es nicht geklappt hat.
        error: Option<String>,
    },
    /// Ausgang von `ChangeProfile`.
    ProfileChanged {
        change: ProfileChange,
        /// Grund, falls es nicht geklappt hat.
        error: Option<String>,
    },
    /// Ausgang von `StartDirect`, `CreateRoom` und `JoinRoom`; im Fehlerfall
    /// mit dem Grund.
    NewChatFinished(Result<NewRoom, String>),
    /// Ausgang von `SearchUsers`.
    UserResults {
        query: String,
        result: Result<Vec<UserHit>, String>,
    },
    /// Antwort auf `LoadWidgets`, auch nach `AddWidget` und `RemoveWidget`.
    Widgets {
        room_id: String,
        widgets: Vec<RoomWidget>,
        /// Das eigene Konto darf Widgets anlegen und entfernen.
        can_manage: bool,
        /// Grund, falls die Liste nicht geladen werden konnte.
        error: Option<String>,
    },
    /// Diese Adresse soll die Oberfläche laden.
    WidgetReady {
        session: u64,
        url: String,
    },
    /// JSON des Kerns an die Seite.
    WidgetMessage {
        session: u64,
        message: String,
    },
    /// Das Widget bittet um Rechte, in Worten.
    WidgetCapabilities {
        session: u64,
        items: Vec<String>,
    },
    /// Stand der Verschlüsselung dieses Geräts.
    Encryption {
        device_verified: bool,
        recovery: RecoveryState,
    },
    Verification(VerificationState),
    /// Einmalig nach `EnableRecovery`. Muss dem Nutzer angezeigt werden.
    RecoveryKey {
        key: Secret,
    },
}

/// Eine in den Raum eingebundene Webanwendung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomWidget {
    pub id: String,
    pub name: String,
    /// Art laut Ereignis, z. B. `m.custom` oder `jitsi`.
    pub kind: String,
    /// Adresse mit noch offenen `$matrix_…`-Platzhaltern.
    pub url: String,
    /// Matrix-ID, die das Widget zuletzt gesetzt hat.
    pub added_by: String,
    /// Die Widget-API beginnt beim Laden der Seite, nicht erst auf Bitte der Seite.
    pub wait_for_load: bool,
}

/// Ein neueres Release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    /// Z. B. „0.2.0 (Build 57)“.
    pub version: String,
    pub prerelease: bool,
    /// Release-Seite im Browser.
    pub page: String,
    /// Windows-Installer; `None`, falls das Release keinen prüfbaren hat.
    pub installer: Option<UpdateAsset>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateAsset {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    UpToDate,
    Available(Update),
    CheckFailed(String),
    /// Der Installer liegt geprüft bereit.
    Ready {
        update: Update,
        installer: std::path::PathBuf,
    },
    DownloadFailed {
        update: Update,
        error: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryState {
    Unknown,
    /// Noch kein Backup eingerichtet.
    Disabled,
    Enabled,
    /// Backup vorhanden, aber dieses Gerät braucht noch den Schlüssel.
    Incomplete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerificationState {
    Requested {
        user_id: String,
        /// Leer, solange noch kein Gerät geantwortet hat.
        device_id: String,
        /// `true`: ein anderes Gerät fragt an, `AcceptVerification` erwartet.
        incoming: bool,
    },
    /// Die eingehende Anfrage ist angenommen. Den Emoji-Vergleich startet das
    /// andere Gerät oder `CompareEmojis`.
    Accepted,
    /// Vergleichen, dann `ConfirmVerification` oder `CancelVerification`.
    Emojis(Vec<Emoji>),
    Done,
    Cancelled {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emoji {
    pub symbol: String,
    /// Englische Bezeichnung laut Matrix-Spezifikation.
    pub description: String,
}

/// Geheimnis zur Anzeige; erscheint nicht in Debug-Ausgaben.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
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
    /// Anzeigename des Absenders von `last_message`.
    pub last_sender: Option<String>,
    /// `last_message` stammt vom eigenen Konto.
    pub last_is_own: bool,
    /// Millisekunden seit Unix-Epoche.
    pub last_activity_ms: Option<u64>,
    pub is_direct: bool,
    pub is_encrypted: bool,
    pub is_invite: bool,
    /// Trägt die Markierung `m.favourite`.
    pub is_favourite: bool,
}

/// Angaben für einen neuen Raum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRoomRequest {
    pub name: String,
    /// Leer: ohne Thema.
    pub topic: String,
    /// Jede Person mit Adresse oder ID darf beitreten.
    pub public: bool,
    /// Nur für private Räume; öffentliche sind nie verschlüsselt.
    pub encrypted: bool,
    /// Gewünschte Adresse eines öffentlichen Raums, leer: keine.
    pub alias: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRoom {
    pub room_id: String,
    /// Spaces stehen nicht in der Raumliste.
    pub is_space: bool,
}

/// Treffer der Personensuche.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserHit {
    pub user_id: String,
    pub name: String,
    /// `mxc://`-URI.
    pub avatar_url: Option<String>,
}

/// Art einer Nachricht, die nicht als Markdown-Text rausgeht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    /// `m.emote`, „* Anna winkt“.
    Emote,
    /// Ohne Formatierung und Erwähnungen.
    Plain,
    /// Verdeckt, bis man darauf klickt.
    Spoiler,
}

/// Wovon ein Raum benachrichtigt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationMode {
    All,
    Mentions,
    Muted,
}

/// Änderung an einem Raum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomChange {
    /// Name und Thema; `None` bleibt, wie es ist.
    Profile {
        name: Option<String>,
        topic: Option<String>,
    },
    /// Bilddatei, `None` entfernt das Raumbild.
    Avatar(Option<PathBuf>),
    /// `None` folgt wieder der Vorgabe des Kontos.
    Notifications(Option<NotificationMode>),
    Favourite(bool),
    /// Matrix-ID, die eingeladen wird.
    Invite(String),
    /// Mitglied entfernen oder dessen Einladung zurückziehen.
    Remove(String),
    Ban(String),
    Unban(String),
    /// Lässt sich nicht rückgängig machen.
    EnableEncryption,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomDetails {
    pub room_id: String,
    /// Selbst gesetzter Name; ohne ihn ergibt er sich aus den Mitgliedern.
    pub name: Option<String>,
    pub topic: Option<String>,
    /// `mxc://`-URI des Raumbilds selbst, nicht das des Gegenübers.
    pub avatar_url: Option<String>,
    /// Direktnachricht mit höchstens einer weiteren Person.
    pub is_direct: bool,
    pub is_favourite: bool,
    /// `None`, solange es nicht bekannt ist.
    pub is_encrypted: Option<bool>,
    /// Beigetretene und Eingeladene.
    pub member_count: u64,
    /// Was gerade gilt.
    pub notifications: NotificationMode,
    /// Was ohne eigene Wahl für diesen Raum gilt.
    pub default_notifications: NotificationMode,
    pub rights: RoomRights,
}

/// Was das eigene Konto in einem Raum ändern darf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomRights {
    pub name: bool,
    pub topic: bool,
    pub avatar: bool,
    pub encryption: bool,
    pub invite: bool,
}

/// Aufsteigend nach Rechten.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemberRole {
    Member,
    Moderator,
    Admin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub user_id: String,
    pub name: String,
    /// `mxc://`-URI.
    pub avatar_url: Option<String>,
    pub role: MemberRole,
    /// Eingeladen, aber noch nicht beigetreten.
    pub is_invited: bool,
    pub is_own: bool,
    /// Das eigene Konto darf dieses Mitglied entfernen.
    pub removable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineItem {
    /// Stabil über Änderungen hinweg, eindeutig innerhalb eines Raums.
    pub key: String,
    pub kind: TimelineKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
// Nachrichten sind der Normalfall; Boxen würde nur die Oberfläche umständlicher machen.
#[allow(clippy::large_enum_variant)]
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
    /// `mxc://`-URI.
    pub sender_avatar: Option<String>,
    pub body: String,
    /// HTML der Nachricht, falls sie formatiert ist; vor dem Anzeigen durch
    /// [`crate::display_html`] schicken.
    pub formatted: Option<String>,
    /// Die Nachricht erwähnt das eigene Konto. Bei eigenen Nachrichten `false`.
    pub mentioned: bool,
    /// Woran Erwähnungen im Text zu erkennen sind, für [`crate::display_html`].
    pub mention_names: MentionNames,
    /// Millisekunden seit Unix-Epoche.
    pub timestamp_ms: u64,
    pub is_own: bool,
    pub edited: bool,
    /// Aktion in der dritten Person (`/me`).
    pub emote: bool,
    /// `EditText` ist für diese Nachricht möglich.
    pub editable: bool,
    pub send_state: SendState,
    pub reactions: Vec<Reaction>,
    pub reply_to: Option<ReplyPreview>,
    /// Gesetzt bei Bildern, Dateien, Audio und Video.
    pub attachment: Option<Attachment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub kind: AttachmentKind,
    pub filename: String,
    pub mime: Option<String>,
    pub size: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind {
    Image,
    File,
    Audio,
    Video,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub room_id: String,
    pub room_name: String,
    pub sender_name: String,
    pub body: String,
    pub is_mention: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub room_id: String,
    pub event_id: String,
    pub sender_name: String,
    pub body: String,
    /// Millisekunden seit Unix-Epoche.
    pub timestamp_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Space {
    pub id: String,
    pub name: String,
    /// `mxc://`-URI.
    pub avatar_url: Option<String>,
    /// 0 für oberste Ebene, 1 für Unter-Spaces.
    pub level: u8,
    /// Räume in diesem Space einschließlich seiner Unter-Spaces.
    pub room_ids: Vec<String>,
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

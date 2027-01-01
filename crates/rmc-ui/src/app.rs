//! Wurzelansicht: verbindet Kernereignisse mit dem Oberflächenzustand.

use std::{
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::component::{
    input::{InputEvent, InputState, TextareaState},
    message_scroller::MessageScrollerState,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{
    Command, CoreEvent, RoomSummary, SessionState, Slash, Space, SyncState, parse_slash,
};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{
    attachments::Thumbnails,
    avatars::Avatars,
    background::{Backdrop, Background},
    crypto::CryptoState,
    new_chat::{NewChat, Person},
    room_settings::RoomSettings,
    room_widgets::{WidgetMemory, WidgetPanel},
    rooms::RoomFilter,
    search::MessageSearch,
    settings::ProfileEdit,
    settings::Settings,
    slash::SlashMenu,
    state::{ListOp, OpenRooms},
    theme::{self, FONT, Glyph, PANEL_GAP, RADIUS, TEXT_BODY, TEXT_SMALL, TypeScale as _, colors},
    timeline::ENTRY_DURATION,
    update::Updater,
    viewer::{Lightbox, Upload},
    widgets::{glyph, icon_button, overlay, panel, panel_corners},
};

/// Programmsymbol fürs Fenster; unter Windows steckt es in der .exe.
const WINDOW_ICON: &[u8] = include_bytes!("../assets/app-icon.png");
/// Kennung für Fensterverwaltung und Startmenü.
const APP_ID: &str = "rust-matrix-client";
/// Name in Titelleiste und Benachrichtigungen.
pub(crate) const APP_NAME: &str = "Matrix";
/// So lange bleibt eine Erfolgsmeldung stehen.
const NOTICE_DURATION: Duration = Duration::from_secs(6);

/// Nimmt Befehle der Oberfläche entgegen. Darf nicht blockieren.
pub type CommandSink = Rc<dyn Fn(Command)>;

/// Antwortziel der nächsten Nachricht.
#[derive(Clone)]
pub(crate) struct ReplyTarget {
    pub key: String,
    pub sender_name: String,
    pub body: String,
    pub is_own: bool,
}

/// Nachricht, die gelöscht werden soll.
pub(crate) struct DeleteTarget {
    pub room_id: String,
    pub key: String,
    /// Absender, falls es eine fremde Nachricht ist.
    pub sender_name: Option<String>,
    /// Sie kam nie beim Server an und wird nur verworfen.
    pub unsent: bool,
}

/// Nachricht, die gerade bearbeitet wird.
pub(crate) struct Editing {
    /// `TimelineItem::key` der Nachricht.
    pub key: String,
    /// Text vor der Änderung.
    pub body: String,
}

pub(crate) struct AppView {
    pub send: CommandSink,
    pub session: SessionState,
    /// Bis zur ersten Antwort des Kerns wird nicht die Anmeldemaske gezeigt.
    pub starting: bool,
    pub sync: SyncState,
    pub error: Option<SharedString>,
    pub rooms: Vec<RoomSummary>,
    pub spaces: Vec<Space>,
    /// Space, nach dem die Raumliste gefiltert wird.
    pub space: Option<String>,
    pub filter: RoomFilter,
    /// Ausgewählte Einladung.
    pub invite: Option<String>,
    /// Einladung, deren Beitritt läuft.
    pub joining: Option<String>,
    /// Dialog „Neuer Chat“.
    pub new_chat: Option<NewChat>,
    /// Angeklickte Person.
    pub person: Option<Person>,
    /// Neuer Raum, der geöffnet wird, sobald er in der Liste steht.
    pub pending_room: Option<String>,
    pub confirm_leave: bool,
    pub confirm_logout: bool,
    /// Nachricht, deren Löschen noch bestätigt werden muss.
    pub confirm_delete: Option<DeleteTarget>,
    /// Freiwilliger Grund im Löschdialog.
    pub delete_reason: Entity<InputState>,
    pub thumbnails: Thumbnails,
    /// Groß geöffnetes Bild.
    pub lightbox: Option<Lightbox>,
    /// Ausgewählte Dateien, die noch nicht gesendet sind.
    pub upload: Option<Upload>,
    pub avatars: Avatars,
    #[cfg(windows)]
    title_bar: crate::windows_shell::TitleBar,
    /// Anzeigename und Bild des eigenen Kontos.
    pub profile: (Option<String>, Option<String>),
    /// Kurze Erfolgsmeldung, etwa nach dem Speichern.
    pub notice: Option<SharedString>,
    pub open: OpenRooms,
    pub reply_to: Option<ReplyTarget>,
    pub editing: Option<Editing>,
    /// Nachricht, für die die Reaktionsauswahl offen ist.
    pub picking: Option<String>,
    pub crypto: CryptoState,
    pub recovery_input: Entity<InputState>,

    pub homeserver: Entity<InputState>,
    pub username: Entity<InputState>,
    pub password: Entity<InputState>,
    pub search: Entity<InputState>,
    /// Suchfeld der Nachrichtensuche.
    pub message_query: Entity<InputState>,
    pub composer: Entity<TextareaState>,
    /// Ob die Senden-Schaltfläche gerade nichts zu senden hätte.
    composer_empty: bool,
    pub slash: SlashMenu,
    /// Verschlüsselung, zu der der Platzhalter im Eingabefeld gerade passt.
    pub composer_encrypted: Option<bool>,
    /// Hält den Fokus, wenn kein Feld ihn hat, damit Esc ankommt.
    pub view_focus: FocusHandle,
    pub rooms_scroll: UniformListScrollHandle,
    pub scroller: Entity<MessageScrollerState>,
    pub settings: Settings,
    pub updater: Updater,
    /// Hell oder dunkel laut Betriebssystem.
    pub system_appearance: WindowAppearance,
    pub backdrop: Backdrop,
    /// `None` im Demo-Betrieb: dann wird nichts gespeichert.
    pub settings_path: Option<PathBuf>,
    pub show_settings: bool,
    pub profile_edit: Option<ProfileEdit>,
    /// Einstellungen des offenen Raums; liegen über der Unterhaltung.
    pub room_settings: Option<RoomSettings>,
    /// Widgets des offenen Raums; liegen über der Unterhaltung.
    pub widgets: Option<WidgetPanel>,
    pub widget_memory: WidgetMemory,
    /// Der Starttest öffnet von selbst ein Widget.
    widget_demo: bool,
    /// In schmalen Fenstern ausgeklappte Raumliste.
    pub side_open: bool,
    /// Menü in der Kopfzeile des Raums.
    pub room_menu: bool,
    /// Anmelden wurde mit leeren Feldern versucht.
    pub login_incomplete: bool,
    pub message_search: Option<MessageSearch>,
    pub window_active: bool,
    /// Gerade eingetroffene Nachricht, die noch eingeblendet wird.
    fresh: Option<(String, Instant)>,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    fn new(
        send: CommandSink,
        settings: Settings,
        settings_path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let homeserver = cx.new(|cx| InputState::new(window, cx).placeholder("matrix.example.org"));
        let username = cx.new(|cx| InputState::new(window, cx).placeholder("z. B. anna"));
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Passwort")
                .masked(true)
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Suchen"));
        let message_query =
            cx.new(|cx| InputState::new(window, cx).placeholder("Nachrichten durchsuchen"));
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .submit_on_enter(true)
                .placeholder("Nachricht")
        });
        let recovery_input = cx.new(|cx| InputState::new(window, cx).masked(true));
        let delete_reason =
            cx.new(|cx| InputState::new(window, cx).placeholder("Für alle im Raum sichtbar"));
        let scroller =
            cx.new(|cx| MessageScrollerState::new(0, cx).with_alignment(ListAlignment::Bottom));

        let subscriptions = vec![
            cx.subscribe_in(&composer, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                    this.send_message(window, cx);
                }
            }),
            // Auch gesetzter Text (Bearbeiten) zählt, deshalb kein `InputEvent`.
            cx.observe(&composer, |this, composer, cx| {
                let value = composer.read(cx).value();
                let empty = value.trim().is_empty();
                let typed = this.slash.typed(&value);
                if typed || empty != this.composer_empty {
                    this.composer_empty = empty;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&message_query, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.repeat_search(cx);
                }
            }),
            cx.subscribe_in(&password, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.login(window, cx);
                }
            }),
            cx.subscribe_in(&recovery_input, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.recover(window, cx);
                }
            }),
            cx.subscribe_in(&delete_reason, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.delete_message(window, cx);
                }
            }),
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.submit_search(window, cx),
                _ => {}
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                this.system_appearance_changed(window.appearance(), cx);
            }),
            cx.observe_window_activation(window, |this, window, _| {
                this.window_active = window.is_window_active();
            }),
        ];

        let mut view = Self {
            send,
            session: SessionState::LoggedOut,
            starting: true,
            sync: SyncState::Idle,
            error: None,
            rooms: Vec::new(),
            spaces: Vec::new(),
            space: None,
            filter: RoomFilter::All,
            invite: None,
            joining: None,
            new_chat: None,
            person: None,
            pending_room: None,
            confirm_leave: false,
            confirm_logout: false,
            confirm_delete: None,
            delete_reason,
            thumbnails: Thumbnails::default(),
            lightbox: None,
            upload: None,
            avatars: Avatars::default(),
            #[cfg(windows)]
            title_bar: Default::default(),
            profile: (None, None),
            notice: None,
            open: OpenRooms::default(),
            reply_to: None,
            editing: None,
            picking: None,
            crypto: CryptoState::default(),
            recovery_input,
            homeserver,
            username,
            password,
            search,
            message_query,
            composer,
            composer_empty: true,
            slash: SlashMenu::default(),
            composer_encrypted: None,
            view_focus: cx.focus_handle(),
            rooms_scroll: UniformListScrollHandle::new(),
            scroller,
            settings,
            updater: Updater::default(),
            system_appearance: window.appearance(),
            backdrop: Backdrop::default(),
            settings_path,
            show_settings: false,
            profile_edit: None,
            room_settings: None,
            widgets: None,
            widget_memory: WidgetMemory::default(),
            widget_demo: false,
            side_open: false,
            room_menu: false,
            login_incomplete: false,
            message_search: None,
            window_active: window.is_window_active(),
            fresh: None,
            _subscriptions: subscriptions,
        };
        view.reload_backdrop(cx);
        view
    }

    pub fn handle_event(&mut self, event: CoreEvent, cx: &mut Context<Self>) {
        match event {
            CoreEvent::Update(state) => self.update_event(state, cx),
            CoreEvent::Session(session) => {
                self.starting = false;
                if session == SessionState::LoggedOut {
                    self.rooms.clear();
                    self.spaces.clear();
                    self.space = None;
                    self.filter = RoomFilter::All;
                    self.invite = None;
                    self.joining = None;
                    self.side_open = false;
                    self.room_menu = false;
                    self.fresh = None;
                    self.new_chat = None;
                    self.person = None;
                    self.pending_room = None;
                    self.confirm_leave = false;
                    self.confirm_logout = false;
                    self.confirm_delete = None;
                    self.show_settings = false;
                    self.room_settings = None;
                    self.widgets = None;
                    self.widget_memory = WidgetMemory::default();
                    self.message_search = None;
                    self.notice = None;
                    self.close_lightbox(cx);
                    self.cancel_upload(cx);
                    self.thumbnails.clear(cx);
                    self.avatars.clear(cx);
                    self.profile = (None, None);
                    self.profile_edit = None;
                    self.open.clear();
                    self.reply_to = None;
                    self.editing = None;
                    self.picking = None;
                    self.crypto = CryptoState::default();
                    self.scroller
                        .update(cx, |scroller, cx| scroller.reset(0, cx));
                }
                self.session = session;
            }
            CoreEvent::Sync(sync) => self.sync = sync,
            CoreEvent::RoomList(diffs) => {
                for diff in diffs {
                    diff.apply(&mut self.rooms);
                }
                self.drop_stale_room_settings();
            }
            CoreEvent::Timeline { room_id, diffs } => {
                let active = self.open.active() == Some(room_id.as_str());
                if let Some(timeline) = self.open.timelines.get_mut(&room_id) {
                    let before = timeline.items.len();
                    let ops: Vec<ListOp> = diffs
                        .into_iter()
                        .flat_map(|diff| timeline.apply(diff))
                        .collect();
                    if active {
                        if let Some(key) = timeline.pushed_message(before, &ops) {
                            self.fresh = Some((key.to_owned(), Instant::now()));
                        }
                        self.apply_list_ops(ops, cx);
                    }
                }
            }
            CoreEvent::Pagination {
                room_id,
                loading,
                reached_start,
            } => {
                if let Some(timeline) = self.open.timelines.get_mut(&room_id) {
                    timeline.loading = loading;
                    timeline.reached_start = reached_start;
                }
            }
            CoreEvent::RoomPermissions {
                room_id,
                delete_others,
            } => {
                if let Some(timeline) = self.open.timelines.get_mut(&room_id) {
                    timeline.delete_others = delete_others;
                }
            }
            CoreEvent::NewChatFinished(result) => self.new_chat_finished(result, cx),
            CoreEvent::UserResults { query, result } => {
                self.show_user_results(&query, result, cx);
            }
            CoreEvent::RoomDetails(details) => self.room_details_changed(details),
            CoreEvent::RoomMembers { room_id, members } => {
                self.room_members_changed(&room_id, members, cx);
            }
            CoreEvent::RoomChanged {
                room_id,
                change,
                error,
            } => self.room_change_finished(&room_id, change, error.as_deref(), cx),
            CoreEvent::Error { message } => {
                self.error = Some(message.into());
                // Sonst bliebe „Beitritt läuft…“ nach einem Fehler stehen.
                self.joining = None;
            }
            CoreEvent::Encryption {
                device_verified,
                recovery,
            } => {
                self.crypto.device_verified = device_verified;
                self.crypto.recovery = Some(recovery);
            }
            CoreEvent::Verification(state) => self.crypto.verification = Some(state),
            CoreEvent::RecoveryKey { key } => self.crypto.recovery_key = Some(key.0),
            CoreEvent::Avatar { url, data } => self.avatars.fill(url, data),
            CoreEvent::Profile {
                display_name,
                avatar_url,
            } => {
                self.profile = (display_name, avatar_url);
                if let Some(edit) = &mut self.profile_edit {
                    edit.stale = true;
                }
            }
            CoreEvent::ProfileChanged { change, error } => {
                self.profile_change_finished(change, error.as_deref(), cx);
            }
            event @ (CoreEvent::Widgets { .. }
            | CoreEvent::WidgetReady { .. }
            | CoreEvent::WidgetMessage { .. }
            | CoreEvent::WidgetCapabilities { .. }) => self.widget_event(event, cx),
            CoreEvent::Spaces(spaces) => {
                if !spaces.iter().any(|s| Some(&s.id) == self.space.as_ref()) {
                    self.space = None;
                }
                self.spaces = spaces;
            }
            CoreEvent::Thumbnail { room_id, key, data } => {
                self.thumbnails.fill(&room_id, &key, data);
            }
            CoreEvent::Image { room_id, key, data } => self.image_loaded(&room_id, &key, data),
            CoreEvent::AttachmentSaved { path, .. } => {
                self.show_notice(format!("Gespeichert: {}", path.display()).into(), cx);
            }
            CoreEvent::Notification(notification) => self.notify_message(&notification, cx),
            CoreEvent::SearchResults {
                query,
                results,
                incomplete,
            } => self.show_search_results(&query, results, incomplete),
        }
        cx.notify();
    }

    fn apply_list_ops(&mut self, ops: Vec<ListOp>, cx: &mut Context<Self>) {
        self.scroller.update(cx, |scroller, cx| {
            for op in ops {
                match op {
                    ListOp::Reset { count } => scroller.reset(count, cx),
                    ListOp::Splice {
                        start,
                        removed,
                        added,
                    } => {
                        scroller.splice(start..start + removed, added, cx);
                    }
                    ListOp::Remeasure { start, end } => {
                        scroller.remeasure_items(start..end, cx);
                    }
                }
            }
        });
    }

    pub fn open_room(&mut self, room_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.message_search = None;
        self.show_settings = false;
        // Etwa nach einem Klick auf eine Benachrichtigung.
        if self.open.active() != Some(room_id.as_str()) {
            self.close_lightbox(cx);
            self.cancel_upload(cx);
        }
        self.close_room_settings();
        // Derselbe Raum: das Widget darf weiterlaufen.
        if self.open.active() != Some(room_id.as_str()) {
            self.close_widgets();
        }
        self.side_open = false;
        self.room_menu = false;
        if self.open.active() == Some(room_id.as_str()) {
            self.invite = None;
            cx.notify();
            return;
        }
        self.confirm_leave = false;
        if self.rooms.iter().any(|r| r.id == room_id && r.is_invite) {
            self.invite = Some(room_id);
            cx.notify();
            return;
        }
        self.invite = None;
        let (is_new, evicted) = self.open.open(&room_id);
        if let Some(room_id) = evicted {
            (self.send)(Command::CloseRoom { room_id });
        }
        // Ein leer gebliebener Raum wird neu geöffnet, etwa nach einem Fehler.
        let empty = self
            .open
            .active_timeline()
            .is_some_and(|t| t.items.is_empty());
        if !is_new && empty {
            (self.send)(Command::CloseRoom {
                room_id: room_id.clone(),
            });
        }
        if is_new || empty {
            (self.send)(Command::OpenRoom { room_id });
        }
        // Ein Bearbeitungstext darf nicht im nächsten Raum landen.
        self.cancel_edit(window, cx);
        self.reply_to = None;
        self.picking = None;
        let count = self.open.active_timeline().map_or(0, |t| t.items.len());
        self.scroller
            .update(cx, |scroller, cx| scroller.reset(count, cx));
        // Der Kern liefert beim Öffnen oft nur ein bis zwei Einträge.
        if is_new || empty {
            self.load_older(cx);
        }
        cx.notify();
    }

    pub fn show_notice(&mut self, notice: SharedString, cx: &mut Context<Self>) {
        self.notice = Some(notice.clone());
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(NOTICE_DURATION).await;
            let _ = view.update(cx, |this, cx| {
                // Eine neuere Meldung bleibt stehen.
                if this.notice.as_ref() == Some(&notice) {
                    this.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn is_fresh(&self, key: &str) -> bool {
        self.fresh
            .as_ref()
            .is_some_and(|(fresh, since)| fresh == key && since.elapsed() < ENTRY_DURATION)
    }

    /// Nimmt den Fokus aus den Eingabefeldern, damit Esc die Ansicht erreicht.
    pub fn focus_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view_focus.focus(window, cx);
        cx.notify();
    }

    /// Schließt den obersten Dialog, der ohne Antwort geschlossen werden darf.
    pub fn dismiss_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.crypto.entering_key {
            // Darunter liegt gegebenenfalls noch die Erklärung.
            self.crypto.entering_key = false;
            self.recovery_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        } else {
            self.crypto.prompt = None;
            self.new_chat = None;
            self.person = None;
            self.confirm_leave = false;
            self.confirm_logout = false;
            self.confirm_delete = None;
            if let Some(settings) = &mut self.room_settings {
                settings.confirm = None;
            }
        }
        self.focus_view(window, cx);
    }

    pub fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.message_search = None;
        self.focus_view(window, cx);
    }

    /// Esc schließt immer nur das Oberste.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.crypto.entering_key
            || self.crypto.prompt.is_some()
            || self.new_chat.is_some()
            || self.person.is_some()
            || self.confirm_leave
            || self.confirm_logout
            || self.confirm_delete.is_some()
            || self.room_confirm_open();
        if self.crypto.verification.is_some() || self.crypto.recovery_key.is_some() {
            // Verifizierung und Wiederherstellungsschlüssel brauchen eine Antwort.
        } else if dialog {
            self.dismiss_dialog(window, cx);
        } else if self.upload.is_some() {
            self.cancel_upload(cx);
            self.focus_view(window, cx);
        } else if self.lightbox.is_some() {
            self.close_lightbox(cx);
            cx.notify();
        } else if self.room_menu || self.picking.is_some() || self.side_open {
            self.room_menu = false;
            self.picking = None;
            self.side_open = false;
            cx.notify();
        } else if self.show_settings {
            self.show_settings = false;
            cx.notify();
        } else if self.widgets.is_some() {
            self.escape_widgets(window, cx);
        } else if self.room_settings.is_some() {
            self.close_room_settings();
            self.focus_view(window, cx);
        } else if self.message_search.is_some() {
            self.close_search(window, cx);
        } else {
            self.cancel_context(window, cx);
        }
    }

    pub fn load_older(&mut self, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        if self
            .open
            .active_timeline_mut()
            .is_some_and(|timeline| timeline.request_older())
        {
            (self.send)(Command::PaginateBack { room_id, count: 30 });
            cx.notify();
        }
    }

    pub fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        let body = self.composer.read(cx).value().trim().to_owned();
        if body.is_empty() {
            return;
        }
        if let Some(editing) = &self.editing {
            let key = editing.key.clone();
            (self.send)(Command::EditText { room_id, key, body });
            self.cancel_edit(window, cx);
            return;
        }
        // Ein unbrauchbarer Befehl bleibt zum Verbessern stehen.
        let slash = match parse_slash(&body) {
            Ok(slash) => slash,
            Err(problem) => {
                self.error = Some(problem.into());
                cx.notify();
                return;
            }
        };
        self.error = None;
        let sends_message = matches!(slash, Slash::Markdown(_) | Slash::Text { .. });
        // Nur Nachrichten verbrauchen das Antwortziel.
        let reply_to = if sends_message {
            self.reply_to.take().map(|reply| reply.key)
        } else {
            None
        };
        match slash {
            Slash::Markdown(body) => (self.send)(Command::SendText {
                room_id,
                body,
                reply_to,
            }),
            Slash::Text { kind, body } => (self.send)(Command::SendSpecial {
                room_id,
                kind,
                body,
                reply_to,
            }),
            Slash::Room(change) => (self.send)(Command::ChangeRoom { room_id, change }),
            Slash::Profile(change) => (self.send)(Command::ChangeProfile { change }),
            Slash::Join(target) => (self.send)(Command::JoinRoom { target }),
            Slash::Leave => {
                self.confirm_leave = true;
                self.focus_view(window, cx);
            }
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        if sends_message {
            self.scroller
                .update(cx, |scroller, cx| scroller.scroll_to_end(cx));
        }
        cx.notify();
    }

    pub fn start_reply(
        &mut self,
        target: ReplyTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_edit(window, cx);
        self.reply_to = Some(target);
        self.focus_composer(window, cx);
    }

    pub fn start_edit(
        &mut self,
        key: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reply_to = None;
        self.editing = Some(Editing {
            key,
            body: body.clone(),
        });
        self.composer
            .update(cx, |composer, cx| composer.set_value(body, window, cx));
        self.focus_composer(window, cx);
    }

    pub fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            self.composer
                .update(cx, |composer, cx| composer.set_value("", window, cx));
            cx.notify();
        }
    }

    /// Bricht Bearbeiten oder Antworten ab.
    pub fn cancel_context(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_edit(window, cx);
        if self.reply_to.take().is_some() {
            cx.notify();
        }
    }

    fn focus_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer
            .update(cx, |composer, cx| composer.focus(window, cx));
        cx.notify();
    }

    pub fn toggle_reaction(&mut self, key: String, reaction: String, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        (self.send)(Command::ToggleReaction {
            room_id,
            key,
            reaction,
        });
        self.picking = None;
        cx.notify();
    }

    /// Löscht die bestätigte Nachricht.
    pub fn delete_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(DeleteTarget {
            room_id,
            key,
            unsent,
            ..
        }) = self.confirm_delete.take()
        else {
            return;
        };
        let reason = self.delete_reason.read(cx).value().trim().to_owned();
        // Eine nie gesendete Nachricht wird ohne Grund verworfen.
        let reason = Some(reason).filter(|reason| !unsent && !reason.is_empty());
        if self.editing.as_ref().is_some_and(|edit| edit.key == key) {
            self.cancel_edit(window, cx);
        }
        self.reply_to.take_if(|reply| reply.key == key);
        (self.send)(Command::DeleteMessage {
            room_id,
            key,
            reason,
        });
        self.focus_view(window, cx);
    }

    pub fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let homeserver = self.homeserver.read(cx).value().trim().to_owned();
        let username = self.username.read(cx).value().trim().to_owned();
        let password = self.password.read(cx).value().to_string();
        if homeserver.is_empty() || username.is_empty() || password.is_empty() {
            self.error = Some("Bitte fülle alle drei Felder aus.".into());
            self.login_incomplete = true;
        } else {
            self.error = None;
            self.login_incomplete = false;
            (self.send)(Command::Login {
                homeserver,
                username,
                password,
            });
            self.password
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }

    /// Schwebende Meldungen; sie verschieben die Ansicht darunter nicht.
    fn toasts(&self, cx: &mut Context<Self>) -> Option<Div> {
        // Die Anmeldemaske zeigt Fehler selbst an.
        let signed_in = matches!(self.session, SessionState::LoggedIn { .. });
        let error = self.error.clone().filter(|_| signed_in);
        let update = self.update_banner(cx);
        if error.is_none() && self.notice.is_none() && update.is_none() {
            return None;
        }
        let c = colors(cx);
        let error = error.map(|message| {
            div()
                .w(px(420.))
                .max_w_full()
                .flex()
                .items_start()
                .gap_2()
                .pl_4()
                .pr_1()
                .py_1()
                .rounded(RADIUS)
                .border_1()
                .border_color(c.line)
                .bg(c.panel)
                .shadow(c.pop())
                .occlude()
                .type_scale(TEXT_SMALL)
                .child(
                    glyph(Glyph::Warn, px(18.))
                        .flex_none()
                        .text_color(c.danger)
                        .mt(px(9.)),
                )
                .child(
                    div()
                        .id("error")
                        .flex_1()
                        .min_w_0()
                        .my(px(9.))
                        .max_h(px(160.))
                        .overflow_y_scroll()
                        .child(message),
                )
                .child(
                    icon_button("dismiss-error", Glyph::Close, px(36.), "Ausblenden", cx).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.error = None;
                            cx.notify();
                        }),
                    ),
                )
        });
        let notice = self.notice.clone().map(|message| {
            div()
                .max_w_full()
                .px_5()
                .py(px(10.))
                .rounded(px(20.))
                .bg(c.primary)
                .text_color(c.on_primary)
                .type_scale(TEXT_SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .shadow(c.pop())
                .child(message)
        });
        Some(
            div()
                .absolute()
                .bottom(px(84.))
                .left_0()
                .right_0()
                .px_5()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .children(update)
                .children(error)
                .children(notice),
        )
    }

    /// Der oberste Dialog; Rückfragen des Servers gehen vor.
    fn dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if let Some(dialog) = self.crypto_dialog(cx) {
            return Some(overlay(dialog, cx));
        }
        let dialog = self
            .recovery_dialog(window, cx)
            .or_else(|| self.prompt_dialog(cx))
            .or_else(|| self.logout_dialog(cx))
            .or_else(|| self.leave_dialog(cx))
            .or_else(|| self.delete_dialog(window, cx))
            .or_else(|| self.room_settings_dialog(cx))
            .or_else(|| self.person_dialog(cx))
            .or_else(|| self.new_chat_dialog(window, cx))?;
        Some(
            overlay(dialog.id("dialog-card").occlude(), cx)
                .on_click(cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx))),
        )
    }

    /// Hauptbereich rechts der Raumliste.
    fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.starting {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors(cx).muted)
                .child("Sitzung wird geladen…");
        }
        if self.show_settings {
            return self.render_settings(window, cx);
        }
        if let Some(panel) = &self.widgets {
            return self.render_widgets(panel, window, cx);
        }
        if let Some(settings) = &self.room_settings {
            return self.render_room_settings(settings, window, cx);
        }
        match self.message_search.take() {
            Some(search) => {
                let view = self.render_search(&search, window, cx);
                self.message_search = Some(search);
                view
            }
            None => self.render_room(window, cx),
        }
    }

    pub fn can_send(&self) -> bool {
        !self.composer_empty
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let signed_in = matches!(self.session, SessionState::LoggedIn { .. });
        let content = if signed_in || self.starting {
            let main = self.render_main(window, cx);
            let sidebar = self.render_sidebar(window, cx);
            div()
                .size_full()
                .flex()
                .child(self.render_space_rail(cx))
                .child(sidebar)
                .child(
                    div().flex_1().min_w_0().h_full().p(PANEL_GAP).child(
                        div()
                            .size_full()
                            .relative()
                            .child(panel(cx).child(main))
                            .when(self.background() != Background::Plain, |main| {
                                main.child(panel_corners(cx))
                            }),
                    ),
                )
                .into_any_element()
        } else {
            self.render_login(window, cx).into_any_element()
        };
        let dialog = self.dialog(window, cx);
        // Einstellungen ersetzen die Seite, der Rest läge unter der Webansicht.
        let covered = self.show_settings
            || self.side_open
            || self.error.is_some()
            || dialog.is_some()
            || self.lightbox.is_some()
            || self.upload.is_some();
        self.update_widget_visibility(covered, cx);
        let c = colors(cx);
        #[cfg(windows)]
        self.title_bar.paint(window, c.dark, c.chat, c.text);
        div()
            .size_full()
            .relative()
            .bg(c.chat)
            .text_color(c.text)
            .font_family(FONT)
            .type_scale(TEXT_BODY)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.escape(window, cx);
                }
            }))
            // Ohne Fläche: Klicks sollen den Fokus nicht hierher ziehen.
            .child(div().absolute().size_0().track_focus(&self.view_focus))
            .child(content)
            .children(self.media_overlay(cx))
            .children(dialog)
            .children(self.toasts(cx))
    }
}

/// Fenstersymbol; nur X11 nutzt es.
fn window_icon() -> Option<Arc<image::RgbaImage>> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let icon = image::load_from_memory(WINDOW_ICON).ok()?;
    Some(Arc::new(icon.into_rgba8()))
}

/// Startet die Desktop-Oberfläche und blockiert bis zum Beenden.
pub fn run(
    send: CommandSink,
    mut events: UnboundedReceiver<CoreEvent>,
    settings_path: Option<PathBuf>,
) {
    gpui_kit::application()
        .with_assets(theme::AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let settings = settings_path
                .as_deref()
                .map(Settings::load)
                .unwrap_or_default();
            #[cfg(windows)]
            {
                cx.set_app_identity(APP_ID, APP_NAME);
                // Die Demo ohne Einstellungen schreibt nichts auf die Platte.
                if let Some(data_dir) = settings_path.as_deref().and_then(|path| path.parent()) {
                    crate::windows_shell::register_icon(APP_ID, data_dir, WINDOW_ICON);
                }
            }
            theme::install_fonts(cx);
            theme::apply(settings.theme, settings.is_dark(cx.window_appearance()), cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let shutdown = send.clone();
            cx.on_app_quit(move |_| {
                shutdown(Command::Shutdown);
                async {}
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1100.), px(720.)), cx)),
                window_min_size: Some(size(px(720.), px(480.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_NAME.into()),
                    ..Default::default()
                }),
                app_id: Some(APP_ID.into()),
                icon: window_icon(),
                ..Default::default()
            };
            // Nur im Demo-Betrieb, damit der Starttest die Widget-Brücke prüft.
            let widget_demo =
                settings_path.is_none() && std::env::var_os("RMC_DEMO_WIDGET").is_some();
            let window = gpui_kit::open_window(options, cx, {
                let send = send.clone();
                move |window, cx| {
                    cx.new(|cx| AppView::new(send, settings, settings_path, window, cx))
                }
            });
            cx.spawn(async move |cx| {
                let (handle, view) = match window.await {
                    Ok(opened) => opened,
                    Err(error) => {
                        eprintln!("Fenster konnte nicht geöffnet werden: {error:#}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                view.update(cx, |view, _| view.widget_demo = widget_demo);
                send(Command::RestoreSession);
                view.update(cx, |view, cx| view.check_for_update_on_start(cx));
                while let Some(event) = events.recv().await {
                    view.update(cx, |view, cx| view.handle_event(event, cx));
                    // Schlägt nur fehl, wenn das Fenster schon geschlossen ist.
                    let _ = handle.update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| {
                            view.follow_accepted_invite(window, cx);
                            view.follow_new_room(window, cx);
                            view.refresh_room_fields(window, cx);
                            view.refresh_profile_field(window, cx);
                            if view.widget_demo {
                                view.run_widget_demo(window, cx);
                            }
                            view.attach_widget_page(window, cx);
                        });
                    });
                }
            })
            .detach();
        });
}

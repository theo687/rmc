//! Wurzelansicht: verbindet Kernereignisse mit dem Oberflächenzustand.

use std::{path::PathBuf, rc::Rc, time::Duration};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    input::{InputEvent, InputState, TextareaState},
    message_scroller::MessageScrollerState,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, CoreEvent, RoomSummary, SessionState, Space, SyncState};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{
    attachments::Thumbnails,
    crypto::CryptoState,
    rooms::RoomFilter,
    search::MessageSearch,
    settings::Settings,
    state::{ListOp, OpenRooms},
    theme::{self, TEXT_BODY, TEXT_SMALL},
    widgets::{emblem, icon_button},
};

/// So lange bleibt eine Erfolgsmeldung stehen.
const NOTICE_DURATION: Duration = Duration::from_secs(6);

/// Nimmt Befehle der Oberfläche entgegen. Darf nicht blockieren.
pub type CommandSink = Rc<dyn Fn(Command)>;

/// Antwortziel der nächsten Nachricht.
pub(crate) struct ReplyTarget {
    pub key: String,
    pub sender_name: String,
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
    pub confirm_leave: bool,
    pub confirm_logout: bool,
    pub thumbnails: Thumbnails,
    /// Kurze Erfolgsmeldung, etwa nach dem Speichern.
    pub notice: Option<SharedString>,
    pub open: OpenRooms,
    pub reply_to: Option<ReplyTarget>,
    /// `TimelineItem::key` der Nachricht, die gerade bearbeitet wird.
    pub editing: Option<String>,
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
    /// Hält den Fokus, solange ein Dialog offen ist, damit Esc dort ankommt.
    pub dialog_focus: FocusHandle,
    pub scroller: Entity<MessageScrollerState>,
    pub settings: Settings,
    /// `None` im Demo-Betrieb: dann wird nichts gespeichert.
    pub settings_path: Option<PathBuf>,
    pub show_settings: bool,
    pub message_search: Option<MessageSearch>,
    pub window_active: bool,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    fn new(
        send: CommandSink,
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
                .placeholder("Nachricht schreiben")
        });
        let recovery_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Wiederherstellungsschlüssel oder Passphrase")
                .masked(true)
        });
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
                let empty = composer.read(cx).value().trim().is_empty();
                if empty != this.composer_empty {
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
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.submit_search(window, cx),
                _ => {}
            }),
            cx.observe_window_activation(window, |this, window, _| {
                this.window_active = window.is_window_active();
            }),
        ];

        Self {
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
            confirm_leave: false,
            confirm_logout: false,
            thumbnails: Thumbnails::default(),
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
            dialog_focus: cx.focus_handle(),
            scroller,
            settings: settings_path
                .as_deref()
                .map(Settings::load)
                .unwrap_or_default(),
            settings_path,
            show_settings: false,
            message_search: None,
            window_active: window.is_window_active(),
            _subscriptions: subscriptions,
        }
    }

    pub fn handle_event(&mut self, event: CoreEvent, cx: &mut Context<Self>) {
        match event {
            CoreEvent::Session(session) => {
                self.starting = false;
                if session == SessionState::LoggedOut {
                    self.rooms.clear();
                    self.spaces.clear();
                    self.space = None;
                    self.filter = RoomFilter::All;
                    self.invite = None;
                    self.confirm_leave = false;
                    self.confirm_logout = false;
                    self.show_settings = false;
                    self.message_search = None;
                    self.notice = None;
                    self.thumbnails.clear(cx);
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
            }
            CoreEvent::Timeline { room_id, diffs } => {
                let active = self.open.active() == Some(room_id.as_str());
                if let Some(timeline) = self.open.timelines.get_mut(&room_id) {
                    let ops: Vec<ListOp> = diffs
                        .into_iter()
                        .flat_map(|diff| timeline.apply(diff))
                        .collect();
                    if active {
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
            CoreEvent::Error { message } => self.error = Some(message.into()),
            CoreEvent::Encryption {
                device_verified,
                recovery,
            } => {
                self.crypto.device_verified = device_verified;
                self.crypto.recovery = Some(recovery);
            }
            CoreEvent::Verification(state) => self.crypto.verification = Some(state),
            CoreEvent::RecoveryKey { key } => self.crypto.recovery_key = Some(key.0),
            CoreEvent::Spaces(spaces) => {
                if !spaces.iter().any(|s| Some(&s.id) == self.space.as_ref()) {
                    self.space = None;
                }
                self.spaces = spaces;
            }
            CoreEvent::Thumbnail { room_id, key, data } => {
                self.thumbnails.fill(&room_id, &key, data);
            }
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

    fn show_notice(&mut self, notice: SharedString, cx: &mut Context<Self>) {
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

    /// Gibt den Fokus an den Dialog, damit Esc ihn schließt.
    pub fn focus_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog_focus.focus(window, cx);
        cx.notify();
    }

    /// Schließt alles, was Esc oder ein Klick daneben schließen darf.
    /// Verifizierung und Wiederherstellungsschlüssel brauchen eine Antwort.
    pub fn dismiss_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.crypto.entering_key {
            self.crypto.entering_key = false;
            self.recovery_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            // Die Einstellungen darunter bleiben offen.
            self.focus_dialog(window, cx);
            return;
        }
        self.show_settings = false;
        self.confirm_leave = false;
        self.confirm_logout = false;
        cx.notify();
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
        if let Some(key) = self.editing.clone() {
            (self.send)(Command::EditText { room_id, key, body });
            self.cancel_edit(window, cx);
            return;
        }
        let reply_to = self.reply_to.take().map(|reply| reply.key);
        (self.send)(Command::SendText {
            room_id,
            body,
            reply_to,
        });
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        self.scroller
            .update(cx, |scroller, cx| scroller.scroll_to_end(cx));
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
        self.editing = Some(key);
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

    pub fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let homeserver = self.homeserver.read(cx).value().trim().to_owned();
        let username = self.username.read(cx).value().trim().to_owned();
        let password = self.password.read(cx).value().to_string();
        if homeserver.is_empty() || username.is_empty() || password.is_empty() {
            self.error = Some("Bitte fülle alle drei Felder aus.".into());
        } else {
            self.error = None;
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
        if error.is_none() && self.notice.is_none() {
            return None;
        }
        let theme = cx.theme();
        let (popover, border, danger, primary) =
            (theme.popover, theme.border, theme.danger, theme.primary);
        let toast = |icon: IconName, color: Hsla, message: SharedString, close: Stateful<Div>| {
            div()
                .w(px(380.))
                .flex()
                .items_start()
                .gap_3()
                .pl_4()
                .pr_2()
                .py_2()
                .rounded_lg()
                .border_1()
                .border_color(border)
                .bg(popover)
                .shadow_lg()
                .occlude()
                .text_size(TEXT_SMALL)
                .line_height(px(20.))
                .child(
                    Icon::new(icon)
                        .with_size(px(18.))
                        .text_color(color)
                        .mt(px(5.)),
                )
                .child(
                    div()
                        .id("message")
                        .flex_1()
                        .min_w_0()
                        .my_1()
                        .max_h(px(160.))
                        .overflow_y_scroll()
                        .child(message),
                )
                .child(close)
        };
        let error = error.map(|message| {
            let close = div().id("error").child(
                icon_button("dismiss-error", IconName::Close, "Ausblenden")
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.error = None;
                        cx.notify();
                    })),
            );
            toast(IconName::CircleAlert, danger, message, close)
        });
        let notice = self.notice.clone().map(|message| {
            let close = div().id("notice").child(
                icon_button("dismiss-notice", IconName::Close, "Ausblenden")
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.notice = None;
                        cx.notify();
                    })),
            );
            toast(IconName::CircleCheck, primary, message, close)
        });
        Some(
            div()
                .absolute()
                .top(px(72.))
                .right_4()
                .flex()
                .flex_col()
                .gap_2()
                .children(error)
                .children(notice),
        )
    }

    /// Der oberste Dialog; Rückfragen des Servers gehen vor.
    fn dialog(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (dialog, dismissible) = if let Some(dialog) = self.crypto_dialog(cx) {
            (dialog, false)
        } else {
            let dialog = self
                .recovery_dialog(cx)
                .or_else(|| self.leave_dialog(cx))
                .or_else(|| self.settings_dialog(cx))?;
            (dialog, true)
        };
        Some(
            crate::widgets::overlay(dialog.id("dialog-card").occlude(), cx)
                .id("dialog")
                .track_focus(&self.dialog_focus)
                .when(dismissible, |overlay| {
                    overlay
                        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "escape" {
                                this.dismiss_dialog(window, cx);
                            }
                        }))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.dismiss_dialog(window, cx);
                        }))
                }),
        )
    }

    fn render_starting(&self, cx: &App) -> Div {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(cx.theme().sidebar)
            .child(emblem(IconName::MessagesSquare, px(64.), cx))
            .child(
                div()
                    .text_size(TEXT_SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .child("Sitzung wird geladen…"),
            )
    }

    pub fn can_send(&self) -> bool {
        !self.composer_empty
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.session {
            SessionState::LoggedIn { user_id } => {
                let user_id = user_id.clone();
                div()
                    .size_full()
                    .flex()
                    .child(self.render_space_rail(&user_id, cx))
                    .child(self.render_sidebar(window, cx))
                    .child(match &self.message_search {
                        Some(search) => self.render_search(search, cx).into_any_element(),
                        None => self.render_room(window, cx).into_any_element(),
                    })
                    .into_any_element()
            }
            _ if self.starting => self.render_starting(cx).into_any_element(),
            _ => self.render_login(window, cx).into_any_element(),
        };
        div()
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_size(TEXT_BODY)
            .line_height(px(22.))
            .child(content)
            .children(self.dialog(cx))
            .children(self.toasts(cx))
    }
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
            theme::install(settings.theme(), cx);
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
                    title: Some("Matrix".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let window = gpui_kit::open_window(options, cx, {
                let send = send.clone();
                move |window, cx| cx.new(|cx| AppView::new(send, settings_path, window, cx))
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
                send(Command::RestoreSession);
                while let Some(event) = events.recv().await {
                    view.update(cx, |view, cx| view.handle_event(event, cx));
                    // Schlägt nur fehl, wenn das Fenster schon geschlossen ist.
                    let _ = handle.update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| view.follow_accepted_invite(window, cx));
                    });
                }
            })
            .detach();
        });
}

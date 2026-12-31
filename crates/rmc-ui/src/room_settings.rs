//! Einstellungen eines Raums, im Hauptbereich.

use gpui_kit::component::{
    Disableable as _,
    button::Button,
    input::{InputEvent, InputState, Textarea, TextareaState},
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{
    Command, Member, MemberRole, NotificationMode, RoomChange, RoomDetails, RoomSummary,
};

use crate::{
    app::AppView,
    login::form_field,
    rooms::search_field,
    settings::{section, setting_row, settings_page, switch_row},
    theme::{
        Colors, Glyph, RADIUS, TEXT_BODY, TEXT_CAPTION, TEXT_HEAD, TEXT_SMALL, TypeScale as _,
        colors,
    },
    widgets::{DIALOG_BUTTON, Look, Shape, dialog_actions, dialog_card, glyph, icon_button, pill},
};

/// So viele Mitglieder stehen anfangs da und kommen je Klick dazu.
const MEMBER_STEP: usize = 50;
/// Ab so vielen Mitgliedern lohnt sich ein Suchfeld.
const SEARCH_FROM: usize = 10;

/// Offene Rückfrage auf dieser Seite.
pub(crate) enum Confirm {
    Remove(Member),
    Encrypt,
}

pub(crate) struct RoomSettings {
    room_id: String,
    /// `None`, bis der Kern geantwortet hat.
    details: Option<RoomDetails>,
    /// `details` ist neu und noch nicht in den Feldern.
    fields_stale: bool,
    members: Option<Vec<Member>>,
    /// Treffer der Suche als Stellen in `members`.
    found: Vec<usize>,
    /// So viele davon werden gezeichnet.
    limit: usize,
    /// Schon gewählt, aber vom Server noch nicht bestätigt.
    wanted_mode: Option<NotificationMode>,
    wanted_favourite: Option<bool>,
    /// Änderungen ohne Antwort.
    busy: Vec<RoomChange>,
    pub confirm: Option<Confirm>,

    name: Entity<InputState>,
    topic: Entity<TextareaState>,
    /// Zuletzt bekannte Werte vom Server, an denen Änderungen zu erkennen sind.
    saved_name: String,
    saved_topic: String,
    invite: Entity<InputState>,
    invite_error: Option<SharedString>,
    /// Die Einladung ist verschickt, das Feld wird geleert.
    invite_sent: bool,
    query: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

/// Stellen der Mitglieder, deren Name oder ID den Suchtext enthält.
fn find_members(members: &[Member], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let hit = |member: &Member| {
        query.is_empty()
            || member.name.to_lowercase().contains(&query)
            || member.user_id.to_lowercase().contains(&query)
    };
    (0..members.len()).filter(|&i| hit(&members[i])).collect()
}

/// Grobe Prüfung vor dem Einladen; die genaue macht der Kern.
fn check_invite(user_id: &str, members: &[Member]) -> Result<(), &'static str> {
    let complete = user_id
        .strip_prefix('@')
        .and_then(|id| id.split_once(':'))
        .is_some_and(|(name, server)| !name.is_empty() && !server.is_empty());
    if !complete || user_id.contains(char::is_whitespace) {
        return Err("Eine Matrix-ID sieht so aus: @name:server.org");
    }
    match members.iter().find(|member| member.user_id == user_id) {
        Some(member) if member.is_invited => Err("Diese Person ist schon eingeladen."),
        Some(_) => Err("Diese Person ist schon im Raum."),
        None => Ok(()),
    }
}

/// Neuer Feldinhalt, wenn der Server einen anderen Wert meldet. Was gerade
/// bearbeitet wird, bleibt stehen.
pub(crate) fn refreshed(field: &str, saved: &str, server: &str) -> Option<String> {
    (field == saved && field != server).then(|| server.to_owned())
}

/// Meldung zum Ausgang einer Änderung: `Err` für Fehler, sonst eine kurze
/// Bestätigung, falls man sie der Seite nicht ohnehin ansieht.
fn outcome(change: &RoomChange, error: Option<&str>) -> Result<Option<String>, String> {
    let (failed, done) = match change {
        RoomChange::Profile { .. } => ("Nicht gespeichert".into(), Some("Gespeichert".into())),
        RoomChange::Avatar(Some(_)) => (
            "Raumbild nicht geändert".into(),
            Some("Raumbild geändert".into()),
        ),
        RoomChange::Avatar(None) => (
            "Raumbild nicht entfernt".into(),
            Some("Raumbild entfernt".into()),
        ),
        RoomChange::Notifications(_) => ("Benachrichtigungen nicht geändert".into(), None),
        RoomChange::Favourite(_) => ("Favorit nicht geändert".into(), None),
        RoomChange::Invite(id) => (
            format!("{id} nicht eingeladen"),
            Some(format!("{id} ist eingeladen")),
        ),
        RoomChange::Remove(id) => (
            format!("{id} nicht entfernt"),
            Some(format!("{id} ist entfernt")),
        ),
        RoomChange::Ban(id) => (
            format!("{id} nicht gesperrt"),
            Some(format!("{id} ist gesperrt")),
        ),
        RoomChange::Unban(id) => (
            format!("Sperre für {id} nicht aufgehoben"),
            Some(format!("Sperre für {id} ist aufgehoben")),
        ),
        RoomChange::EnableEncryption => (
            "Verschlüsselung nicht eingeschaltet".to_owned(),
            Some("Verschlüsselung ist eingeschaltet".to_owned()),
        ),
    };
    match error {
        Some(error) => Err(format!("{failed}. {error}")),
        None => Ok(done),
    }
}

impl AppView {
    /// Öffnet die Einstellungen des offenen Raums.
    pub(crate) fn open_room_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        self.room_menu = false;
        self.message_search = None;
        self.close_widgets();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name des Raums"));
        let topic = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .placeholder("Worum geht es hier?")
        });
        let invite = cx.new(|cx| InputState::new(window, cx).placeholder("@name:server.org"));
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Mitglieder suchen"));
        let subscriptions = vec![
            cx.subscribe_in(&name, window, |this, _, event, _, cx| match event {
                InputEvent::PressEnter { .. } => this.save_room_profile(cx),
                _ => cx.notify(),
            }),
            cx.observe(&topic, |_, _, cx| cx.notify()),
            cx.subscribe_in(&invite, window, |this, _, event, _, cx| match event {
                InputEvent::PressEnter { .. } => this.invite_member(cx),
                InputEvent::Change => {
                    if let Some(settings) = &mut this.room_settings {
                        settings.invite_error = None;
                    }
                    cx.notify();
                }
                _ => cx.notify(),
            }),
            cx.subscribe_in(&query, window, |this, _, event, _, cx| {
                if let Some(settings) = &mut this.room_settings
                    && matches!(event, InputEvent::Change)
                {
                    settings.limit = MEMBER_STEP;
                    settings.search(cx);
                }
                cx.notify();
            }),
        ];
        (self.send)(Command::WatchRoom {
            room_id: Some(room_id.clone()),
        });
        self.room_settings = Some(RoomSettings {
            room_id,
            details: None,
            fields_stale: false,
            members: None,
            found: Vec::new(),
            limit: MEMBER_STEP,
            wanted_mode: None,
            wanted_favourite: None,
            busy: Vec::new(),
            confirm: None,
            name,
            topic,
            saved_name: String::new(),
            saved_topic: String::new(),
            invite,
            invite_error: None,
            invite_sent: false,
            query,
            _subscriptions: subscriptions,
        });
        // Damit Esc in der Ansicht ankommt.
        self.focus_view(window, cx);
    }

    pub(crate) fn close_room_settings(&mut self) {
        if self.room_settings.take().is_some() {
            (self.send)(Command::WatchRoom { room_id: None });
        }
    }

    /// Schließt die Seite, wenn es den Raum nicht mehr gibt, etwa weil man
    /// daraus entfernt wurde.
    pub(crate) fn drop_stale_room_settings(&mut self) {
        let gone = self.room_settings.as_ref().is_some_and(|settings| {
            !self
                .rooms
                .iter()
                .any(|room| room.id == settings.room_id && !room.is_invite)
        });
        if gone {
            self.close_room_settings();
        }
    }

    fn room_settings_for(&mut self, room_id: &str) -> Option<&mut RoomSettings> {
        self.room_settings
            .as_mut()
            .filter(|settings| settings.room_id == room_id)
    }

    pub(crate) fn room_details_changed(&mut self, details: RoomDetails) {
        if let Some(settings) = self.room_settings_for(&details.room_id) {
            settings
                .wanted_mode
                .take_if(|mode| *mode == details.notifications);
            settings
                .wanted_favourite
                .take_if(|wanted| *wanted == details.is_favourite);
            settings.details = Some(details);
            settings.fields_stale = true;
        }
    }

    pub(crate) fn room_members_changed(&mut self, room_id: &str, members: Vec<Member>, cx: &App) {
        if let Some(settings) = self.room_settings_for(room_id) {
            settings.members = Some(members);
            settings.search(cx);
        }
    }

    pub(crate) fn room_change_finished(
        &mut self,
        room_id: &str,
        change: RoomChange,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if let Some(settings) = self.room_settings_for(room_id) {
            if let Some(index) = settings.busy.iter().position(|busy| *busy == change) {
                settings.busy.remove(index);
            }
            match (&change, error.is_some()) {
                (RoomChange::Notifications(_), true) => settings.wanted_mode = None,
                (RoomChange::Favourite(_), true) => settings.wanted_favourite = None,
                (RoomChange::Invite(_), false) => settings.invite_sent = true,
                // Der Sync bringt den Stand erst danach.
                (RoomChange::Profile { name, topic }, false) => {
                    if let Some(name) = name {
                        settings.saved_name.clone_from(name);
                    }
                    if let Some(topic) = topic {
                        settings.saved_topic.clone_from(topic);
                    }
                }
                _ => {}
            }
        }
        match outcome(&change, error) {
            Ok(Some(notice)) => self.show_notice(notice.into(), cx),
            Ok(None) => {}
            Err(message) => self.error = Some(message.into()),
        }
    }

    /// Übernimmt neue Werte vom Server in die Felder.
    pub(crate) fn refresh_room_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &mut self.room_settings else {
            return;
        };
        if std::mem::take(&mut settings.invite_sent) {
            settings
                .invite
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        let Some(details) = settings
            .details
            .as_ref()
            .filter(|_| std::mem::take(&mut settings.fields_stale))
        else {
            return;
        };
        let name = details.name.clone().unwrap_or_default();
        let topic = details.topic.clone().unwrap_or_default();
        if let Some(value) = refreshed(&settings.name.read(cx).value(), &settings.saved_name, &name)
        {
            settings
                .name
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
        if let Some(value) = refreshed(
            &settings.topic.read(cx).value(),
            &settings.saved_topic,
            &topic,
        ) {
            settings
                .topic
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
        settings.saved_name = name;
        settings.saved_topic = topic;
    }

    /// Schickt eine Änderung ab, sofern dieselbe nicht schon läuft.
    fn change_room(&mut self, change: RoomChange, cx: &mut Context<Self>) {
        if let Some(settings) = &mut self.room_settings
            && !settings.busy.contains(&change)
        {
            settings.busy.push(change.clone());
            // Eine ältere Meldung würde sonst wie die Antwort darauf wirken.
            self.error = None;
            (self.send)(Command::ChangeRoom {
                room_id: settings.room_id.clone(),
                change,
            });
        }
        cx.notify();
    }

    fn save_room_profile(&mut self, cx: &mut Context<Self>) {
        let change = self
            .room_settings
            .as_ref()
            .filter(|settings| !settings.saving())
            .and_then(|settings| settings.edited_profile(cx));
        if let Some(change) = change {
            self.change_room(change, cx);
        }
    }

    fn discard_room_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = &self.room_settings {
            let (name, topic) = (settings.saved_name.clone(), settings.saved_topic.clone());
            settings
                .name
                .update(cx, |input, cx| input.set_value(name, window, cx));
            settings
                .topic
                .update(cx, |input, cx| input.set_value(topic, window, cx));
        }
        cx.notify();
    }

    fn pick_room_avatar(&mut self, cx: &mut Context<Self>) {
        let Some(room_id) = self.room_settings.as_ref().map(|s| s.room_id.clone()) else {
            return;
        };
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Auswählen".into()),
        });
        cx.spawn(async move |view, cx| {
            let result = choice.await;
            let _ = view.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    // Inzwischen kann ein anderer Raum offen sein.
                    if this.room_settings_for(&room_id).is_some()
                        && let Some(path) = paths.into_iter().next()
                    {
                        this.change_room(RoomChange::Avatar(Some(path)), cx);
                    }
                }
                Ok(Err(error)) => {
                    this.error = Some(format!("Dateidialog: {error}").into());
                    cx.notify();
                }
                // Abgebrochen.
                _ => {}
            });
        })
        .detach();
    }

    fn choose_mode(&mut self, mode: NotificationMode, cx: &mut Context<Self>) {
        let Some(settings) = &mut self.room_settings else {
            return;
        };
        let Some(details) = &settings.details else {
            return;
        };
        // Erst die laufende Änderung abwarten, sonst entscheidet der Zufall.
        if settings.wanted_mode.is_some() || details.notifications == mode {
            return;
        }
        let own = (mode != details.default_notifications).then_some(mode);
        settings.wanted_mode = Some(mode);
        self.change_room(RoomChange::Notifications(own), cx);
    }

    fn toggle_favourite(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = &mut self.room_settings else {
            return;
        };
        let Some(details) = &settings.details else {
            return;
        };
        if settings.wanted_favourite.is_none() {
            let favourite = !details.is_favourite;
            settings.wanted_favourite = Some(favourite);
            self.change_room(RoomChange::Favourite(favourite), cx);
        }
    }

    fn invite_member(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = &mut self.room_settings else {
            return;
        };
        let user_id = settings.invite.read(cx).value().trim().to_owned();
        match check_invite(&user_id, settings.members.as_deref().unwrap_or_default()) {
            Ok(()) => self.change_room(RoomChange::Invite(user_id), cx),
            Err(problem) => {
                settings.invite_error = Some(problem.into());
                cx.notify();
            }
        }
    }

    fn ask_in_room(&mut self, confirm: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = &mut self.room_settings {
            settings.confirm = Some(confirm);
        }
        self.focus_view(window, cx);
    }

    /// Ob auf dieser Seite gerade eine Rückfrage offen ist.
    pub(crate) fn room_confirm_open(&self) -> bool {
        self.room_settings
            .as_ref()
            .is_some_and(|settings| settings.confirm.is_some())
    }

    pub(crate) fn room_settings_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let settings = self.room_settings.as_ref()?;
        let (card, label, change) = match settings.confirm.as_ref()? {
            Confirm::Encrypt => (
                dialog_card(
                    "Verschlüsselung einschalten?",
                    "Das lässt sich nicht mehr ausschalten. Neue Nachrichten können dann nur \
                     noch die Mitglieder lesen, bisherige bleiben unverschlüsselt.",
                    cx,
                ),
                "Einschalten",
                RoomChange::EnableEncryption,
            ),
            Confirm::Remove(member) => {
                let Member { name, user_id, .. } = member;
                let (title, text, label) = if member.is_invited {
                    (
                        format!("Einladung an „{name}“ zurückziehen?"),
                        format!("{user_id} kann dem Raum dann nicht mehr beitreten."),
                        "Zurückziehen",
                    )
                } else {
                    (
                        format!("„{name}“ entfernen?"),
                        format!(
                            "{user_id} sieht neue Nachrichten in diesem Raum dann nicht mehr. \
                             Du kannst die Person später wieder einladen."
                        ),
                        "Entfernen",
                    )
                };
                let change = RoomChange::Remove(user_id.clone());
                (dialog_card(title, text, cx), label, change)
            }
        };
        Some(card.child(
            dialog_actions(
                [
                    pill("room-confirm", label, Look::Danger, DIALOG_BUTTON, cx).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.dismiss_dialog(window, cx);
                            this.change_room(change.clone(), cx);
                        }),
                    ),
                    pill("room-cancel", "Abbrechen", Look::Quiet, DIALOG_BUTTON, cx).on_click(
                        cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx)),
                    ),
                ],
            ),
        ))
    }

    pub(crate) fn render_room_settings(
        &self,
        settings: &RoomSettings,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let room = self.rooms.iter().find(|room| room.id == settings.room_id);
        let mut parts: Vec<Div> = room
            .map(|room| self.room_head(room, settings, cx))
            .into_iter()
            .collect();
        match &settings.details {
            None => parts.push(div().text_color(c.muted).child("Wird geladen…")),
            Some(details) => {
                // In Direktnachrichten stehen Name und Bild für die andere Person.
                if !details.is_direct {
                    parts.push(self.profile_section(settings, details, window, cx));
                }
                parts.push(self.list_section(settings, details, cx));
                parts.push(self.notification_section(settings, details, cx));
                parts.push(self.security_section(settings, details, cx));
                if !details.is_direct {
                    parts.push(self.member_section(settings, details, window, cx));
                }
            }
        }
        let close = icon_button(
            "close-room-settings",
            Glyph::Close,
            px(44.),
            "Raumeinstellungen schließen (Esc)",
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_room_settings();
            this.focus_view(window, cx);
        }));
        settings_page("Raumeinstellungen", close, parts, cx)
    }

    /// Bild und Name, dazu wer oder wie viele dabei sind.
    fn room_head(
        &self,
        room: &RoomSummary,
        settings: &RoomSettings,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let direct = settings.details.as_ref().map(|details| details.is_direct);
        let partner = settings
            .members
            .iter()
            .flatten()
            .find(|member| !member.is_own);
        let line = match (direct, partner) {
            (Some(true), Some(partner)) => partner.user_id.clone(),
            (Some(true), None) | (None, _) => String::new(),
            (Some(false), _) => member_count(settings),
        };
        div()
            .flex()
            .items_center()
            .gap(px(14.))
            .child(self.face(
                room.avatar_url.as_deref(),
                &room.id,
                &room.name,
                px(56.),
                Shape::of_room(room.is_direct),
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .type_scale(TEXT_HEAD)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(room.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .type_scale(TEXT_SMALL)
                            .text_color(c.muted)
                            .child(line),
                    ),
            )
            .child(
                pill("room-leave", "Raum verlassen", Look::Warn, px(40.), cx)
                    .flex_none()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.confirm_leave = true;
                        this.focus_view(window, cx);
                    })),
            )
    }

    /// Raumbild, Name und Thema; Felder nur, wo man sie ändern darf.
    fn profile_section(
        &self,
        settings: &RoomSettings,
        details: &RoomDetails,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let rights = details.rights;
        let saving = settings.saving();
        let avatar = rights.avatar.then(|| {
            let busy = settings
                .busy
                .iter()
                .any(|change| matches!(change, RoomChange::Avatar(_)));
            let text = match (busy, &details.avatar_url) {
                (true, _) => "Wird geändert…",
                (false, Some(_)) => "Sehen alle Mitglieder",
                (false, None) => "Noch keines gewählt",
            };
            let label = if details.avatar_url.is_some() {
                "Ändern"
            } else {
                "Auswählen"
            };
            setting_row("Raumbild", text, &c)
                .children(details.avatar_url.is_some().then(|| {
                    pill("remove-room-avatar", "Entfernen", Look::Quiet, px(36.), cx)
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_room(RoomChange::Avatar(None), cx);
                        }))
                }))
                .child(
                    pill("pick-room-avatar", label, Look::Edge, px(36.), cx)
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.pick_room_avatar(cx))),
                )
        });
        let name = if rights.name {
            form_field("Name", &settings.name, false, saving, false, window, cx)
        } else {
            let name = details.name.clone();
            setting_row("Name", name.unwrap_or_else(|| "Keiner".into()), &c)
        };
        let topic = if rights.topic {
            topic_field(&settings.topic, saving, window, cx)
        } else {
            let topic = details.topic.clone();
            setting_row("Thema", topic.unwrap_or_else(|| "Keines".into()), &c)
        };
        let edited = saving || settings.edited_profile(cx).is_some();
        let actions = edited.then(|| {
            let label = if saving {
                "Wird gespeichert…"
            } else {
                "Speichern"
            };
            div()
                .flex()
                .gap_1p5()
                .child(
                    pill("save-room", label, Look::Primary, px(40.), cx)
                        .disabled(saving)
                        .on_click(cx.listener(|this, _, _, cx| this.save_room_profile(cx))),
                )
                .when(!saving, |actions| {
                    actions.child(
                        pill("discard-room", "Verwerfen", Look::Quiet, px(40.), cx).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.discard_room_profile(window, cx);
                            }),
                        ),
                    )
                })
        });
        let locked = !(rights.name || rights.topic || rights.avatar);
        section("Raum", &c)
            .children(avatar)
            .child(name.when(rights.name, |field| field.mt_4()))
            .child(topic.when(rights.topic, |field| field.mt_4()))
            .children(actions.map(|actions| actions.mt_4()))
            .when(locked, |section| {
                section.child(note("Du darfst das in diesem Raum nicht ändern.", &c))
            })
    }

    fn list_section(
        &self,
        settings: &RoomSettings,
        details: &RoomDetails,
        cx: &mut Context<Self>,
    ) -> Div {
        let favourite = settings.wanted_favourite.unwrap_or(details.is_favourite);
        section("Raumliste", &colors(cx)).child(
            switch_row(
                "room-favourite",
                "Favorit",
                "Steht in der Raumliste ganz oben",
                favourite,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_favourite(cx))),
        )
    }

    fn notification_section(
        &self,
        settings: &RoomSettings,
        details: &RoomDetails,
        cx: &mut Context<Self>,
    ) -> Div {
        const MODES: [(NotificationMode, &str, &str, &str); 3] = [
            (
                NotificationMode::All,
                "mode-all",
                "Alle Nachrichten",
                "Jede neue Nachricht",
            ),
            (
                NotificationMode::Mentions,
                "mode-mentions",
                "Nur Erwähnungen",
                "Nur wenn dich jemand erwähnt",
            ),
            (
                NotificationMode::Muted,
                "mode-muted",
                "Stumm",
                "Nichts, auch keine Erwähnungen",
            ),
        ];
        let c = colors(cx);
        let current = settings.wanted_mode.unwrap_or(details.notifications);
        let rows = MODES.map(|(mode, id, title, text)| {
            let selected = mode == current;
            let text = if mode == details.default_notifications {
                format!("{text} · Standard")
            } else {
                text.to_owned()
            };
            setting_row(title, text, &c)
                .children(selected.then(|| glyph(Glyph::Check, px(20.)).flex_none()))
                .id(id)
                .role(Role::RadioButton)
                .aria_label(title)
                .aria_selected(selected)
                .tab_index(0)
                .focus_visible(|row| row.border_color(c.text))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.choose_mode(mode, cx)))
        });
        section("Benachrichtigungen", &c).children(rows).when(
            !self.settings.notifications,
            |section| {
                section.child(note(
                    "Desktop-Benachrichtigungen sind in den Einstellungen ganz ausgeschaltet.",
                    &c,
                ))
            },
        )
    }

    fn security_section(
        &self,
        settings: &RoomSettings,
        details: &RoomDetails,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let busy = settings.busy.contains(&RoomChange::EnableEncryption);
        let text = match details.is_encrypted {
            Some(true) => "Eingeschaltet. Nur die Mitglieder können mitlesen",
            Some(false) => "Ausgeschaltet. Der Server kann mitlesen",
            None => "Der Stand ist noch nicht bekannt",
        };
        let enable =
            (details.is_encrypted == Some(false) && details.rights.encryption).then(|| {
                let label = if busy {
                    "Wird eingeschaltet…"
                } else {
                    "Einschalten"
                };
                pill("room-encrypt", label, Look::Edge, px(36.), cx)
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.ask_in_room(Confirm::Encrypt, window, cx);
                    }))
            });
        section("Sicherheit", &c).child(setting_row("Verschlüsselung", text, &c).children(enable))
    }

    fn member_section(
        &self,
        settings: &RoomSettings,
        details: &RoomDetails,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let invite = details
            .rights
            .invite
            .then(|| self.invite_field(settings, window, cx));
        let members = settings.members.as_deref();
        let query = (members.is_some_and(|members| members.len() > SEARCH_FROM)).then(|| {
            let focused = settings.query.read(cx).focus_handle(cx).is_focused(window);
            search_field(&settings.query, focused, &c).mt_4().mb_1()
        });
        let rows = members.map(|members| {
            settings
                .found
                .iter()
                .take(settings.limit)
                .filter_map(|&index| members.get(index))
                .map(|member| self.member_row(member, settings, cx))
                .collect::<Vec<_>>()
        });
        let hint = match &rows {
            None => Some("Mitglieder werden geladen…"),
            Some(rows) if rows.is_empty() => Some("Niemand heißt so."),
            _ => None,
        };
        let hidden = settings.found.len().saturating_sub(settings.limit);
        let more = (hidden > 0).then(|| {
            let label = format!("Mehr anzeigen (noch {hidden})");
            div().mt_3().flex().justify_center().child(
                pill("more-members", label, Look::Edge, px(36.), cx).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(settings) = &mut this.room_settings {
                            settings.limit += MEMBER_STEP;
                        }
                        cx.notify();
                    },
                )),
            )
        });
        section("Mitglieder", &c)
            .children(invite)
            .children(query)
            .children(rows.into_iter().flatten())
            .children(hint.map(|hint| note(hint, &c)))
            .children(more)
    }

    fn invite_field(
        &self,
        settings: &RoomSettings,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let busy = settings
            .busy
            .iter()
            .any(|change| matches!(change, RoomChange::Invite(_)));
        let failed = settings.invite_error.is_some();
        let empty = settings.invite.read(cx).value().trim().is_empty();
        let field = form_field(
            "Einladen",
            &settings.invite,
            false,
            busy,
            failed,
            window,
            cx,
        );
        div()
            .mt_2()
            .mb_2()
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(field.flex_1().min_w_0())
                    .child(
                        div().flex_none().pb(px(3.)).child(
                            pill(
                                "invite-member",
                                if busy { "Lädt ein…" } else { "Einladen" },
                                Look::Edge,
                                px(40.),
                                cx,
                            )
                            .disabled(busy || empty)
                            .on_click(cx.listener(|this, _, _, cx| this.invite_member(cx))),
                        ),
                    ),
            )
            .children(settings.invite_error.clone().map(|error| {
                div()
                    .mt_1p5()
                    .type_scale(TEXT_SMALL)
                    .text_color(colors(cx).danger)
                    .child(error)
            }))
    }

    fn member_row(&self, member: &Member, settings: &RoomSettings, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let label = match (member.is_invited, member.role) {
            (true, _) => Some("Eingeladen"),
            (false, MemberRole::Admin) => Some("Admin"),
            (false, MemberRole::Moderator) => Some("Moderator"),
            (false, MemberRole::Member) => None,
        };
        let remove: Option<Button> = member.removable.then(|| {
            let busy = settings
                .busy
                .contains(&RoomChange::Remove(member.user_id.clone()));
            let tooltip = if member.is_invited {
                "Einladung zurückziehen"
            } else {
                "Aus dem Raum entfernen"
            };
            let member = member.clone();
            icon_button(
                SharedString::from(format!("remove-{}", member.user_id)),
                Glyph::Close,
                px(36.),
                tooltip,
                cx,
            )
            .disabled(busy)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ask_in_room(Confirm::Remove(member.clone()), window, cx);
            }))
        });
        let name = if member.is_own {
            format!("{} (du)", member.name)
        } else {
            member.name.clone()
        };
        let person = (!member.is_own).then(|| member.clone());
        let who = div()
            .id(SharedString::from(format!("member-{}", member.user_id)))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_3()
            .when_some(person, |who, member| {
                who.cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_person(
                            member.user_id.clone(),
                            member.name.clone(),
                            member.avatar_url.clone(),
                            window,
                            cx,
                        );
                    }))
            })
            .child(self.face(
                member.avatar_url.as_deref(),
                &member.user_id,
                &member.name,
                px(36.),
                Shape::Person,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                    .child(
                        div()
                            .truncate()
                            .type_scale(TEXT_SMALL)
                            .text_color(c.muted)
                            .child(member.user_id.clone()),
                    ),
            );
        div()
            .h(px(56.))
            .flex()
            .items_center()
            .gap_3()
            .child(who)
            .children(label.map(|label| {
                div()
                    .flex_none()
                    .type_scale(TEXT_CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.muted)
                    .child(label)
            }))
            .children(remove)
    }
}

impl RoomSettings {
    /// Wendet den Suchtext auf die Mitglieder an.
    fn search(&mut self, cx: &App) {
        let query = self.query.read(cx).value();
        self.found = find_members(self.members.as_deref().unwrap_or_default(), &query);
    }

    fn saving(&self) -> bool {
        self.busy
            .iter()
            .any(|change| matches!(change, RoomChange::Profile { .. }))
    }

    /// Was in den Feldern anders ist als auf dem Server.
    fn edited_profile(&self, cx: &App) -> Option<RoomChange> {
        let rights = self.details.as_ref()?.rights;
        let edited = |allowed: bool, value: SharedString, saved: &str| {
            let value = value.trim();
            (allowed && value != saved.trim()).then(|| value.to_owned())
        };
        let name = edited(rights.name, self.name.read(cx).value(), &self.saved_name);
        let topic = edited(rights.topic, self.topic.read(cx).value(), &self.saved_topic);
        (name.is_some() || topic.is_some()).then_some(RoomChange::Profile { name, topic })
    }
}

fn member_count(settings: &RoomSettings) -> String {
    match settings.details.as_ref().map_or(0, |d| d.member_count) {
        1 => "1 Mitglied".to_owned(),
        count => format!("{count} Mitglieder"),
    }
}

fn note(text: &'static str, c: &Colors) -> Div {
    div()
        .mt_2()
        .type_scale(TEXT_SMALL)
        .text_color(c.muted)
        .child(text)
}

/// Mehrzeiliges Feld für das Thema, passend zu `form_field`.
fn topic_field(state: &Entity<TextareaState>, disabled: bool, window: &Window, cx: &App) -> Div {
    let c = colors(cx);
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .type_scale(TEXT_SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .child("Thema"),
        )
        .child(
            div()
                .min_h(px(46.))
                .px(px(4.))
                .flex()
                .items_center()
                .rounded(RADIUS)
                .border_1()
                .border_color(c.edge)
                .bg(c.panel)
                .when(focused, |field| field.shadow(c.focus_ring()))
                .child(
                    Textarea::new(state)
                        .appearance(false)
                        .text_size(TEXT_BODY.0)
                        .line_height(TEXT_BODY.1)
                        .disabled(disabled),
                ),
        )
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{Member, MemberRole, RoomChange, check_invite, find_members, outcome, refreshed};

    fn member(user_id: &str, name: &str, is_invited: bool) -> Member {
        Member {
            user_id: user_id.into(),
            name: name.into(),
            avatar_url: None,
            role: MemberRole::Member,
            is_invited,
            is_own: false,
            removable: false,
        }
    }

    #[test]
    fn members_are_found_by_name_and_id() {
        let members = [
            member("@anna:demo", "Änne", false),
            member("@ben:demo", "Ben", false),
        ];
        assert_eq!(find_members(&members, ""), [0, 1]);
        assert_eq!(find_members(&members, " änn "), [0]);
        assert_eq!(find_members(&members, "@BEN"), [1]);
        assert!(find_members(&members, "mira").is_empty());
    }

    #[test]
    fn invites_need_a_complete_id_of_someone_new() {
        let members = [
            member("@anna:demo", "Anna", false),
            member("@ben:demo", "Ben", true),
        ];
        assert_eq!(check_invite("@mira:demo:8448", &members), Ok(()));
        for wrong in ["", "mira", "@mira", "@:demo", "@mira:", "@mi ra:demo"] {
            assert!(check_invite(wrong, &members).is_err(), "{wrong}");
        }
        assert!(check_invite("@anna:demo", &members).is_err());
        assert!(check_invite("@ben:demo", &members).is_err());
    }

    #[test]
    fn server_values_do_not_overwrite_edits() {
        assert_eq!(refreshed("alt", "alt", "neu").as_deref(), Some("neu"));
        assert_eq!(refreshed("Entwurf", "alt", "neu"), None);
        assert_eq!(refreshed("alt", "alt", "alt"), None);
    }

    #[test]
    fn failures_name_the_change_and_the_reason() {
        let invite = RoomChange::Invite("@mira:demo".into());
        assert_eq!(
            outcome(&invite, Some("Nicht erlaubt")),
            Err("@mira:demo nicht eingeladen. Nicht erlaubt".into())
        );
        assert_eq!(outcome(&RoomChange::Favourite(true), None), Ok(None));
    }
}

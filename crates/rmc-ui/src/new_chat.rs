//! Neue Unterhaltungen: der Dialog „Neuer Chat“ und die Personenkarte.

use gpui_kit::component::{
    Disableable as _,
    input::{InputEvent, InputState},
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, NewRoom, NewRoomRequest, UserHit};

use crate::{
    app::AppView,
    login::form_field,
    rooms::{RoomFilter, search_field},
    settings::switch_row,
    theme::{RADIUS, TEXT_SMALL, TypeScale as _, colors},
    widgets::{DIALOG_BUTTON, Look, Shape, choice, dialog_actions, dialog_card, pill},
};

/// Ab so vielen Zeichen wird im Verzeichnis gesucht.
const SEARCH_FROM: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Direct,
    Create,
    Join,
}

pub(crate) struct NewChat {
    tab: Tab,
    query: Entity<InputState>,
    name: Entity<InputState>,
    topic: Entity<InputState>,
    alias: Entity<InputState>,
    target: Entity<InputState>,
    public: bool,
    encrypted: bool,
    /// Antwort auf die zuletzt gesuchte Eingabe.
    found: Option<Result<Vec<UserHit>, String>>,
    busy: bool,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

/// Angeklickte Person.
pub(crate) struct Person {
    pub user_id: String,
    pub name: String,
    /// `mxc://`-URI.
    pub avatar_url: Option<String>,
    busy: bool,
    error: Option<SharedString>,
}

/// Ob die Eingabe schon eine vollständige Matrix-ID ist.
fn is_user_id(input: &str) -> bool {
    input
        .strip_prefix('@')
        .and_then(|id| id.split_once(':'))
        .is_some_and(|(name, server)| !name.is_empty() && !server.is_empty())
        && !input.contains(char::is_whitespace)
}

impl AppView {
    pub(crate) fn open_new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let query = input("Name oder @name:server.org", window, cx);
        let name = input("z. B. Küche", window, cx);
        let topic = input("Worum geht es?", window, cx);
        let alias = input("z. B. kueche", window, cx);
        let target = input("#raum:server.org", window, cx);
        let mut subscriptions =
            vec![
                cx.subscribe_in(&query, window, |this, _, event, _, cx| match event {
                    InputEvent::Change => this.search_people(cx),
                    InputEvent::PressEnter { .. } => {
                        let typed = this
                            .new_chat
                            .as_ref()
                            .map(|new| new.query.read(cx).value().trim().to_owned());
                        if let Some(user_id) = typed.filter(|id| is_user_id(id)) {
                            this.start_direct(user_id, cx);
                        }
                    }
                    _ => {}
                }),
            ];
        for field in [&name, &topic, &alias, &target] {
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this, _, event, _, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit_new_chat(cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ));
        }
        query.update(cx, |input, cx| input.focus(window, cx));
        self.side_open = false;
        self.room_menu = false;
        self.new_chat = Some(NewChat {
            tab: Tab::Direct,
            query,
            name,
            topic,
            alias,
            target,
            public: false,
            encrypted: true,
            found: None,
            busy: false,
            error: None,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn search_people(&mut self, cx: &mut Context<Self>) {
        let Some(new) = &mut self.new_chat else {
            return;
        };
        new.found = None;
        new.error = None;
        let query = new.query.read(cx).value().trim().to_owned();
        if query.chars().count() >= SEARCH_FROM {
            (self.send)(Command::SearchUsers { query });
        }
        cx.notify();
    }

    pub(crate) fn show_user_results(
        &mut self,
        query: &str,
        result: Result<Vec<UserHit>, String>,
        cx: &App,
    ) {
        if let Some(new) = &mut self.new_chat
            && new.query.read(cx).value().trim() == query
        {
            new.found = Some(result);
        }
    }

    fn start_direct(&mut self, user_id: String, cx: &mut Context<Self>) {
        if let Some(new) = &mut self.new_chat {
            if std::mem::replace(&mut new.busy, true) {
                return;
            }
            new.error = None;
        }
        (self.send)(Command::StartDirect { user_id });
        cx.notify();
    }

    fn submit_new_chat(&mut self, cx: &mut Context<Self>) {
        let Some(new) = &mut self.new_chat else {
            return;
        };
        if new.busy {
            return;
        }
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let command = match new.tab {
            Tab::Direct => return,
            Tab::Create => Command::CreateRoom(NewRoomRequest {
                name: text(&new.name),
                topic: text(&new.topic),
                public: new.public,
                encrypted: !new.public && new.encrypted,
                alias: text(&new.alias),
            }),
            Tab::Join => Command::JoinRoom {
                target: text(&new.target),
            },
        };
        let empty = match &command {
            Command::CreateRoom(request) => request.name.is_empty(),
            Command::JoinRoom { target } => target.is_empty(),
            _ => false,
        };
        if !empty {
            new.busy = true;
            new.error = None;
            (self.send)(command);
            cx.notify();
        }
    }

    pub(crate) fn new_chat_finished(
        &mut self,
        result: Result<NewRoom, String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(room) => {
                self.new_chat = None;
                self.person = None;
                if room.is_space {
                    self.show_notice("Space beigetreten".into(), cx);
                } else {
                    self.pending_room = Some(room.room_id);
                }
            }
            Err(message) => {
                if let Some(new) = &mut self.new_chat {
                    new.busy = false;
                    new.error = Some(message.into());
                } else if let Some(person) = &mut self.person {
                    person.busy = false;
                    person.error = Some(message.into());
                } else {
                    // Der Dialog wurde inzwischen geschlossen.
                    self.error = Some(message.into());
                }
            }
        }
    }

    /// Öffnet den neuen Raum, sobald er in der Raumliste steht.
    pub(crate) fn follow_new_room(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let arrived = self.pending_room.as_ref().is_some_and(|id| {
            self.rooms
                .iter()
                .any(|room| room.id == *id && !room.is_invite)
        });
        let Some(room_id) = self.pending_room.take_if(|_| arrived) else {
            return;
        };
        // Sonst bliebe die neue Zeile hinter einem Filter verborgen.
        self.space = None;
        self.filter = RoomFilter::All;
        self.open_room(room_id, window, cx);
    }

    pub(crate) fn show_person(
        &mut self,
        user_id: String,
        name: String,
        avatar_url: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.person = Some(Person {
            user_id,
            name,
            avatar_url,
            busy: false,
            error: None,
        });
        self.focus_view(window, cx);
    }

    pub(crate) fn person_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let person = self.person.as_ref()?;
        let face = self.face(
            person.avatar_url.as_deref(),
            &person.user_id,
            &person.name,
            px(72.),
            Shape::Person,
            cx,
        );
        let label = if person.busy {
            "Wird geöffnet…"
        } else {
            "Nachricht schreiben"
        };
        let user_id = person.user_id.clone();
        Some(
            dialog_card(person.name.clone(), person.user_id.clone(), cx)
                .child(div().flex().justify_center().child(face))
                .children(person.error.clone().map(|error| error_line(error, cx)))
                .child(dialog_actions([
                    pill("person-write", label, Look::Primary, DIALOG_BUTTON, cx)
                        .disabled(person.busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(person) = &mut this.person {
                                person.busy = true;
                                person.error = None;
                            }
                            this.start_direct(user_id.clone(), cx);
                        })),
                    pill("person-close", "Schließen", Look::Quiet, DIALOG_BUTTON, cx).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.dismiss_dialog(window, cx);
                        }),
                    ),
                ])),
        )
    }

    pub(crate) fn new_chat_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let new = self.new_chat.as_ref()?;
        let tabs = [
            (Tab::Direct, "tab-direct", "Person"),
            (Tab::Create, "tab-create", "Raum erstellen"),
            (Tab::Join, "tab-join", "Beitreten"),
        ]
        .map(|(tab, id, label)| {
            choice(id, label, new.tab == tab, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    if let Some(new) = &mut this.new_chat {
                        new.tab = tab;
                        new.error = None;
                        let first = match tab {
                            Tab::Direct => &new.query,
                            Tab::Create => &new.name,
                            Tab::Join => &new.target,
                        };
                        first.update(cx, |input, cx| input.focus(window, cx));
                    }
                    cx.notify();
                },
            ))
        });
        let (text, body, action) = match new.tab {
            Tab::Direct => (
                "Schreib jemandem direkt.",
                self.people_search(new, window, cx),
                None,
            ),
            Tab::Create => (
                "Ein neuer Raum für mehrere Personen. Einladen kannst du danach \
                 in den Raumeinstellungen.",
                self.create_form(new, window, cx),
                Some(if new.busy {
                    "Wird erstellt…"
                } else {
                    "Raum erstellen"
                }),
            ),
            Tab::Join => (
                "Mit Adresse, Raum-ID oder Einladungslink.",
                div().child(form_field(
                    "Raum oder Space",
                    &new.target,
                    false,
                    new.busy,
                    false,
                    window,
                    cx,
                )),
                Some(if new.busy {
                    "Trete bei…"
                } else {
                    "Beitreten"
                }),
            ),
        };
        let submit = action.map(|label| {
            pill("new-chat-submit", label, Look::Primary, DIALOG_BUTTON, cx)
                .disabled(new.busy)
                .on_click(cx.listener(|this, _, _, cx| this.submit_new_chat(cx)))
        });
        let cancel = pill(
            "new-chat-cancel",
            "Abbrechen",
            Look::Quiet,
            DIALOG_BUTTON,
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx)));
        Some(
            dialog_card("Neuer Chat", text, cx)
                .child(div().flex().gap_0p5().children(tabs))
                .child(body)
                .children(new.error.clone().map(|error| error_line(error, cx)))
                .child(dialog_actions(submit.into_iter().chain([cancel]))),
        )
    }

    fn people_search(&self, new: &NewChat, window: &Window, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let focused = new.query.read(cx).focus_handle(cx).is_focused(window);
        let typed = new.query.read(cx).value().trim().to_owned();
        let mut hits: Vec<UserHit> = match &new.found {
            Some(Ok(users)) => users.clone(),
            _ => Vec::new(),
        };
        // Das Verzeichnis kennt nicht jede Person; eine ganze ID geht immer.
        if is_user_id(&typed) && !hits.iter().any(|hit| hit.user_id == typed) {
            hits.insert(
                0,
                UserHit {
                    name: typed.clone(),
                    user_id: typed.clone(),
                    avatar_url: None,
                },
            );
        }
        let hint: Option<String> = match &new.found {
            _ if new.busy => Some("Chat wird geöffnet…".into()),
            Some(Err(error)) => Some(format!("Suche fehlgeschlagen: {error}")),
            _ if !hits.is_empty() => None,
            Some(Ok(_)) => Some("Niemand gefunden. Gib die ganze Matrix-ID ein.".into()),
            None if typed.chars().count() >= SEARCH_FROM => Some("Sucht…".into()),
            None => None,
        };
        let rows = hits.into_iter().map(|hit| {
            let user_id = hit.user_id.clone();
            div()
                .id(SharedString::from(format!("user-{}", hit.user_id)))
                .flex_none()
                .h(px(52.))
                .px_2()
                .flex()
                .items_center()
                .gap_3()
                .rounded(RADIUS)
                .cursor_pointer()
                .hover(|row| row.bg(c.hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_direct(user_id.clone(), cx);
                }))
                .child(self.face(
                    hit.avatar_url.as_deref(),
                    &hit.user_id,
                    &hit.name,
                    px(36.),
                    Shape::Person,
                    cx,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(hit.name),
                        )
                        .child(
                            div()
                                .truncate()
                                .type_scale(TEXT_SMALL)
                                .text_color(c.muted)
                                .child(hit.user_id),
                        ),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(search_field(&new.query, focused, &c))
            .child(
                div()
                    .id("user-hits")
                    .max_h(px(264.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .children(hint.map(|hint| {
                div()
                    .px_2()
                    .type_scale(TEXT_SMALL)
                    .text_color(c.muted)
                    .child(hint)
            }))
    }

    fn create_form(&self, new: &NewChat, window: &Window, cx: &mut Context<Self>) -> Div {
        let field = |label, state, window: &Window, cx: &App| {
            form_field(label, state, false, new.busy, false, window, cx)
        };
        let public = switch_row(
            "new-room-public",
            "Öffentlich",
            "Wer Adresse oder ID kennt, darf beitreten",
            new.public,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(new) = &mut this.new_chat {
                new.public = !new.public;
            }
            cx.notify();
        }));
        let encrypted = (!new.public).then(|| {
            switch_row(
                "new-room-encrypted",
                "Verschlüsselt",
                "Lässt sich später nicht ausschalten",
                new.encrypted,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(new) = &mut this.new_chat {
                    new.encrypted = !new.encrypted;
                }
                cx.notify();
            }))
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(field("Name", &new.name, window, cx))
            .child(field("Thema (optional)", &new.topic, window, cx))
            .child(public)
            .children(encrypted)
            .when(new.public, |form| {
                form.child(field("Adresse (optional)", &new.alias, window, cx))
            })
    }
}

fn error_line(error: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id("new-chat-error")
        .max_h(px(100.))
        .overflow_y_scroll()
        .type_scale(TEXT_SMALL)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors(cx).danger)
        .child(error)
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::is_user_id;

    #[test]
    fn only_complete_ids_can_be_written_directly() {
        assert!(is_user_id("@anna:example.org"));
        for input in ["anna", "@anna", "@:example.org", "@an na:example.org"] {
            assert!(!is_user_id(input), "{input}");
        }
    }
}

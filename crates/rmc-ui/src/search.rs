//! Suche in Nachrichten.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, SearchHit};

use crate::{
    app::AppView,
    format,
    theme::{HEADER_HEIGHT, TEXT_CAPTION, TEXT_LABEL, TEXT_SMALL},
    timeline::CONTENT_WIDTH,
    widgets::{Shape, avatar, icon_button, placeholder},
};

pub(crate) struct MessageSearch {
    /// Leer, solange noch nichts gesucht wurde.
    query: String,
    /// `None` durchsucht alle Räume.
    room_id: Option<String>,
    /// `None`, solange gesucht wird.
    hits: Option<Vec<SearchHit>>,
    incomplete: bool,
}

impl AppView {
    /// Übernimmt den Suchbegriff aus dem Feld und leert es, damit die
    /// Raumliste nicht weiter danach gefiltert wird.
    pub(crate) fn submit_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().trim().to_owned();
        if !query.is_empty() {
            self.search
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.message_query.update(cx, |input, cx| {
                input.set_value(query.clone(), window, cx);
                input.focus(window, cx);
            });
            self.search_messages(query, None, cx);
        }
    }

    /// Öffnet die leere Suche für den offenen Raum.
    pub(crate) fn open_room_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.message_search = Some(MessageSearch {
            query: String::new(),
            room_id: self.open.active().map(str::to_owned),
            hits: None,
            incomplete: false,
        });
        self.message_query.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Sucht den Text aus dem Suchfeld im zuletzt gewählten Bereich.
    pub(crate) fn repeat_search(&mut self, cx: &mut Context<Self>) {
        if let Some(search) = &self.message_search {
            let room_id = search.room_id.clone();
            self.search_scope(room_id, cx);
        }
    }

    /// Wechselt den Bereich und sucht erneut, falls schon etwas eingegeben ist.
    fn search_scope(&mut self, room_id: Option<String>, cx: &mut Context<Self>) {
        let query = self.message_query.read(cx).value().trim().to_owned();
        if query.is_empty() {
            if let Some(search) = &mut self.message_search {
                search.room_id = room_id;
                cx.notify();
            }
        } else {
            self.search_messages(query, room_id, cx);
        }
    }

    fn search_messages(&mut self, query: String, room_id: Option<String>, cx: &mut Context<Self>) {
        if query.is_empty() {
            return;
        }
        (self.send)(Command::Search {
            query: query.clone(),
            room_id: room_id.clone(),
        });
        self.message_search = Some(MessageSearch {
            query,
            room_id,
            hits: None,
            incomplete: false,
        });
        cx.notify();
    }

    pub(crate) fn show_search_results(
        &mut self,
        query: &str,
        mut results: Vec<SearchHit>,
        incomplete: bool,
    ) {
        // Antworten auf eine ältere Suche verwerfen.
        let Some(search) = self.message_search.as_mut().filter(|s| s.query == query) else {
            return;
        };
        if let Some(room_id) = &search.room_id {
            results.retain(|hit| hit.room_id == *room_id);
        }
        search.hits = Some(results);
        search.incomplete = incomplete;
    }

    fn room_name(&self, room_id: &str) -> String {
        self.rooms
            .iter()
            .find(|room| room.id == room_id)
            .map_or_else(|| room_id.to_owned(), |room| room.name.clone())
    }

    /// Umschalter zwischen dem offenen Raum und allen Räumen.
    fn scope_switch(&self, search: &MessageSearch, cx: &mut Context<Self>) -> Option<Div> {
        let room_id = search
            .room_id
            .clone()
            .or_else(|| self.open.active().map(str::to_owned))?;
        let in_room = search.room_id.is_some();
        let name = self.room_name(&room_id);
        Some(
            div()
                .flex()
                .gap_1()
                .child(
                    Button::new("scope-room")
                        .ghost()
                        .small()
                        .max_w(px(260.))
                        .label(format!("Nur in {name}"))
                        .selected(in_room)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.search_scope(Some(room_id.clone()), cx);
                        })),
                )
                .child(
                    Button::new("scope-all")
                        .ghost()
                        .small()
                        .label("Alle Räume")
                        .selected(!in_room)
                        .on_click(cx.listener(|this, _, _, cx| this.search_scope(None, cx))),
                ),
        )
    }

    pub(crate) fn render_search(&self, search: &MessageSearch, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let header = div()
            .flex_none()
            .h(HEADER_HEIGHT)
            .px_4()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.message_query).cleanable(true).prefix(
                        Icon::new(IconName::Search)
                            .with_size(px(16.))
                            .text_color(muted),
                    ),
                ),
            )
            .child(
                icon_button("close-search", IconName::Close, "Suche schließen (Esc)").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.message_search = None;
                        cx.notify();
                    }),
                ),
            );

        let status = match &search.hits {
            Some(hits) if hits.len() == 1 => "1 Treffer".to_owned(),
            Some(hits) => format!("{} Treffer", hits.len()),
            None if search.query.is_empty() => String::new(),
            None => "Suche läuft…".to_owned(),
        };
        let bar = div()
            .flex_none()
            .px_4()
            .py_2()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .children(self.scope_switch(search, cx))
            .child(
                div()
                    .flex_none()
                    .text_size(TEXT_SMALL)
                    .text_color(muted)
                    .child(status),
            );
        let incomplete = search.incomplete.then(|| {
            div()
                .flex_none()
                .mx_4()
                .mb_2()
                .px_3()
                .py_2()
                .rounded(cx.theme().radius)
                .bg(cx.theme().muted)
                .text_size(TEXT_SMALL)
                .line_height(px(18.))
                .text_color(muted)
                .child(
                    "Verschlüsselte Räume werden nur in den bereits geladenen Nachrichten durchsucht.",
                )
        });

        let results = match &search.hits {
            Some(hits) if hits.is_empty() => centered(placeholder(
                IconName::SearchX,
                "Keine Treffer",
                format!("Zu „{}“ wurde nichts gefunden.", search.query),
                cx,
            )),
            Some(hits) => {
                let rows: Vec<_> = hits
                    .iter()
                    .enumerate()
                    .map(|(index, hit)| self.render_hit(index, hit, &search.query, cx))
                    .collect();
                div()
                    .id("search-results")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_2()
                    .pb_4()
                    .child(div().max_w(CONTENT_WIDTH).flex().flex_col().children(rows))
            }
            None if search.query.is_empty() => centered(placeholder(
                IconName::Search,
                "Wonach suchst du?",
                "Gib einen Begriff ein und drücke Enter.",
                cx,
            )),
            None => centered(div()),
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.message_search = None;
                    cx.notify();
                }
            }))
            .child(header)
            .child(bar)
            .children(incomplete)
            .child(results)
    }

    fn render_hit(
        &self,
        index: usize,
        hit: &SearchHit,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.accent);
        let mark = HighlightStyle {
            background_color: Some(theme.primary.opacity(0.28)),
            ..Default::default()
        };
        let marks: Vec<_> = format::matches(&hit.body, query)
            .into_iter()
            .map(|range| (range, mark))
            .collect();
        let room_id = hit.room_id.clone();
        div()
            .id(("hit", index))
            .flex_none()
            .flex()
            .gap_3()
            .p_3()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(move |row| row.bg(hover))
            // Ohne Nutzer-ID keine Farbe, sie wäre anders als in der Timeline.
            .child(
                avatar(
                    &hit.sender_name,
                    &hit.sender_name,
                    px(36.),
                    Shape::Person,
                    cx,
                )
                .bg(theme.muted)
                .text_color(muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(TEXT_LABEL)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(hit.sender_name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(TEXT_SMALL)
                                    .text_color(muted)
                                    .when(self.shows_room_names(), |room| {
                                        room.child(format!("in {}", self.room_name(&hit.room_id)))
                                    }),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(TEXT_CAPTION)
                                    .text_color(muted)
                                    .child(format!(
                                        "{}, {}",
                                        format::day(hit.timestamp_ms),
                                        format::time(hit.timestamp_ms)
                                    )),
                            ),
                    )
                    // Reiner Text wie in der Timeline.
                    .child(
                        div()
                            .text_size(TEXT_LABEL)
                            .child(StyledText::new(hit.body.clone()).with_highlights(marks)),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_room(room_id.clone(), window, cx);
            }))
    }

    /// Bei der Suche in einem Raum wäre sein Name in jeder Zeile gleich.
    fn shows_room_names(&self) -> bool {
        self.message_search
            .as_ref()
            .is_some_and(|search| search.room_id.is_none())
    }
}

fn centered(content: Div) -> Stateful<Div> {
    div()
        .id("search-empty")
        .flex_1()
        .min_h_0()
        .flex()
        .items_center()
        .justify_center()
        .child(content)
}

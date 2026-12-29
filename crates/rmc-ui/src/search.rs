//! Suche in Nachrichten, im Hauptbereich.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, SearchHit};

use crate::{
    app::AppView,
    format,
    rooms::search_field,
    theme::{
        Colors, Glyph, HEADER_HEIGHT, RADIUS, TEXT_CAPTION, TEXT_SMALL, TypeScale as _, colors,
    },
    widgets::{Shape, avatar, choice, edge_fade, hairline, icon_button},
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
            self.side_open = false;
            self.show_settings = false;
            self.close_room_settings();
            self.close_widgets();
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
        self.show_settings = false;
        self.close_room_settings();
        self.close_widgets();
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

    /// Umschalter zwischen allen Räumen und dem offenen Raum.
    fn scope_switch(&self, search: &MessageSearch, cx: &mut Context<Self>) -> Div {
        let in_room = search.room_id.is_some();
        let room = search
            .room_id
            .clone()
            .or_else(|| self.open.active().map(str::to_owned));
        div()
            .min_w_0()
            .flex()
            .gap_0p5()
            .child(
                choice("scope-all", "Alle Räume", !in_room, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.search_scope(None, cx))),
            )
            .children(room.map(|room_id| {
                let label = format!("Nur in {}", self.room_name(&room_id));
                choice("scope-room", label, in_room, cx)
                    .max_w(px(300.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.search_scope(Some(room_id.clone()), cx);
                    }))
            }))
    }

    /// Erklärung unter den Treffern.
    fn search_hint(&self, search: &MessageSearch) -> Option<String> {
        const LIMITS: &str =
            "In verschlüsselten Räumen findest du nur, was auf diesem Gerät schon geladen ist.";
        match &search.hits {
            None if search.query.is_empty() => {
                Some("Gib ein Wort ein und drücke Enter.".to_owned())
            }
            None => None,
            Some(hits) if hits.is_empty() => Some(format!(
                "Keine Nachricht enthält „{}“. {LIMITS}",
                search.query
            )),
            Some(_) => search.incomplete.then(|| LIMITS.to_owned()),
        }
    }

    pub(crate) fn render_search(
        &self,
        search: &MessageSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let focused = self
            .message_query
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let status = match &search.hits {
            Some(hits) if hits.len() == 1 => "1 Treffer".to_owned(),
            Some(hits) => format!("{} Treffer", hits.len()),
            None if search.query.is_empty() => String::new(),
            None => "Suche läuft…".to_owned(),
        };
        let rows: Vec<_> = search
            .hits
            .iter()
            .flatten()
            .enumerate()
            .map(|(index, hit)| self.render_hit(index, hit, search, &c, cx))
            .collect();
        let note = self.search_hint(search).map(|text| {
            div()
                .mx_3()
                .my_1p5()
                .type_scale(TEXT_SMALL)
                .text_color(c.muted)
                .child(text)
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .h(HEADER_HEIGHT)
                    .pl_5()
                    .pr_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        search_field(&self.message_query, focused, &c)
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(
                        icon_button(
                            "close-search",
                            Glyph::Close,
                            px(44.),
                            "Suche schließen (Esc)",
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx))),
                    ),
            )
            .child(hairline(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div().size_full().overflow_y_scrollbar().child(
                            div().w_full().flex().justify_center().child(
                                div()
                                    .w_full()
                                    .max_w(px(720.))
                                    .px_5()
                                    .pt(px(14.))
                                    .pb_6()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_between()
                                            .child(self.scope_switch(search, cx))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .px_3()
                                                    .type_scale(TEXT_SMALL)
                                                    .text_color(c.muted)
                                                    .child(status),
                                            ),
                                    )
                                    .child(div().flex().flex_col().children(rows))
                                    .children(note),
                            ),
                        ),
                    )
                    .child(edge_fade(c.chat, px(14.), true)),
            )
    }

    fn render_hit(
        &self,
        index: usize,
        hit: &SearchHit,
        search: &MessageSearch,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover = c.hover;
        let mark = HighlightStyle {
            background_color: Some(c.quote_out),
            ..Default::default()
        };
        let marks: Vec<_> = format::matches(&hit.body, &search.query)
            .into_iter()
            .map(|range| (range, mark))
            .collect();
        let room_id = hit.room_id.clone();
        div()
            .id(("hit", index))
            .flex_none()
            .p_3()
            .flex()
            .gap_3()
            .rounded(RADIUS)
            .cursor_pointer()
            .hover(move |row| row.bg(hover))
            // Ohne Nutzer-ID keine Farbe, sie wäre anders als in der Unterhaltung.
            .child(
                avatar(
                    &hit.sender_name,
                    &hit.sender_name,
                    px(36.),
                    Shape::Person,
                    cx,
                )
                .bg(c.active)
                .text_color(c.muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_1()
                            .type_scale(TEXT_SMALL)
                            .text_color(c.muted)
                            .child(
                                div()
                                    .flex_none()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c.text)
                                    .child(hit.sender_name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    // In einem Raum wäre sein Name überall gleich.
                                    .when(search.room_id.is_none(), |room| {
                                        room.child(format!("in {}", self.room_name(&hit.room_id)))
                                    }),
                            )
                            .child(div().flex_none().type_scale(TEXT_CAPTION).child(format!(
                                "{}, {}",
                                format::day(hit.timestamp_ms),
                                format::time(hit.timestamp_ms)
                            ))),
                    )
                    // Reiner Text, nie als Markdown oder HTML gedeutet.
                    .child(StyledText::new(hit.body.clone()).with_highlights(marks)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_room(room_id.clone(), window, cx);
            }))
    }
}

//! Suche in Nachrichten.

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, SearchHit};

use crate::{app::AppView, format};

pub(crate) struct MessageSearch {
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
            self.search_messages(query, None, cx);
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

    pub(crate) fn render_search(
        &self,
        search: &MessageSearch,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let muted = cx.theme().muted_foreground;
        let status = match &search.hits {
            None => "Suche läuft…".to_owned(),
            Some(hits) if hits.is_empty() => "Keine Treffer.".to_owned(),
            Some(hits) => format!("{} Treffer", hits.len()),
        };
        // Umschalten zwischen dem offenen Raum und allen Räumen.
        let scope = match (&search.room_id, self.open.active()) {
            (Some(_), _) => Some(("Alle Räume durchsuchen".to_owned(), None)),
            (None, Some(room_id)) => Some((
                format!("Nur in {}", self.room_name(room_id)),
                Some(room_id.to_owned()),
            )),
            (None, None) => None,
        };
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Suche nach „{}“", search.query)),
            )
            .children(scope.map(|(label, room_id)| {
                let query = search.query.clone();
                Button::new("search-scope")
                    .ghost()
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.search_messages(query.clone(), room_id.clone(), cx);
                    }))
            }))
            .child(
                Button::new("close-search")
                    .small()
                    .label("Schließen")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.message_search = None;
                        cx.notify();
                    })),
            );

        let mut list = div()
            .id("search-results")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .child(header)
            .child(div().text_sm().text_color(muted).child(status))
            .when(search.incomplete, |list| {
                list.child(div().text_sm().text_color(muted).child(
                    "Verschlüsselte Räume werden nur in den bereits geladenen Nachrichten durchsucht.",
                ))
            });
        for (index, hit) in search.hits.iter().flatten().enumerate() {
            let room_id = hit.room_id.clone();
            let when = format!(
                "{}, {}",
                format::day(hit.timestamp_ms),
                format::time(hit.timestamp_ms)
            );
            list = list.child(
                div()
                    .id(("hit", index))
                    .flex_none()
                    .p_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().accent))
                    .child(div().text_sm().text_color(muted).child(format!(
                        "{} · {} · {when}",
                        self.room_name(&hit.room_id),
                        hit.sender_name
                    )))
                    // Reiner Text wie in der Timeline.
                    .child(hit.body.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_room(room_id.clone(), window, cx);
                    })),
            );
        }
        list
    }
}

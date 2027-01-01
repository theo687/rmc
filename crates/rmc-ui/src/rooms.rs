//! Raumliste.

use gpui_kit::component::{input::Input, scroll::ScrollableElement as _, tooltip::Tooltip};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{RoomSummary, SyncState};

use crate::{
    app::AppView,
    format,
    theme::{
        Colors, Glyph, PANEL_GAP, RADIUS, RADIUS_LARGE, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL,
        TEXT_TITLE, TypeScale as _, colors,
    },
    widgets::{Shape, choice, corner_dot, edge_fade, glyph, icon_button, panel, unread_badge},
};

/// Alle Zeilen sind gleich hoch, das verlangt `uniform_list`.
const ROW_HEIGHT: Pixels = px(64.);
/// Darunter schrumpft die Raumliste auf die Avatare.
const WIDE_WINDOW: Pixels = px(900.);
pub(crate) const RAIL_WIDTH: Pixels = px(64.);
const LIST_WIDTH: Pixels = px(340.);
const SLIM_WIDTH: Pixels = px(80.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoomFilter {
    All,
    Unread,
    Direct,
}

impl RoomFilter {
    const ALL: [Self; 3] = [Self::All, Self::Unread, Self::Direct];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Alle",
            Self::Unread => "Ungelesen",
            Self::Direct => "Direkt",
        }
    }

    fn matches(self, room: &RoomSummary) -> bool {
        match self {
            Self::All => true,
            // Eine Einladung ist immer etwas Neues.
            Self::Unread => room.unread > 0 || room.is_invite,
            Self::Direct => room.is_direct,
        }
    }
}

impl AppView {
    pub(crate) fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let side = div().flex_none().h_full().py(PANEL_GAP);
        let roomy = window.viewport_size().width >= WIDE_WINDOW;
        if roomy {
            let content = self.sidebar_content(true, false, window, cx);
            return side.w(LIST_WIDTH).child(panel(cx).child(content));
        }
        let content = self.sidebar_content(false, false, window, cx);
        let side = side.w(SLIM_WIDTH).child(panel(cx).child(content));
        if !self.side_open {
            return side;
        }
        // Ausgeklappt liegt die Liste über der Unterhaltung, die ihren Platz behält.
        let content = self.sidebar_content(true, true, window, cx);
        let overlay = div()
            .absolute()
            .top(PANEL_GAP)
            .bottom(PANEL_GAP)
            .left_0()
            .w(LIST_WIDTH)
            .rounded(RADIUS_LARGE)
            .shadow(colors(cx).pop())
            .child(panel(cx).child(content))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.side_open = false;
                cx.notify();
            }));
        side.relative().child(deferred(overlay))
    }

    fn sidebar_content(
        &mut self,
        wide: bool,
        overlay: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let query = self.search.read(cx).value().trim().to_owned();
        // Die schmale Liste zeigt kein Suchfeld, also filtert es dort auch nicht.
        let needle = if wide {
            query.to_lowercase()
        } else {
            String::new()
        };
        let mut visible: Vec<usize> = (0..self.rooms.len())
            .filter(|&i| {
                let room = &self.rooms[i];
                self.filter.matches(room)
                    && self.in_selected_space(room)
                    && room.name.to_lowercase().contains(&needle)
            })
            .collect();
        // Einladungen stehen oben, dann Favoriten, sonst bleibt die Reihenfolge des Kerns.
        visible.sort_by_key(|&i| rank(&self.rooms[i]));

        let loading =
            self.starting || (self.rooms.is_empty() && matches!(self.sync, SyncState::Idle));
        let list = if loading {
            ghost_rows(wide, &c).into_any_element()
        } else if visible.is_empty() {
            div()
                .when(wide, |list| list.child(self.empty_text(&needle, &c)))
                .into_any_element()
        } else {
            uniform_list(
                if wide { "rooms" } else { "rooms-slim" },
                visible.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|row| this.rooms.get(*visible.get(row)?))
                        .map(|room| this.render_room_row(room, wide, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.rooms_scroll)
            .size_full()
            .pt_2()
            .pb_3()
            .into_any_element()
        };

        let head = if wide {
            let focused = self.search.read(cx).focus_handle(cx).is_focused(window);
            self.sidebar_head(overlay, focused, !query.is_empty(), cx)
                .children(self.offline_line(&c))
                .children(self.crypto_hint(cx))
        } else {
            let new_chat = icon_button("new-chat-slim", Glyph::Plus, px(44.), "Neuer Chat", cx)
                .on_click(cx.listener(|this, _, window, cx| this.open_new_chat(window, cx)));
            let open = div().flex().justify_center().child(
                icon_button(
                    "open-rooms",
                    Glyph::List,
                    px(44.),
                    "Raumliste und Suche öffnen",
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.side_open = true;
                    this.focus_view(window, cx);
                })),
            );
            div()
                .pt(px(10.))
                .pb(px(6.))
                .flex()
                .flex_col()
                .gap_1()
                .child(open)
                .child(div().flex().justify_center().child(new_chat))
        };
        div()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(head.flex_none())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(list)
                    .child(edge_fade(c.chat, px(10.), true))
                    .when(wide, |list| list.vertical_scrollbar(&self.rooms_scroll)),
            )
    }

    /// Titel, Suchfeld und Filter.
    fn sidebar_head(
        &self,
        overlay: bool,
        focused: bool,
        searching: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let title = self
            .space
            .as_ref()
            .and_then(|id| self.spaces.iter().find(|space| space.id == *id))
            .map_or_else(|| "Alle Räume".to_owned(), |space| space.name.clone());
        let close = overlay.then(|| {
            div().flex_none().my(px(-8.)).mr(px(-8.)).child(
                icon_button(
                    "close-rooms",
                    Glyph::Back,
                    px(44.),
                    "Raumliste schließen",
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.side_open = false;
                    cx.notify();
                })),
            )
        });
        let filters = RoomFilter::ALL.map(|filter| {
            choice(filter.label(), filter.label(), self.filter == filter, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.filter = filter;
                    cx.notify();
                },
            ))
        });
        div().child(
            div()
                .px_4()
                .pt(px(18.))
                .pb_2()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(
                    div()
                        .min_h(px(28.))
                        .pl_1()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .type_scale(TEXT_TITLE)
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .child(
                            div().flex_none().my(px(-8.)).child(
                                icon_button("new-chat", Glyph::Plus, px(44.), "Neuer Chat", cx)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_chat(window, cx);
                                    })),
                            ),
                        )
                        .children(close),
                )
                .child(
                    search_field(&self.search, focused, &c).when(searching, |field| {
                        field.child(
                            div()
                                .flex_none()
                                .type_scale(TEXT_CAPTION)
                                .text_color(c.muted)
                                .child("Enter: Nachrichten"),
                        )
                    }),
                )
                .child(div().flex().gap_0p5().children(filters)),
        )
    }

    /// Nur sichtbar, wenn die Verbindung nicht steht.
    fn offline_line(&self, c: &Colors) -> Option<Div> {
        let (title, text) = match self.sync {
            SyncState::Running | SyncState::Idle => return None,
            SyncState::Offline => (
                "Offline.",
                "Neue Nachrichten kommen, sobald der Server erreichbar ist.",
            ),
            SyncState::Error => (
                "Synchronisation gestört.",
                "Neue Nachrichten kommen, sobald sie wieder läuft.",
            ),
        };
        let line = format!("{title} {text}");
        let bold = HighlightStyle {
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        Some(
            div()
                .mx_2()
                .my_1()
                .px_3()
                .py(px(10.))
                .rounded(RADIUS)
                .bg(c.danger_soft)
                .text_color(c.danger)
                .type_scale(TEXT_SMALL)
                .child(StyledText::new(line).with_highlights([(0..title.len(), bold)])),
        )
    }

    fn empty_text(&self, needle: &str, c: &Colors) -> Div {
        let text = if !needle.is_empty() {
            "Kein Raum heißt so. Mit Enter durchsuchst du die Nachrichten."
        } else {
            match (self.filter, self.space.is_some()) {
                (RoomFilter::Unread, _) => "Alles gelesen.",
                (RoomFilter::Direct, true) => "Keine Direktnachrichten in diesem Space.",
                (RoomFilter::Direct, false) => "Noch keine Direktnachrichten.",
                (RoomFilter::All, true) => "Keine Räume in diesem Space.",
                (RoomFilter::All, false) => "Du bist noch in keinem Raum.",
            }
        };
        div()
            .mx_3()
            .my_5()
            .type_scale(TEXT_SMALL)
            .text_color(c.muted)
            .child(text)
    }

    fn render_room_row(&self, room: &RoomSummary, wide: bool, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let active = !self.show_settings
            && self.message_search.is_none()
            && match &self.invite {
                Some(invite) => *invite == room.id,
                None => self.open.active() == Some(room.id.as_str()),
            };
        let unread = room.unread > 0;
        let news = unread || room.is_invite;
        let id = room.id.clone();
        let face = self
            .face(
                room.avatar_url.as_deref(),
                &room.id,
                &room.name,
                px(44.),
                Shape::of_room(room.is_direct),
                cx,
            )
            .relative()
            .when(!wide && news, |face| face.child(corner_dot(cx)));

        let row = div()
            .id(SharedString::from(room.id.clone()))
            .size_full()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded(RADIUS)
            .cursor_pointer()
            .map(|row| {
                if active {
                    row.bg(c.active)
                } else {
                    row.hover(move |row| row.bg(c.hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_room(id.clone(), window, cx);
            }))
            .child(face);
        let row = if wide {
            row.child(room_text(room, news, &c, cx))
        } else {
            let name = SharedString::from(room.name.clone());
            row.justify_center()
                .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
        };
        div().w_full().h(ROW_HEIGHT).px_2().child(row)
    }
}

/// Platz in der Raumliste, kleinere zuerst.
fn rank(room: &RoomSummary) -> u8 {
    match (room.is_invite, room.is_favourite) {
        (true, _) => 0,
        (false, true) => 1,
        (false, false) => 2,
    }
}

/// Letzte Nachricht mit Absender. In Direktnachrichten ist der Name überflüssig.
fn preview_line(room: &RoomSummary) -> String {
    let Some(text) = room.last_message.as_deref().map(format::first_line) else {
        return String::new();
    };
    match &room.last_sender {
        _ if room.last_is_own => format!("Du: {text}"),
        Some(sender) if !room.is_direct => format!("{sender}: {text}"),
        _ => text,
    }
}

/// Name, Zeit, Vorschau und Zähler einer Raumzeile.
fn room_text(room: &RoomSummary, news: bool, c: &Colors, cx: &App) -> Div {
    let unread = room.unread > 0;
    let preview = if room.is_invite {
        "Du bist eingeladen".to_owned()
    } else {
        preview_line(room)
    };
    let when = room.last_activity_ms.map(format::recent);
    let mention = (unread && room.mentions > 0).then(|| {
        div()
            .id("mention")
            .aria_label("Du wurdest erwähnt")
            .flex_none()
            .text_size(TEXT_BODY.0)
            .line_height(px(18.))
            .font_weight(FontWeight::BOLD)
            .text_color(c.signal)
            .child("@")
    });
    let invite = room.is_invite.then(|| {
        div()
            .flex_none()
            .size(px(10.))
            .mr(px(5.))
            .rounded_full()
            .bg(c.signal)
    });
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(if news {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .child(room.name.clone()),
                )
                .children(room.is_favourite.then(|| {
                    div()
                        .id("favourite")
                        .aria_label("Favorit")
                        .flex_none()
                        .self_center()
                        .child(glyph(Glyph::Star, px(13.)).text_color(c.muted))
                }))
                .children(when.map(|when| {
                    div()
                        .flex_none()
                        .type_scale(TEXT_CAPTION)
                        .map(|time| {
                            if unread {
                                time.text_color(c.signal).font_weight(FontWeight::SEMIBOLD)
                            } else {
                                time.text_color(c.muted)
                            }
                        })
                        .child(when)
                })),
        )
        .child(
            div()
                .min_h(px(20.))
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(TEXT_SMALL.0)
                        .line_height(px(20.))
                        .text_color(c.muted)
                        .child(preview),
                )
                .children(mention)
                .children(unread_badge(room.unread, cx))
                .children(invite),
        )
}

/// Suchfeld in Pillenform; weitere Kinder stehen rechts vom Text.
pub(crate) fn search_field(
    input: &Entity<gpui_kit::component::input::InputState>,
    focused: bool,
    c: &Colors,
) -> Div {
    div()
        .h(px(40.))
        .px(px(14.))
        .flex()
        .items_center()
        .gap_2()
        .rounded(px(20.))
        .bg(c.incoming)
        .when(focused, |field| field.shadow(c.focus_ring()))
        .child(glyph(Glyph::SearchField, px(16.)).text_color(c.muted))
        .child(
            div().flex_1().min_w_0().child(
                Input::new(input)
                    .appearance(false)
                    .cleanable(true)
                    .p_0()
                    .text_size(TEXT_BODY.0),
            ),
        )
}

/// Platzhalter, solange die Raumliste noch lädt. Bewusst ohne Animation.
fn ghost_rows(wide: bool, c: &Colors) -> Div {
    const WIDTHS: [(f32, f32); 7] = [
        (0.46, 0.82),
        (0.58, 0.70),
        (0.38, 0.88),
        (0.52, 0.64),
        (0.30, 0.76),
        (0.48, 0.84),
        (0.60, 0.58),
    ];
    let bar = |width: f32| {
        div()
            .w(relative(width))
            .h(px(10.))
            .rounded(px(5.))
            .bg(c.active)
    };
    div()
        .size_full()
        .overflow_hidden()
        .pt_2()
        .children(WIDTHS.map(|(first, second)| {
            div()
                .h(ROW_HEIGHT)
                .px_4()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_none()
                        .size(px(44.))
                        .rounded(px(13.))
                        .bg(c.active),
                )
                .when(wide, |row| {
                    row.child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(9.))
                            .child(bar(first))
                            .child(bar(second)),
                    )
                })
        }))
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{RoomFilter, RoomSummary, rank};

    #[test]
    fn filters_separate_direct_and_unread_rooms() {
        let direct = RoomSummary {
            id: "!r".into(),
            name: "Anna".into(),
            avatar_url: None,
            unread: 0,
            mentions: 0,
            last_message: None,
            last_sender: None,
            last_is_own: false,
            last_activity_ms: None,
            is_direct: true,
            is_encrypted: true,
            is_invite: false,
            is_favourite: false,
        };
        let accepted = RoomFilter::ALL.map(|filter| filter.matches(&direct));
        assert_eq!(accepted, [true, false, true]);
        let invite = RoomSummary {
            is_invite: true,
            is_direct: false,
            ..direct
        };
        let accepted = RoomFilter::ALL.map(|filter| filter.matches(&invite));
        assert_eq!(accepted, [true, true, false]);

        let favourite = RoomSummary {
            is_favourite: true,
            is_invite: false,
            ..invite.clone()
        };
        let plain = RoomSummary {
            is_favourite: false,
            ..favourite.clone()
        };
        assert!(rank(&invite) < rank(&favourite) && rank(&favourite) < rank(&plain));
    }
}

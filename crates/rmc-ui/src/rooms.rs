//! Raumliste.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, button::Button, input::Input};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{RoomSummary, SyncState};

use crate::{
    app::AppView,
    format,
    theme::{HEADER_HEIGHT, TEXT_CAPTION, TEXT_LABEL, TEXT_SMALL, TEXT_TITLE},
    widgets::{Shape, avatar, group_label, unread_badge},
};

/// Alle Zeilen sind gleich hoch, das verlangt `uniform_list`.
const ROW_HEIGHT: Pixels = px(60.);
/// Ab dieser Fensterbreite bekommt die Raumliste mehr Platz.
const WIDE_WINDOW: Pixels = px(960.);
/// Darunter schrumpft der Verifizierungshinweis zugunsten der Liste.
const TALL_WINDOW: Pixels = px(620.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoomFilter {
    All,
    Unread,
    Direct,
    Rooms,
}

impl RoomFilter {
    const ALL: [Self; 4] = [Self::All, Self::Unread, Self::Direct, Self::Rooms];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Alle",
            Self::Unread => "Ungelesen",
            Self::Direct => "Direkt",
            Self::Rooms => "Räume",
        }
    }

    fn matches(self, room: &RoomSummary) -> bool {
        match self {
            Self::All => true,
            Self::Unread => room.unread > 0,
            Self::Direct => room.is_direct,
            Self::Rooms => !room.is_direct,
        }
    }
}

impl AppView {
    pub(crate) fn render_sidebar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.search.read(cx).value().trim().to_owned();
        let needle = query.to_lowercase();
        let named = |room: &RoomSummary| room.name.to_lowercase().contains(&needle);
        let visible: Vec<usize> = (0..self.rooms.len())
            .filter(|&i| {
                let room = &self.rooms[i];
                !room.is_invite
                    && self.filter.matches(room)
                    && self.in_selected_space(room)
                    && named(room)
            })
            .collect();
        // Einladungen stehen immer oben, unabhängig von Space und Filter.
        let invites: Vec<_> = self
            .rooms
            .iter()
            .filter(|room| room.is_invite && named(room))
            .map(|room| self.render_room_row(room, cx))
            .collect();
        let title = self
            .space
            .as_ref()
            .and_then(|id| self.spaces.iter().find(|space| space.id == *id))
            .map_or_else(|| "Alle Räume".to_owned(), |space| space.name.clone());
        let width = if window.viewport_size().width >= WIDE_WINDOW {
            px(312.)
        } else {
            px(264.)
        };

        let list = if visible.is_empty() {
            self.empty_room_list(&needle, cx).into_any_element()
        } else {
            uniform_list(
                "rooms",
                visible.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|row| this.rooms.get(*visible.get(row)?))
                        .map(|room| this.render_room_row(room, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .into_any_element()
        };

        div()
            .flex_none()
            .w(width)
            .h_full()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(
                div()
                    .flex_none()
                    .h(HEADER_HEIGHT)
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_TITLE)
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .children(self.sync_status(cx)),
            )
            .child(
                div().flex_none().px_3().child(
                    Input::new(&self.search)
                        .cleanable(true)
                        .prefix(
                            Icon::new(IconName::Search)
                                .with_size(px(16.))
                                .text_color(cx.theme().muted_foreground),
                        )
                        .bg(cx.theme().background),
                ),
            )
            .child(self.filter_chips(cx))
            .when(!query.is_empty(), |sidebar| {
                sidebar.child(self.search_messages_row(query, cx))
            })
            .when(!invites.is_empty(), |sidebar| {
                sidebar
                    .child(group_label("Einladungen", cx).px_4().pt_1().pb_1())
                    .child(
                        div()
                            .id("invites")
                            .flex_none()
                            .max_h(ROW_HEIGHT * 3.)
                            .overflow_y_scroll()
                            .children(invites),
                    )
                    .child(group_label("Unterhaltungen", cx).px_4().pt_3().pb_1())
            })
            .child(list)
            .children(self.crypto_card(window.viewport_size().height < TALL_WINDOW, cx))
    }

    /// Nur sichtbar, wenn die Verbindung nicht steht.
    fn sync_status(&self, cx: &App) -> Option<Div> {
        let (text, color) = match self.sync {
            SyncState::Running => return None,
            SyncState::Idle => ("Verbinde…", cx.theme().muted_foreground),
            SyncState::Offline => ("Offline", cx.theme().warning),
            SyncState::Error => ("Gestört", cx.theme().danger),
        };
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap_1p5()
                .text_size(TEXT_CAPTION)
                .text_color(color)
                .child(div().size_1p5().rounded_full().bg(color))
                .child(text),
        )
    }

    fn filter_chips(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .flex()
            .gap_1()
            .px_3()
            .pt_3()
            .pb_2()
            .children(RoomFilter::ALL.map(|filter| {
                let selected = self.filter == filter;
                let theme = cx.theme();
                let (hover, ink) = (theme.accent, theme.foreground);
                div()
                    .id(filter.label())
                    .h(px(26.))
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .text_size(TEXT_CAPTION)
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .map(|chip| {
                        if selected {
                            chip.bg(theme.primary.opacity(0.16))
                                .text_color(theme.primary)
                        } else {
                            chip.text_color(theme.muted_foreground)
                                .hover(move |chip| chip.bg(hover).text_color(ink))
                        }
                    })
                    .child(filter.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter = filter;
                        cx.notify();
                    }))
            }))
    }

    /// Bietet an, den Suchbegriff auch in Nachrichten zu suchen.
    fn search_messages_row(&self, query: String, cx: &mut Context<Self>) -> Div {
        div().flex_none().px_3().pb_2().child(
            Button::new("search-messages")
                .w_full()
                .icon(IconName::MessageSquareText)
                .label(format!("„{query}“ in Nachrichten suchen"))
                .on_click(cx.listener(|this, _, window, cx| this.submit_search(window, cx))),
        )
    }

    fn empty_room_list(&self, needle: &str, cx: &App) -> Div {
        let text = if !needle.is_empty() {
            "Kein Raum mit diesem Namen."
        } else {
            match self.filter {
                RoomFilter::Unread => "Du hast alles gelesen.",
                RoomFilter::Direct => "Hier gibt es keine Direktnachrichten.",
                RoomFilter::All | RoomFilter::Rooms => "Hier gibt es keine Räume.",
            }
        };
        div()
            .flex_1()
            .min_h_0()
            .px_4()
            .pt_6()
            .text_center()
            .text_size(TEXT_SMALL)
            .text_color(cx.theme().muted_foreground)
            .child(text)
    }

    fn render_room_row(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Div {
        let active = match &self.invite {
            Some(invite) => *invite == room.id,
            None => self.open.active() == Some(room.id.as_str()),
        };
        let preview = if room.is_invite {
            "Du wurdest eingeladen".to_owned()
        } else {
            room.last_message
                .as_deref()
                .map(format::first_line)
                .unwrap_or_default()
        };
        let when = room.last_activity_ms.map(format::recent);
        let id = room.id.clone();
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.accent);
        let unread = room.unread > 0;

        // Der Abstand gehört zur Zeile, damit die Klickflächen aneinandergrenzen.
        div().w_full().h(ROW_HEIGHT).px_2().py(px(1.)).child(
            div()
                .id(SharedString::from(room.id.clone()))
                .size_full()
                .flex()
                .items_center()
                .gap_3()
                .px_2()
                .rounded(theme.radius)
                .cursor_pointer()
                .map(|row| {
                    if active {
                        row.bg(theme.primary.opacity(0.14))
                    } else {
                        row.hover(move |row| row.bg(hover))
                    }
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.open_room(id.clone(), window, cx)),
                )
                .child(avatar(
                    &room.id,
                    &room.name,
                    px(40.),
                    Shape::of_room(room.is_direct),
                    cx,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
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
                                        .text_size(TEXT_LABEL)
                                        .line_height(px(20.))
                                        .font_weight(if unread {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .child(room.name.clone()),
                                )
                                .children(when.map(|when| {
                                    div()
                                        .flex_none()
                                        .text_size(px(11.))
                                        .text_color(if room.mentions > 0 {
                                            theme.primary
                                        } else {
                                            muted
                                        })
                                        .child(when)
                                })),
                        )
                        // Ohne Vorschau steht der Name mittig.
                        .when(unread || !preview.is_empty(), |text| {
                            text.child(
                                div()
                                    .h(px(20.))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(TEXT_SMALL)
                                            .line_height(px(20.))
                                            .text_color(if room.is_invite {
                                                theme.primary
                                            } else {
                                                muted
                                            })
                                            .child(preview),
                                    )
                                    .children(unread_badge(room.unread, room.mentions, cx)),
                            )
                        }),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{RoomFilter, RoomSummary};

    #[test]
    fn filters_separate_direct_and_unread_rooms() {
        let direct = RoomSummary {
            id: "!r".into(),
            name: "Anna".into(),
            avatar_url: None,
            unread: 0,
            mentions: 0,
            last_message: None,
            last_activity_ms: None,
            is_direct: true,
            is_encrypted: true,
            is_invite: false,
        };
        let accepted = RoomFilter::ALL.map(|filter| filter.matches(&direct));
        assert_eq!(accepted, [true, false, true, false]);
    }
}

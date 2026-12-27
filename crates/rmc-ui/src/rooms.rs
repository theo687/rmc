//! Raumliste.

use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{RoomSummary, SyncState};

use crate::{app::AppView, format};

pub(crate) fn avatar(id: &str, name: &str, size: Pixels) -> Div {
    div()
        .flex_none()
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(hsla(format::hue(id), 0.45, 0.45, 1.))
        .text_color(white())
        .font_weight(FontWeight::SEMIBOLD)
        .child(format::initial(name))
}

impl AppView {
    pub(crate) fn render_sidebar(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let visible: Vec<usize> = (0..self.rooms.len())
            .filter(|&i| {
                let room = &self.rooms[i];
                room.name.to_lowercase().contains(&query) && self.in_selected_space(room)
            })
            .collect();
        let status = match self.sync {
            SyncState::Running => "Verbunden",
            SyncState::Idle => "Verbinde…",
            SyncState::Offline => "Offline",
            SyncState::Error => "Synchronisation gestört",
        };

        div()
            .flex_none()
            .w(px(288.))
            .h_full()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(div().p_2().child(Input::new(&self.search)))
            .child(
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
                .flex_1(),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(div().flex_1().child(status))
                    .child(
                        Button::new("settings")
                            .ghost()
                            .small()
                            .icon(IconName::Settings)
                            .tooltip("Einstellungen")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_settings = true;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_room_row(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Stateful<Div> {
        let active = match &self.invite {
            Some(invite) => *invite == room.id,
            None => self.open.active() == Some(room.id.as_str()),
        };
        let preview = if room.is_invite {
            "Einladung".to_owned()
        } else {
            room.last_message
                .as_deref()
                .and_then(|text| text.lines().next())
                .unwrap_or_default()
                .to_owned()
        };
        let badge = (room.unread > 0).then(|| {
            let color = if room.mentions > 0 {
                cx.theme().danger
            } else {
                cx.theme().muted_foreground
            };
            div()
                .flex_none()
                .px_1p5()
                .rounded_full()
                .bg(color)
                .text_color(cx.theme().background)
                .text_xs()
                .child(room.unread.to_string())
        });
        let id = room.id.clone();

        div()
            .id(SharedString::from(room.id.clone()))
            .w_full()
            .h(px(56.))
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .cursor_pointer()
            .when(active, |row| row.bg(cx.theme().accent))
            .hover(|row| row.bg(cx.theme().accent))
            .on_click(
                cx.listener(move |this, _, window, cx| this.open_room(id.clone(), window, cx)),
            )
            .child(avatar(&room.id, &room.name, px(36.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .when(room.unread > 0, |name| name.font_weight(FontWeight::BOLD))
                            .child(room.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(preview),
                    ),
            )
            .children(badge)
    }
}

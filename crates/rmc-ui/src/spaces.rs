//! Spaces-Leiste und Einladungen.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    tooltip::Tooltip,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, RoomSummary, Space};

use crate::{
    app::AppView,
    format,
    theme::{TEXT_DISPLAY, TEXT_LABEL},
    widgets::{Shape, avatar, dialog_actions, dialog_card, dialog_heading, icon_button},
};

impl AppView {
    /// Ob der Raum zum gewählten Space gehört. Einladungen bleiben immer sichtbar.
    pub(crate) fn in_selected_space(&self, room: &RoomSummary) -> bool {
        let selected = self
            .space
            .as_ref()
            .and_then(|id| self.spaces.iter().find(|space| space.id == *id));
        selected.is_none_or(|space| room.is_invite || space.room_ids.contains(&room.id))
    }

    /// Ob es in einem Space ungelesene Nachrichten und Erwähnungen gibt.
    fn space_unread(&self, space: Option<&Space>) -> (bool, bool) {
        self.rooms
            .iter()
            .filter(|room| {
                !room.is_invite && space.is_none_or(|space| space.room_ids.contains(&room.id))
            })
            .fold((false, false), |(unread, mentions), room| {
                (unread || room.unread > 0, mentions || room.mentions > 0)
            })
    }

    fn rail_entry(&self, space: Option<&Space>, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = space.map(|space| space.id.clone());
        let selected = self.space == id;
        let name = space.map_or("Alle Räume", |space| space.name.as_str());
        let size = match space {
            Some(space) if space.level > 0 => px(32.),
            _ => px(40.),
        };
        let theme = cx.theme();
        let face = match space {
            Some(space) => avatar(&space.id, name, size, Shape::Room, cx),
            None => div()
                .size(size)
                .flex()
                .items_center()
                .justify_center()
                .rounded(size * 0.28)
                .map(|face| {
                    if selected {
                        face.bg(theme.primary).text_color(theme.primary_foreground)
                    } else {
                        face.bg(theme.accent).text_color(theme.foreground)
                    }
                })
                .child(Icon::new(IconName::MessagesSquare).with_size(px(20.))),
        };
        let (unread, mentions) = self.space_unread(space);
        let tooltip = SharedString::from(name.to_owned());
        let hover = theme.muted_foreground;
        div()
            .id(SharedString::from(format!(
                "space-{}",
                id.as_deref().unwrap_or("all")
            )))
            .group("space")
            .relative()
            .flex_none()
            .w_full()
            .flex()
            .justify_center()
            .cursor_pointer()
            // Balken am Rand markiert die Auswahl.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(8.))
                    .bottom(px(8.))
                    .w(px(3.))
                    .rounded_r(px(3.))
                    .map(|bar| {
                        if selected {
                            bar.bg(theme.primary)
                        } else {
                            bar.group_hover("space", move |bar| bar.bg(hover))
                        }
                    }),
            )
            .child(face)
            .when(unread && !selected, |entry| {
                entry.child(
                    div()
                        .absolute()
                        .top(px(-3.))
                        .right(px(9.))
                        .size(px(12.))
                        .rounded_full()
                        .border_2()
                        .border_color(theme.title_bar)
                        .bg(if mentions {
                            theme.primary
                        } else {
                            theme.muted_foreground
                        }),
                )
            })
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.space = id.clone();
                cx.notify();
            }))
    }

    /// Schmale Leiste ganz links: Spaces, darunter Einstellungen und Konto.
    pub(crate) fn render_space_rail(&self, user_id: &str, cx: &mut Context<Self>) -> Div {
        let mut spaces = div()
            .id("spaces")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .py(px(10.))
            .child(self.rail_entry(None, cx));
        if !self.spaces.is_empty() {
            spaces = spaces.child(div().flex_none().w_6().h(px(1.)).bg(cx.theme().border));
        }
        for space in &self.spaces {
            spaces = spaces.child(self.rail_entry(Some(space), cx));
        }
        let account = SharedString::from(user_id.to_owned());
        let open_settings = cx.listener(|this, _: &ClickEvent, window, cx| {
            this.show_settings = true;
            this.focus_dialog(window, cx);
        });
        div()
            .flex_none()
            .w(px(64.))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(cx.theme().title_bar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(spaces)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .py_3()
                    .child(
                        icon_button("settings", IconName::Settings, "Einstellungen")
                            .on_click(open_settings),
                    )
                    .child(
                        avatar(
                            user_id,
                            format::local_part(user_id),
                            px(32.),
                            Shape::Person,
                            cx,
                        )
                        .id("account")
                        .tooltip(move |window, cx| Tooltip::new(account.clone()).build(window, cx)),
                    ),
            )
    }

    pub(crate) fn accept_invite(&mut self, room_id: String, cx: &mut Context<Self>) {
        // `invite` bleibt gesetzt, damit der Raum nach dem Beitritt geöffnet wird.
        (self.send)(Command::AcceptInvite { room_id });
        cx.notify();
    }

    /// Öffnet die ausgewählte Einladung, sobald daraus ein Raum geworden ist.
    pub(crate) fn follow_accepted_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let joined = self.invite.as_ref().filter(|id| {
            self.rooms
                .iter()
                .any(|room| room.id == **id && !room.is_invite)
        });
        if let Some(room_id) = joined.cloned() {
            self.open_room(room_id, window, cx);
        }
    }

    /// Verlässt einen Raum oder lehnt eine Einladung ab.
    pub(crate) fn leave_room(
        &mut self,
        room_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_active = self.open.active() == Some(room_id.as_str());
        self.open.close(&room_id);
        // Der zuvor genutzte Raum rückt nach; Eingaben und Liste passen dazu.
        if was_active {
            self.cancel_edit(window, cx);
            self.reply_to = None;
            self.picking = None;
            let count = self.open.active_timeline().map_or(0, |t| t.items.len());
            self.scroller
                .update(cx, |scroller, cx| scroller.reset(count, cx));
        }
        self.invite = None;
        self.confirm_leave = false;
        (self.send)(Command::LeaveRoom { room_id });
        cx.notify();
    }

    /// Rückfrage vor dem Verlassen des offenen Raums.
    pub(crate) fn leave_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.confirm_leave {
            return None;
        }
        let room = self
            .open
            .active()
            .and_then(|id| self.rooms.iter().find(|room| room.id == id))?;
        let room_id = room.id.clone();
        Some(
            dialog_card(px(420.), cx)
                .p_6()
                .gap_4()
                .child(dialog_heading(
                    IconName::LogOut,
                    format!("„{}“ verlassen?", room.name),
                    "Du bekommst dann keine neuen Nachrichten mehr aus diesem Raum. In einen \
                     privaten Raum kommst du nur mit einer neuen Einladung zurück.",
                    cx,
                ))
                .child(
                    dialog_actions()
                        .child(Button::new("leave-cancel").label("Abbrechen").on_click(
                            cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx)),
                        ))
                        .child(
                            Button::new("leave-confirm")
                                .danger()
                                .label("Verlassen")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.leave_room(room_id.clone(), window, cx);
                                })),
                        ),
                ),
        )
    }

    /// Ansicht für eine noch nicht angenommene Einladung.
    pub(crate) fn render_invite(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Div {
        let (accept, decline) = (room.id.clone(), room.id.clone());
        let theme = cx.theme();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .w(px(400.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .p_8()
                    .rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .child(avatar(
                        &room.id,
                        &room.name,
                        px(72.),
                        Shape::of_room(room.is_direct),
                        cx,
                    ))
                    .child(
                        div()
                            .mt_5()
                            .text_size(TEXT_DISPLAY)
                            .line_height(px(30.))
                            .font_weight(FontWeight::BOLD)
                            .text_center()
                            .child(room.name.clone()),
                    )
                    .child(
                        div()
                            .mt_1()
                            .text_size(TEXT_LABEL)
                            .text_center()
                            .text_color(theme.muted_foreground)
                            .child(if room.is_direct {
                                "Du wurdest zu einer Direktnachricht eingeladen."
                            } else {
                                "Du wurdest in diesen Raum eingeladen."
                            }),
                    )
                    .child(
                        div()
                            .mt_6()
                            .w_full()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("decline-invite")
                                    .large()
                                    .flex_1()
                                    .label("Ablehnen")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.leave_room(decline.clone(), window, cx);
                                    })),
                            )
                            .child(
                                Button::new("accept-invite")
                                    .primary()
                                    .large()
                                    .flex_1()
                                    .label("Annehmen")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.accept_invite(accept.clone(), cx);
                                    })),
                            ),
                    ),
            )
    }
}

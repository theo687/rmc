//! Spaces-Leiste und Einladungen.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, RoomSummary, Space};

use crate::{
    app::AppView,
    rooms::RAIL_WIDTH,
    theme::{Glyph, RADIUS, TEXT_TITLE, TypeScale as _, colors},
    widgets::{
        DIALOG_BUTTON, Look, Shape, corner_dot, dialog_actions, dialog_card, glyph, icon_button,
        pill,
    },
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

    /// Ob es in einem Space etwas Ungelesenes gibt.
    fn space_has_news(&self, space: Option<&Space>) -> bool {
        self.rooms.iter().any(|room| {
            room.unread > 0
                && !room.is_invite
                && space.is_none_or(|space| space.room_ids.contains(&room.id))
        })
    }

    fn rail_entry(&self, space: Option<&Space>, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = colors(cx);
        let id = space.map(|space| space.id.clone());
        let selected = self.space == id;
        let name = space.map_or("Alle Räume", |space| space.name.as_str());
        let size = match space {
            Some(space) if space.level > 0 => px(32.),
            _ => px(40.),
        };
        let face = match space {
            Some(space) => self.face(
                space.avatar_url.as_deref(),
                &space.id,
                name,
                size,
                Shape::Room,
                cx,
            ),
            None => div()
                .size(size)
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS)
                .bg(c.panel)
                .child(glyph(Glyph::Chat, px(20.))),
        };
        let tooltip = SharedString::from(name.to_owned());
        div()
            .id(SharedString::from(format!(
                "space-{}",
                id.as_deref().unwrap_or("all")
            )))
            .relative()
            .flex_none()
            .w_full()
            .flex()
            .justify_center()
            .cursor_pointer()
            // Balken am Rand markiert die Auswahl.
            .when(selected, |entry| {
                entry.child(
                    div()
                        .absolute()
                        .left_0()
                        .top((size - px(22.)) * 0.5)
                        .h(px(22.))
                        .w(px(4.))
                        .rounded_r(px(4.))
                        .bg(c.text),
                )
            })
            .child(
                face.relative()
                    .when(!selected && self.space_has_news(space), |face| {
                        face.child(corner_dot(cx))
                    }),
            )
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.space = id.clone();
                cx.notify();
            }))
    }

    /// Schmale Leiste ganz links: Spaces, darunter die Einstellungen.
    pub(crate) fn render_space_rail(&self, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let mut spaces = div()
            .id("spaces")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.))
            .py(px(14.))
            .child(self.rail_entry(None, cx));
        for space in &self.spaces {
            spaces = spaces.child(self.rail_entry(Some(space), cx));
        }
        div()
            .flex_none()
            .w(RAIL_WIDTH)
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .pb(px(10.))
            .child(spaces)
            .when(!self.starting, |rail| {
                rail.child(
                    icon_button("settings", Glyph::Settings, px(44.), "Einstellungen", cx)
                        .when(self.show_settings, |button| {
                            button.bg(c.panel).text_color(c.text)
                        })
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_settings(window, cx)),
                        ),
                )
            })
    }

    pub(crate) fn accept_invite(&mut self, room_id: String, cx: &mut Context<Self>) {
        // `invite` bleibt gesetzt, damit der Raum nach dem Beitritt geöffnet wird.
        self.joining = Some(room_id.clone());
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
        let listed = self.pending_open.take_if(|id| {
            self.rooms
                .iter()
                .any(|room| room.id == *id && !room.is_invite)
        });
        if let Some(room_id) = listed {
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
        self.close_room_settings();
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
        self.joining = None;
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
            dialog_card(
                format!("„{}“ verlassen?", room.name),
                "Der Raum verschwindet aus deiner Liste. Für die Rückkehr brauchst du \
                 eventuell eine neue Einladung.",
                cx,
            )
            .child(dialog_actions([
                pill(
                    "leave-confirm",
                    "Verlassen",
                    Look::Danger,
                    DIALOG_BUTTON,
                    cx,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.leave_room(room_id.clone(), window, cx);
                })),
                pill("leave-cancel", "Abbrechen", Look::Quiet, DIALOG_BUTTON, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx))),
            ])),
        )
    }

    /// Ansicht für eine noch nicht angenommene Einladung.
    pub(crate) fn render_invite(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Div {
        let (accept, decline) = (room.id.clone(), room.id.clone());
        let c = colors(cx);
        let joining = self.joining.as_deref() == Some(room.id.as_str());
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_5()
            .p_6()
            .text_center()
            .child(self.face(
                room.avatar_url.as_deref(),
                &room.id,
                &room.name,
                px(80.),
                Shape::of_room(room.is_direct),
                cx,
            ))
            .child(
                div()
                    .max_w(px(460.))
                    .child(
                        div()
                            .mb_1()
                            .type_scale(TEXT_TITLE)
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Einladung zu „{}“", room.name)),
                    )
                    .child(
                        div()
                            .text_color(c.muted)
                            .child("Nachrichten siehst du, sobald du beitrittst."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .child(
                        pill("decline-invite", "Ablehnen", Look::Edge, px(44.), cx).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.leave_room(decline.clone(), window, cx);
                            }),
                        ),
                    )
                    .child(
                        pill(
                            "accept-invite",
                            if joining {
                                "Beitritt läuft…"
                            } else {
                                "Beitreten"
                            },
                            Look::Primary,
                            px(44.),
                            cx,
                        )
                        .px_6()
                        .when(!joining, |button| {
                            button.on_click(cx.listener(move |this, _, _, cx| {
                                this.accept_invite(accept.clone(), cx);
                            }))
                        }),
                    ),
            )
    }
}

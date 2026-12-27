//! Spaces-Leiste und Einladungen.

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    tooltip::Tooltip,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, RoomSummary};

use crate::{app::AppView, rooms::avatar};

impl AppView {
    /// Ob der Raum zum gewählten Space gehört. Einladungen bleiben immer sichtbar.
    pub(crate) fn in_selected_space(&self, room: &RoomSummary) -> bool {
        let selected = self
            .space
            .as_ref()
            .and_then(|id| self.spaces.iter().find(|space| space.id == *id));
        selected.is_none_or(|space| room.is_invite || space.room_ids.contains(&room.id))
    }

    pub(crate) fn render_space_rail(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if self.spaces.is_empty() {
            return None;
        }
        let entry = |id: Option<String>, name: String, level: u8, cx: &mut Context<Self>| {
            let selected = self.space == id;
            let seed = id.clone().unwrap_or_else(|| "all".to_owned());
            let size = if level == 0 { px(40.) } else { px(30.) };
            let tooltip = SharedString::from(name.clone());
            // "#" statt eines Buchstabens, damit "Alle Räume" nicht wie ein Space aussieht.
            let face = match &id {
                Some(_) => avatar(&seed, &name, size).into_any_element(),
                None => div()
                    .size(size)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(cx.theme().muted)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("#")
                    .into_any_element(),
            };
            div()
                .id(SharedString::from(format!("space-{seed}")))
                .p_0p5()
                .rounded_full()
                .border_2()
                .border_color(if selected {
                    cx.theme().primary
                } else {
                    transparent_black()
                })
                .cursor_pointer()
                .child(face)
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.space = id.clone();
                    cx.notify();
                }))
        };
        let mut rail = div()
            .id("spaces")
            .flex_none()
            .w(px(60.))
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .py_2()
            .border_r_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(entry(None, "Alle Räume".to_owned(), 0, cx));
        for space in &self.spaces {
            rail = rail.child(entry(
                Some(space.id.clone()),
                space.name.clone(),
                space.level,
                cx,
            ));
        }
        Some(rail)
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

    /// Ansicht für eine noch nicht angenommene Einladung.
    pub(crate) fn render_invite(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Div {
        let (accept, decline) = (room.id.clone(), room.id.clone());
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(avatar(&room.id, &room.name, px(64.)))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(room.name.clone()),
            )
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Du wurdest eingeladen."),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("accept-invite")
                            .primary()
                            .small()
                            .label("Annehmen")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.accept_invite(accept.clone(), cx);
                            })),
                    )
                    .child(
                        Button::new("decline-invite")
                            .small()
                            .label("Ablehnen")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.leave_room(decline.clone(), window, cx);
                            })),
                    ),
            )
            .when(room.is_direct, |view| view.child("Direktnachricht"))
    }
}

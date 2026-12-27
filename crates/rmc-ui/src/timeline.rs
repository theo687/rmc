//! Chatansicht: Kopfzeile, virtualisierte Timeline und Eingabefeld.

use gpui_kit::base::SelectableText;
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Textarea,
    message_scroller::MessageScroller,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Message, SendState, TimelineItem, TimelineKind};

use crate::{
    app::{AppView, ReplyTarget},
    format,
    rooms::avatar,
};

/// Zeilen vom Anfang, ab denen ältere Nachrichten geladen werden.
const PREFETCH_ROWS: usize = 10;

impl AppView {
    pub(crate) fn render_room(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(room) = self
            .open
            .active()
            .and_then(|id| self.rooms.iter().find(|room| room.id == id))
        else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child("Wähle links einen Raum aus.")
                .into_any_element();
        };
        let name = room.name.clone();
        let encrypted = room.is_encrypted;
        let loading = self.open.active_timeline().is_some_and(|t| t.loading);
        let view = cx.entity();

        let messages = MessageScroller::new("timeline", self.scroller.clone(), move |ix, _, cx| {
            if ix < PREFETCH_ROWS {
                let view = view.clone();
                cx.defer(move |cx| view.update(cx, |this, cx| this.load_older(cx)));
            }
            view.update(cx, |this, cx| this.render_item(ix, cx))
        })
        .with_row_style(StyleRefinement::default().pb(px(0.)))
        .with_jump_button_label("Zu den neuesten Nachrichten")
        .size_full();

        let reply_bar = self.reply_to.as_ref().map(|reply| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("Antwort an {}", reply.sender_name))
                .child(
                    Button::new("cancel-reply")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reply_to = None;
                            cx.notify();
                        })),
                )
        });

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(match (encrypted, loading) {
                                (_, true) => "Lade ältere Nachrichten…",
                                (true, false) => "Verschlüsselt",
                                (false, false) => "Unverschlüsselt",
                            }),
                    ),
            )
            .child(div().flex_1().min_h_0().child(messages))
            .child(
                div()
                    .px_4()
                    .py_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .children(reply_bar)
                    .child(Textarea::new(&self.composer)),
            )
            .into_any_element()
    }

    fn render_item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(timeline) = self.open.active_timeline() else {
            return Empty.into_any_element();
        };
        let Some(item) = timeline.items.get(ix) else {
            return Empty.into_any_element();
        };
        let muted = cx.theme().muted_foreground;
        let separator = |text: String| {
            div()
                .w_full()
                .flex()
                .justify_center()
                .py_2()
                .text_xs()
                .text_color(muted)
                .child(text)
                .into_any_element()
        };
        match &item.kind {
            TimelineKind::Message(message) => {
                self.render_message(item, message, timeline.is_continuation(ix), cx)
            }
            TimelineKind::DayDivider { timestamp_ms } => separator(format::day(*timestamp_ms)),
            TimelineKind::ReadMarker => separator("Neue Nachrichten".to_owned()),
            TimelineKind::Notice { text } => separator(text.clone()),
        }
    }

    fn render_message(
        &self,
        item: &TimelineItem,
        message: &Message,
        continuation: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (muted, border, accent, danger, hover) = (
            theme.muted_foreground,
            theme.border,
            theme.accent,
            theme.danger,
            theme.muted,
        );
        let key = SharedString::from(item.key.clone());

        let header = (!continuation).then(|| {
            div()
                .flex()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hsla(format::hue(&message.sender_id), 0.6, 0.55, 1.))
                        .child(message.sender_name.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(format::time(message.timestamp_ms)),
                )
        });
        let quote = message.reply_to.as_ref().map(|reply| {
            div()
                .border_l_2()
                .border_color(border)
                .pl_2()
                .text_sm()
                .text_color(muted)
                .truncate()
                .child(format!("{}: {}", reply.sender_name, reply.body))
        });
        let status = match message.send_state {
            SendState::Pending => Some(("Wird gesendet…", muted)),
            SendState::Failed => Some(("Senden fehlgeschlagen", danger)),
            SendState::Sent => message.edited.then_some(("bearbeitet", muted)),
        };
        let reactions = (!message.reactions.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(message.reactions.iter().map(|reaction| {
                    div()
                        .px_2()
                        .rounded_full()
                        .border_1()
                        .border_color(border)
                        .when(reaction.mine, |chip| chip.bg(accent))
                        .text_sm()
                        .child(format!("{} {}", reaction.key, reaction.count))
                }))
        });
        let target = (item.key.clone(), message.sender_name.clone());

        div()
            .id(key.clone())
            .group("message")
            .w_full()
            .flex()
            .gap_3()
            .px_4()
            .py_0p5()
            .when(!continuation, |row| row.pt_3())
            .hover(|row| row.bg(hover))
            .child(if continuation {
                div().flex_none().w(px(36.))
            } else {
                avatar(&message.sender_id, &message.sender_name, px(36.))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .children(header)
                    .children(quote)
                    // Reiner Text: fremde Inhalte lösen weder Markdown noch Nachladen aus.
                    .child(SelectableText::new(key, message.body.clone()).in_paint_order())
                    .children(
                        status.map(|(text, color)| div().text_xs().text_color(color).child(text)),
                    )
                    .children(reactions),
            )
            .child(
                div()
                    .flex_none()
                    .invisible()
                    .group_hover("message", |actions| actions.visible())
                    .child(
                        Button::new("reply")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Undo2)
                            .tooltip("Antworten")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.reply_to = Some(ReplyTarget {
                                    key: target.0.clone(),
                                    sender_name: target.1.clone(),
                                });
                                this.composer
                                    .update(cx, |composer, cx| composer.focus(window, cx));
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}

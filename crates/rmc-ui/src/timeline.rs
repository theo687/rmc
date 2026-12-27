//! Chatansicht: Kopfzeile, virtualisierte Timeline und Eingabefeld.

use gpui_kit::base::SelectableText;
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Textarea,
    message_scroller::MessageScroller,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{AttachmentKind, Message, SendState, TimelineItem, TimelineKind};

use crate::attachments::is_only_file_name;
use crate::{
    app::{AppView, ReplyTarget},
    format,
    rooms::avatar,
};

/// Zeilen vom Anfang, ab denen ältere Nachrichten geladen werden.
const PREFETCH_ROWS: usize = 10;
const QUICK_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "🎉", "👀", "🙏"];

impl AppView {
    pub(crate) fn render_room(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(room) = self
            .invite
            .as_ref()
            .and_then(|id| self.rooms.iter().find(|r| r.id == *id && r.is_invite))
            .cloned()
        {
            return self.render_invite(&room, cx).into_any_element();
        }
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
        let room_id = room.id.clone();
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

        let context = if self.editing.is_some() {
            Some("Nachricht bearbeiten (Esc bricht ab)".to_owned())
        } else {
            self.reply_to
                .as_ref()
                .map(|reply| format!("Antwort an {}", reply.sender_name))
        };
        let context_bar = context.map(|text| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .child(
                    Button::new("cancel-context")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.cancel_edit(window, cx);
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
                    )
                    .child(div().flex_1())
                    .child(if self.confirm_leave {
                        Button::new("leave-confirm")
                            .danger()
                            .small()
                            .label("Wirklich verlassen")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.leave_room(room_id.clone(), window, cx);
                            }))
                    } else {
                        Button::new("leave")
                            .ghost()
                            .small()
                            .label("Verlassen")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_leave = true;
                                cx.notify();
                            }))
                    }),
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
                    .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            this.cancel_edit(window, cx);
                            this.reply_to = None;
                            cx.notify();
                        }
                    }))
                    .children(context_bar)
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap_2()
                            .child(
                                Button::new("attach")
                                    .ghost()
                                    .label("Datei")
                                    .tooltip("Datei oder Bild senden")
                                    .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                            )
                            .child(div().flex_1().child(Textarea::new(&self.composer))),
                    ),
            )
            .into_any_element()
    }

    fn render_item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let preview = self
            .open
            .active_timeline()
            .and_then(|timeline| timeline.items.get(ix))
            .filter(|item| {
                matches!(&item.kind, TimelineKind::Message(message)
                if message.attachment.as_ref().is_some_and(|a| {
                    matches!(a.kind, AttachmentKind::Image | AttachmentKind::Video)
                }))
            })
            .map(|item| item.key.clone());
        if let Some(key) = preview {
            self.request_thumbnail(&key, cx);
        }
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
        let (muted, border, accent, primary, danger, hover) = (
            theme.muted_foreground,
            theme.border,
            theme.accent,
            theme.primary,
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
                .children(
                    message
                        .reactions
                        .iter()
                        .enumerate()
                        .map(|(index, reaction)| {
                            let (key, emoji) = (item.key.clone(), reaction.key.clone());
                            div()
                                .id(("reaction", index))
                                .px_2()
                                .rounded_full()
                                .border_1()
                                .border_color(border)
                                .when(reaction.mine, |chip| chip.bg(accent).border_color(primary))
                                .text_sm()
                                .cursor_pointer()
                                .child(format!("{} {}", reaction.key, reaction.count))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_reaction(key.clone(), emoji.clone(), cx);
                                }))
                        }),
                )
        });
        let actions = self.message_actions(item, message, cx);
        let attachment = message
            .attachment
            .as_ref()
            .map(|attachment| self.render_attachment(&item.key, attachment, cx));
        let show_body = message
            .attachment
            .as_ref()
            .is_none_or(|attachment| !is_only_file_name(&message.body, attachment));

        div()
            .id(key.clone())
            .group("message")
            .relative()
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
                    .children(
                        show_body.then(|| {
                            SelectableText::new(key, message.body.clone()).in_paint_order()
                        }),
                    )
                    .children(attachment)
                    .children(
                        status.map(|(text, color)| div().text_xs().text_color(color).child(text)),
                    )
                    .children(reactions),
            )
            .child(actions)
            .into_any_element()
    }

    /// Leiste, die beim Überfahren einer Nachricht rechts oben erscheint.
    fn message_actions(
        &self,
        item: &TimelineItem,
        message: &Message,
        cx: &mut Context<Self>,
    ) -> Div {
        let picking = self.picking.as_deref() == Some(item.key.as_str());
        let bar = div()
            .absolute()
            .top_0()
            .right_4()
            .flex()
            .gap_1()
            .p_0p5()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .when(!picking, |bar| {
                bar.invisible().group_hover("message", |bar| bar.visible())
            });

        if picking {
            return bar
                .children(QUICK_REACTIONS.iter().enumerate().map(|(index, emoji)| {
                    let key = item.key.clone();
                    Button::new(("emoji", index))
                        .ghost()
                        .xsmall()
                        .label(*emoji)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_reaction(key.clone(), (*emoji).to_owned(), cx);
                        }))
                }))
                .child(
                    Button::new("close-picker")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.picking = None;
                            cx.notify();
                        })),
                );
        }

        // Noch nicht gesendete Nachrichten haben keine Ereignis-ID.
        if message.send_state != SendState::Sent {
            return div();
        }
        let react_key = item.key.clone();
        let reply = (item.key.clone(), message.sender_name.clone());
        let edit = message
            .editable
            .then(|| (item.key.clone(), message.body.clone()));
        bar.child(
            Button::new("react")
                .ghost()
                .xsmall()
                .label("☺")
                .tooltip("Reagieren")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.picking = Some(react_key.clone());
                    cx.notify();
                })),
        )
        .child(
            Button::new("reply")
                .ghost()
                .xsmall()
                .icon(IconName::Undo2)
                .tooltip("Antworten")
                .on_click(cx.listener(move |this, _, window, cx| {
                    let (key, sender_name) = reply.clone();
                    this.start_reply(ReplyTarget { key, sender_name }, window, cx);
                })),
        )
        .children(edit.map(|(key, body)| {
            Button::new("edit")
                .ghost()
                .xsmall()
                .label("Bearbeiten")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.start_edit(key.clone(), body.clone(), window, cx);
                }))
        }))
    }
}

//! Chatansicht: Kopfzeile, virtualisierte Timeline und Eingabefeld.

use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Textarea,
    message_scroller::MessageScroller,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{AttachmentKind, Message, RoomSummary, SendState, TimelineItem, TimelineKind};

use crate::attachments::is_only_file_name;
use crate::{
    app::{AppView, ReplyTarget},
    format,
    theme::{HEADER_HEIGHT, TEXT_BODY, TEXT_CAPTION, TEXT_LABEL, TEXT_SMALL, tone},
    widgets::{Shape, avatar, group_label, icon_button, placeholder, unread_badge},
};

/// Zeilen vom Anfang, ab denen ältere Nachrichten geladen werden.
const PREFETCH_ROWS: usize = 10;
const QUICK_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "🎉", "👀", "🙏"];
/// Breiter werden Nachrichten auf großen Bildschirmen schlecht lesbar.
pub(crate) const CONTENT_WIDTH: Pixels = px(860.);
/// Spalte für Profilbild bzw. Uhrzeit neben den Nachrichten.
const GUTTER: Pixels = px(36.);
/// So viele ungelesene Räume schlägt die leere Ansicht höchstens vor.
const SUGGESTIONS: usize = 4;

/// Zeile der Timeline: mittig und auf Lesebreite begrenzt.
fn centered_row(content: impl IntoElement) -> Div {
    div().w_full().flex().justify_center().child(content)
}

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
            return self.render_no_room(cx).into_any_element();
        };
        let header = self.room_header(room, cx);
        let composer = self.render_composer(room, cx);

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(header)
            .child(self.render_timeline(cx))
            .child(composer)
            .into_any_element()
    }

    /// Startansicht: Hinweis und schneller Weg zu ungelesenen Räumen.
    fn render_no_room(&self, cx: &mut Context<Self>) -> Div {
        let mut unread: Vec<&RoomSummary> = self
            .rooms
            .iter()
            .filter(|room| room.unread > 0 && !room.is_invite)
            .collect();
        // Räume mit Erwähnungen zuerst, sonst in der Reihenfolge der Raumliste.
        unread.sort_by_key(|room| room.mentions == 0);
        let text = if unread.is_empty() {
            "Such dir links einen Raum aus, um mitzulesen und zu schreiben."
        } else {
            "Such dir links einen Raum aus oder lies hier weiter."
        };
        let border = cx.theme().border;
        let hover = cx.theme().accent;
        let rows: Vec<_> = unread
            .iter()
            .take(SUGGESTIONS)
            .map(|room| {
                let id = room.id.clone();
                div()
                    .id(SharedString::from(format!("unread-{id}")))
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(move |row| row.bg(hover))
                    .child(avatar(
                        &room.id,
                        &room.name,
                        px(32.),
                        Shape::of_room(room.is_direct),
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_LABEL)
                            .font_weight(FontWeight::MEDIUM)
                            .child(room.name.clone()),
                    )
                    .children(unread_badge(room.unread, room.mentions, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_room(id.clone(), window, cx);
                    }))
            })
            .collect();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p_6()
            .child(placeholder(
                IconName::MessagesSquare,
                "Kein Raum geöffnet",
                text,
                cx,
            ))
            .when(!rows.is_empty(), |view| {
                view.child(
                    div()
                        .mt_6()
                        .w(px(340.))
                        .max_w_full()
                        .p_2()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(border)
                        .child(group_label("Ungelesen", cx).px_2().py_1())
                        .children(rows),
                )
            })
    }

    fn room_header(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let kind = if room.is_direct {
            "Direktnachricht"
        } else {
            "Raum"
        };
        let (icon, security) = if room.is_encrypted {
            (IconName::Lock, "Verschlüsselt")
        } else {
            (IconName::LockOpen, "Unverschlüsselt")
        };
        div()
            .flex_none()
            .h(HEADER_HEIGHT)
            .pl_5()
            .pr_3()
            .flex()
            .items_center()
            .gap_3()
            .border_b_1()
            .border_color(theme.border)
            .child(avatar(
                &room.id,
                &room.name,
                px(36.),
                Shape::of_room(room.is_direct),
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .line_height(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(room.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_size(TEXT_CAPTION)
                            .line_height(px(16.))
                            .text_color(theme.muted_foreground)
                            .child(Icon::new(icon).with_size(px(12.)))
                            .child(format!("{security} · {kind}")),
                    ),
            )
            .child(
                icon_button("room-search", IconName::Search, "In diesem Raum suchen")
                    .on_click(cx.listener(|this, _, window, cx| this.open_room_search(window, cx))),
            )
            .child(
                icon_button("leave", IconName::LogOut, "Raum verlassen").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.confirm_leave = true;
                        this.focus_dialog(window, cx);
                    },
                )),
            )
    }

    fn render_timeline(&self, cx: &mut Context<Self>) -> Div {
        let (loading, empty) = self
            .open
            .active_timeline()
            .map_or((false, true), |t| (t.loading, t.items.is_empty()));
        let theme = cx.theme();
        let (popover, border, muted) = (theme.popover, theme.border, theme.muted_foreground);
        let view = cx.entity();

        let messages = MessageScroller::new("timeline", self.scroller.clone(), move |ix, _, cx| {
            if ix < PREFETCH_ROWS {
                let view = view.clone();
                cx.defer(move |cx| view.update(cx, |this, cx| this.load_older(cx)));
            }
            view.update(cx, |this, cx| this.render_item(ix, cx))
        })
        .with_list_style(StyleRefinement::default().pb(px(12.)))
        .with_row_style(StyleRefinement::default().pb(px(0.)))
        .with_bottom_fade(theme.background)
        .with_jump_button_label("Zu den neuesten Nachrichten")
        .with_jump_button_style(StyleRefinement::default().bg(popover).shadow_md())
        .size_full();

        let state = (empty && !loading).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(placeholder(
                    IconName::MessageSquareText,
                    "Noch keine Nachrichten",
                    "Schreib die erste.",
                    cx,
                ))
        });
        // Schwebt über der Liste, damit beim Nachladen nichts springt.
        let progress = loading.then(|| {
            div()
                .absolute()
                .top_3()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(border)
                        .bg(popover)
                        .shadow_md()
                        .text_size(TEXT_CAPTION)
                        .line_height(px(16.))
                        .text_color(muted)
                        .child(if empty {
                            "Nachrichten werden geladen…"
                        } else {
                            "Ältere Nachrichten werden geladen…"
                        }),
                )
        });
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(messages)
            .children(state)
            .children(progress)
    }

    /// Zeile im Eingabefeld: worauf geantwortet oder was bearbeitet wird.
    fn composer_context(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (icon, title, text) = if self.editing.is_some() {
            (
                IconName::Pencil,
                "Nachricht bearbeiten".to_owned(),
                "Esc bricht ab".to_owned(),
            )
        } else {
            let reply = self.reply_to.as_ref()?;
            (
                IconName::Reply,
                format!("Antwort an {}", reply.sender_name),
                format::first_line(&reply.body),
            )
        };
        let theme = cx.theme();
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .pl_4()
                .pr_2()
                .py_1p5()
                .border_b_1()
                .border_color(theme.border)
                .text_size(TEXT_SMALL)
                .child(Icon::new(icon).with_size(px(16.)).text_color(theme.primary))
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(text),
                )
                .child(
                    icon_button("cancel-context", IconName::Close, "Abbrechen (Esc)")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.cancel_edit(window, cx);
                            this.reply_to = None;
                            cx.notify();
                        })),
                ),
        )
    }

    fn render_composer(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Div {
        let context = self.composer_context(cx);
        let theme = cx.theme();
        let editing = self.editing.is_some();
        let hint = if room.is_encrypted {
            "Enter sendet, Umschalt+Enter beginnt eine neue Zeile"
        } else {
            "Dieser Raum ist nicht verschlüsselt · Enter sendet, Umschalt+Enter beginnt eine neue Zeile"
        };
        let field = div()
            .w_full()
            .max_w(CONTENT_WIDTH)
            .flex()
            .flex_col()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.input)
            .bg(theme.popover)
            .children(context)
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_1()
                    .p(px(7.))
                    .child(
                        icon_button("attach", IconName::Paperclip, "Datei oder Bild senden")
                            .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Textarea::new(&self.composer)
                                .appearance(false)
                                .text_size(TEXT_BODY),
                        ),
                    )
                    .child(
                        Button::new("send")
                            .map(|button| {
                                if self.can_send() {
                                    button.primary()
                                } else {
                                    button.ghost()
                                }
                            })
                            .icon(if editing {
                                IconName::Check
                            } else {
                                IconName::SendHorizontal
                            })
                            .tooltip(if editing {
                                "Änderung speichern"
                            } else {
                                "Senden"
                            })
                            .disabled(!self.can_send())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.send_message(window, cx)),
                            ),
                    ),
            );
        div()
            .flex_none()
            .px_4()
            .pb_2()
            .flex()
            .flex_col()
            .items_center()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.cancel_edit(window, cx);
                    this.reply_to = None;
                    cx.notify();
                }
            }))
            .child(field)
            .child(
                div()
                    .w_full()
                    .max_w(CONTENT_WIDTH)
                    .pt_1p5()
                    .px_2()
                    .truncate()
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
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
        let theme = cx.theme();
        let line = |color: Hsla| div().flex_1().h(px(1.)).bg(color);
        let row = || {
            div()
                .w_full()
                .max_w(CONTENT_WIDTH)
                .flex()
                .items_center()
                .gap_3()
                .px_2()
                .text_size(TEXT_CAPTION)
                .line_height(px(18.))
        };
        let content = match &item.kind {
            TimelineKind::Message(message) => {
                self.render_message(item, message, timeline.is_continuation(ix), cx)
            }
            TimelineKind::DayDivider { timestamp_ms } => row()
                .pt_5()
                .pb_1()
                .child(line(theme.border))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(format::day(*timestamp_ms)),
                )
                .child(line(theme.border))
                .into_any_element(),
            TimelineKind::ReadMarker => row()
                .pt_3()
                .child(line(theme.primary.opacity(0.5)))
                .child(
                    div()
                        .px_2()
                        .rounded_full()
                        .bg(theme.primary)
                        .text_color(theme.primary_foreground)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Neue Nachrichten"),
                )
                .child(line(theme.primary.opacity(0.5)))
                .into_any_element(),
            TimelineKind::Notice { text } => row()
                .py_1()
                .text_size(TEXT_SMALL)
                .text_color(theme.muted_foreground)
                .child(
                    div()
                        .flex_none()
                        .w(GUTTER)
                        .flex()
                        .justify_center()
                        .child(Icon::new(IconName::Info).with_size(px(14.))),
                )
                .child(div().flex_1().min_w_0().child(text.clone()))
                .into_any_element(),
        };
        centered_row(content).into_any_element()
    }

    fn render_message(
        &self,
        item: &TimelineItem,
        message: &Message,
        continuation: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let reactions = (!message.reactions.is_empty()).then(|| self.reactions(item, message, cx));
        let actions = self.message_actions(item, message, cx);
        let attachment = message
            .attachment
            .as_ref()
            .map(|attachment| self.render_attachment(&item.key, attachment, cx));
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let hover = theme.accent.opacity(0.55);
        let key = SharedString::from(item.key.clone());

        let header = (!continuation).then(|| {
            div()
                .flex()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(TEXT_LABEL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tone(&message.sender_id, cx).ink)
                        .child(message.sender_name.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(TEXT_CAPTION)
                        .text_color(muted)
                        .child(format::time(message.timestamp_ms)),
                )
        });
        let quote = message.reply_to.as_ref().map(|reply| {
            div()
                .mt_0p5()
                .mb_1()
                .max_w(px(560.))
                .pl_3()
                .py_0p5()
                .border_l(px(3.))
                .border_color(theme.primary.opacity(0.6))
                .text_size(TEXT_SMALL)
                .line_height(px(19.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(reply.sender_name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(muted)
                        .child(format::first_line(&reply.body)),
                )
        });
        let status = match message.send_state {
            SendState::Pending => Some((Some(IconName::Clock), "Wird gesendet…", muted)),
            SendState::Failed => Some((
                Some(IconName::CircleAlert),
                "Senden fehlgeschlagen",
                theme.danger,
            )),
            SendState::Sent => message.edited.then_some((None, "bearbeitet", muted)),
        };
        let status = status.map(|(icon, text, color)| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(color)
                .children(icon.map(|icon| Icon::new(icon).with_size(px(12.))))
                .child(text)
        });
        let show_body = message
            .attachment
            .as_ref()
            .is_none_or(|attachment| !is_only_file_name(&message.body, attachment));

        let gutter = if continuation {
            // Uhrzeit nur beim Überfahren, sonst wirkt die Spalte unruhig.
            div()
                .flex_none()
                .w(GUTTER)
                .text_size(px(11.))
                .text_color(muted)
                .text_center()
                .invisible()
                .group_hover("message", |time| time.visible())
                .child(format::time(message.timestamp_ms))
        } else {
            avatar(
                &message.sender_id,
                &message.sender_name,
                GUTTER,
                Shape::Person,
                cx,
            )
        };

        div()
            .id(key.clone())
            .group("message")
            .relative()
            .w_full()
            .max_w(CONTENT_WIDTH)
            // Platz für die Aktionsleiste auch bei einzeiligen Nachrichten.
            .min_h(px(28.))
            .flex()
            .gap_3()
            .px_2()
            .py(px(3.))
            .rounded(theme.radius)
            .when(!continuation, |row| row.mt_3())
            .hover(move |row| row.bg(hover))
            .child(gutter)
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
                    .children(status)
                    .children(reactions),
            )
            .children(actions)
            .into_any_element()
    }

    fn reactions(&self, item: &TimelineItem, message: &Message, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (primary, border, hover) = (theme.primary, theme.border, theme.accent);
        let (fill, foreground) = (theme.muted, theme.foreground);
        div().flex().flex_wrap().gap_1().pt_1().pb_0p5().children(
            message
                .reactions
                .iter()
                .enumerate()
                .map(|(index, reaction)| {
                    let (key, emoji) = (item.key.clone(), reaction.key.clone());
                    div()
                        .id(("reaction", index))
                        .h(px(26.))
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .rounded_full()
                        .border_1()
                        .cursor_pointer()
                        .map(|chip| {
                            if reaction.mine {
                                chip.bg(primary.opacity(0.16))
                                    .border_color(primary.opacity(0.7))
                            } else {
                                chip.bg(fill)
                                    .border_color(border)
                                    .hover(move |chip| chip.bg(hover))
                            }
                        })
                        .child(div().text_size(TEXT_SMALL).child(reaction.key.clone()))
                        .child(
                            div()
                                .text_size(TEXT_CAPTION)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if reaction.mine { primary } else { foreground })
                                .child(reaction.count.to_string()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_reaction(key.clone(), emoji.clone(), cx);
                        }))
                }),
        )
    }

    /// Leiste, die beim Überfahren einer Nachricht rechts oben erscheint.
    /// Sie bleibt innerhalb der Zeile, sonst verschwände sie beim Hinzeigen.
    fn message_actions(
        &self,
        item: &TimelineItem,
        message: &Message,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let picking = self.picking.as_deref() == Some(item.key.as_str());
        let theme = cx.theme();
        let bar = div()
            .absolute()
            .top(px(1.))
            .right_2()
            .flex()
            .items_center()
            .gap_0p5()
            .p(px(1.))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_sm()
            .when(!picking, |bar| {
                bar.invisible().group_hover("message", |bar| bar.visible())
            });

        if picking {
            return Some(
                bar.children(QUICK_REACTIONS.iter().enumerate().map(|(index, emoji)| {
                    let key = item.key.clone();
                    Button::new(("emoji", index))
                        .ghost()
                        .small()
                        .label(*emoji)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_reaction(key.clone(), (*emoji).to_owned(), cx);
                        }))
                }))
                .child(
                    icon_button("close-picker", IconName::Close, "Schließen")
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.picking = None;
                            cx.notify();
                        })),
                ),
            );
        }

        // Noch nicht gesendete Nachrichten haben keine Ereignis-ID.
        if message.send_state != SendState::Sent {
            return None;
        }
        let react_key = item.key.clone();
        let reply = (
            item.key.clone(),
            message.sender_name.clone(),
            message.body.clone(),
        );
        let edit = message
            .editable
            .then(|| (item.key.clone(), message.body.clone()));
        Some(
            bar.child(
                icon_button("react", IconName::FaceSlightlySmilingPlus, "Reagieren")
                    .small()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.picking = Some(react_key.clone());
                        cx.notify();
                    })),
            )
            .child(
                icon_button("reply", IconName::Reply, "Antworten")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let (key, sender_name, body) = reply.clone();
                        let target = ReplyTarget {
                            key,
                            sender_name,
                            body,
                        };
                        this.start_reply(target, window, cx);
                    })),
            )
            .children(edit.map(|(key, body)| {
                icon_button("edit", IconName::Pencil, "Bearbeiten")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_edit(key.clone(), body.clone(), window, cx);
                    }))
            })),
        )
    }
}

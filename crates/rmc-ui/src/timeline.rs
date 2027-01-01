//! Chatansicht: Kopfzeile, virtualisierte Timeline und Eingabefeld.

use std::time::Duration;

use gpui_kit::component::{input::Textarea, message_scroller::MessageScroller};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{
    Attachment, AttachmentKind, Message, RoomSummary, SendState, TimelineItem, TimelineKind,
};

use crate::attachments::is_only_file_name;
use crate::{
    app::{AppView, DeleteTarget, ReplyTarget},
    format,
    login::form_field,
    message_body,
    theme::{
        Colors, EMOJI_WEIGHT, Glyph, HEADER_HEIGHT, RADIUS, RADIUS_JOINT, RADIUS_LARGE, TEXT_BODY,
        TEXT_CAPTION, TEXT_HEAD, TEXT_SMALL, TypeScale as _, colors, tone,
    },
    widgets::{
        DIALOG_BUTTON, Look, Shape, dialog_actions, dialog_card, edge_fade, glyph, hairline,
        icon_button, pill, placeholder,
    },
};

/// Zeilen vom Anfang, ab denen ältere Nachrichten geladen werden.
const PREFETCH_ROWS: usize = 10;
const QUICK_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "🎉", "👀", "🙏"];
/// Breiter werden Nachrichten auf großen Bildschirmen schlecht lesbar.
pub(crate) const CONTENT_WIDTH: Pixels = px(880.);
const BUBBLE_WIDTH: Pixels = px(540.);
/// Einblenden einer neuen Nachricht, die einzige Bewegung der Oberfläche.
pub(crate) const ENTRY_DURATION: Duration = Duration::from_millis(220);
/// So weit zurück wird nach dem Absender eines Zitats gesucht.
const QUOTE_LOOKBACK: usize = 300;

/// Lage einer Nachricht in ihrer Gruppe.
#[derive(Clone, Copy)]
struct Placement {
    /// Schließt an die vorige Nachricht an.
    continues: bool,
    /// Die nächste Nachricht schließt an.
    continued: bool,
    /// Unter der vorigen Nachricht hängen Reaktionen.
    below_reactions: bool,
    /// In Direktnachrichten entfallen Avatar und Name.
    direct: bool,
}

impl AppView {
    pub(crate) fn render_room(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if let Some(room) = self
            .invite
            .as_ref()
            .and_then(|id| self.rooms.iter().find(|r| r.id == *id && r.is_invite))
            .cloned()
        {
            return self.render_invite(&room, cx);
        }
        let Some(room) = self
            .open
            .active()
            .and_then(|id| self.rooms.iter().find(|room| room.id == id))
            .cloned()
        else {
            return div().size_full().flex().flex_col().child(placeholder(
                "Kein Raum geöffnet",
                "Wähle links einen Raum. Mit der Suche findest du auch einzelne Nachrichten.",
                cx,
            ));
        };
        if self.composer_encrypted != Some(room.is_encrypted) {
            self.composer_encrypted = Some(room.is_encrypted);
            let hint = if room.is_encrypted {
                "Nachricht"
            } else {
                "Unverschlüsselte Nachricht"
            };
            self.composer.update(cx, |composer, cx| {
                composer.set_placeholder(hint, window, cx)
            });
        }
        let header = self.room_header(&room, cx);
        let timeline = self.render_timeline(room.is_direct, cx);
        let composer = self.render_composer(window, cx);

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(hairline(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .flex_col()
                    .children(self.backdrop_layer(cx))
                    .child(timeline)
                    .child(composer),
            )
    }

    fn room_header(&self, room: &RoomSummary, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let (icon, security) = if room.is_encrypted {
            (Glyph::Lock, "Verschlüsselt")
        } else {
            (Glyph::LockOpen, "Nicht verschlüsselt")
        };
        let entry = |id: &'static str, label: &'static str, ink: Hsla| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .h(px(40.))
                .px_3()
                .flex()
                .items_center()
                .rounded(px(8.))
                .text_color(ink)
                .cursor_pointer()
                .hover(move |item| item.bg(c.hover))
                .child(label)
        };
        let menu = self.room_menu.then(|| {
            deferred(
                div()
                    .absolute()
                    .top(px(50.))
                    .right_0()
                    .w(px(220.))
                    .p_1()
                    .rounded(RADIUS)
                    .bg(c.panel)
                    .border_1()
                    .border_color(c.line)
                    .shadow(c.pop())
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.room_menu = false;
                        cx.notify();
                    }))
                    .child(
                        entry("room-settings", "Raumeinstellungen", c.text).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.open_room_settings(window, cx);
                            },
                        )),
                    )
                    .child(
                        entry("leave", "Raum verlassen", c.danger).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.room_menu = false;
                                this.confirm_leave = true;
                                this.focus_view(window, cx);
                            },
                        )),
                    ),
            )
        });
        let title = div()
            .id("room-title")
            .role(Role::Button)
            .aria_label("Raumeinstellungen öffnen")
            .tab_index(0)
            .max_w_full()
            .ml(px(-8.))
            .py_1()
            .pl_2()
            .pr_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded(RADIUS)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|title| title.border_color(c.text))
            .cursor_pointer()
            .hover(move |title| title.bg(c.hover))
            .on_click(cx.listener(|this, _, window, cx| this.open_room_settings(window, cx)))
            .child(self.face(
                room.avatar_url.as_deref(),
                &room.id,
                &room.name,
                px(40.),
                Shape::of_room(room.is_direct),
                cx,
            ))
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .type_scale(TEXT_HEAD)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(room.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .type_scale(TEXT_SMALL)
                            .text_color(c.muted)
                            .child(glyph(icon, px(13.)))
                            .child(security),
                    ),
            );
        div()
            .flex_none()
            .h(HEADER_HEIGHT)
            .pl_5()
            .pr_3()
            .flex()
            .items_center()
            .gap_3()
            .child(div().flex_1().min_w_0().flex().child(title))
            .child(
                div()
                    .flex()
                    .relative()
                    .child(
                        icon_button(
                            "room-search",
                            Glyph::Search,
                            px(44.),
                            "In diesem Raum suchen",
                            cx,
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_room_search(window, cx)),
                        ),
                    )
                    .child(
                        icon_button("room-widgets", Glyph::Widgets, px(44.), "Widgets", cx)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_widgets(window, cx)),
                            ),
                    )
                    .child(
                        icon_button("room-menu", Glyph::More, px(44.), "Weitere Aktionen", cx)
                            .aria_expanded(self.room_menu)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.room_menu = true;
                                this.focus_view(window, cx);
                            })),
                    )
                    .children(menu),
            )
    }

    fn render_timeline(&self, direct: bool, cx: &mut Context<Self>) -> Div {
        let (loading, empty) = self
            .open
            .active_timeline()
            .map_or((false, true), |t| (t.loading, t.items.is_empty()));
        let c = colors(cx);
        let backdrop = self.backdrop_color(cx);
        let view = cx.entity();

        let messages = MessageScroller::new("timeline", self.scroller.clone(), move |ix, _, cx| {
            if ix < PREFETCH_ROWS {
                let view = view.clone();
                cx.defer(move |cx| view.update(cx, |this, cx| this.load_older(cx)));
            }
            view.update(cx, |this, cx| this.render_item(ix, direct, cx))
        })
        .with_list_style(StyleRefinement::default().pt(px(20.)).pb(px(14.)))
        .with_row_style(StyleRefinement::default().pb(px(0.)).px(px(0.)))
        .with_jump_button_label("Zu den neuesten Nachrichten")
        .with_jump_button_style(
            StyleRefinement::default()
                .bg(c.panel)
                .border_color(c.line)
                .shadow(c.pop()),
        )
        .size_full();

        let state = (empty && !loading).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    self.standalone(&c)
                        .text_color(c.muted)
                        .child("Noch keine Nachrichten. Schreib die erste."),
                )
        });
        // Schwebt über der Liste, damit beim Nachladen nichts springt.
        let progress = loading.then(|| {
            div()
                .absolute()
                .top_2()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .px_3()
                        .py_0p5()
                        .rounded_full()
                        .bg(backdrop)
                        .type_scale(TEXT_SMALL)
                        .text_color(c.muted)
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
            // Auf einem Bild wäre ein Verlauf in eine Farbe ein grauer Streifen.
            .when(!self.has_image_backdrop(), |timeline| {
                timeline
                    .child(edge_fade(backdrop, px(16.), true).right(px(12.)))
                    .child(edge_fade(backdrop, px(14.), false).right(px(12.)))
            })
            .children(state)
            .children(progress)
    }

    /// Freistehender Text; auf einem Bild bekommt er eine eigene Fläche.
    fn standalone(&self, c: &Colors) -> Div {
        div().when(self.has_image_backdrop(), |text| {
            text.px(px(10.)).py(px(3.)).rounded(px(13.)).bg(c.chat)
        })
    }

    /// Zeile im Eingabefeld: worauf geantwortet oder was bearbeitet wird.
    fn composer_context(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (title, text) = if let Some(editing) = &self.editing {
            ("Nachricht bearbeiten".to_owned(), editing.body.as_str())
        } else {
            let reply = self.reply_to.as_ref()?;
            let title = if reply.is_own {
                "Antwort auf deine Nachricht".to_owned()
            } else {
                format!("Antwort an {}", reply.sender_name)
            };
            (title, reply.body.as_str())
        };
        Some(
            div()
                .pt(px(10.))
                .pl(px(18.))
                .pr_2()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .type_scale(TEXT_SMALL)
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_color(colors(cx).muted)
                                .child(format::first_line(text)),
                        ),
                )
                .child(
                    icon_button(
                        "cancel-context",
                        Glyph::Close,
                        px(36.),
                        "Abbrechen (Esc)",
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.cancel_context(window, cx))),
                ),
        )
    }

    fn render_composer(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let context = self.composer_context(cx);
        let commands = self.slash_popup(cx);
        let c = colors(cx);
        let focused = self.composer.read(cx).focus_handle(cx).is_focused(window);
        let ready = self.can_send();
        let send_label = if self.editing.is_some() {
            "Änderung speichern"
        } else {
            "Senden"
        };
        let send = icon_button("send", Glyph::Send, px(40.), send_label, cx)
            .text_color(if ready { c.on_primary } else { c.edge })
            .when(ready, |button| {
                button
                    .bg(c.primary)
                    .on_click(cx.listener(|this, _, window, cx| this.send_message(window, cx)))
            });
        let field = div()
            .w_full()
            .max_w(CONTENT_WIDTH - px(40.))
            .flex()
            .flex_col()
            .rounded(px(24.))
            .bg(c.incoming)
            .when(focused, |field| field.shadow(c.focus_ring()))
            .children(context)
            .child(
                div()
                    .p_1()
                    .flex()
                    .items_end()
                    .gap_0p5()
                    .child(
                        icon_button("attach", Glyph::Plus, px(40.), "Datei oder Bild senden", cx)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.pick_files(window, cx)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .ml(px(-6.))
                            .min_h(px(40.))
                            .flex()
                            .items_center()
                            .child(
                                Textarea::new(&self.composer)
                                    .appearance(false)
                                    .text_size(TEXT_BODY.0)
                                    .line_height(px(22.)),
                            ),
                    )
                    .child(send),
            );
        div()
            .flex_none()
            .relative()
            .px_5()
            .pt_1()
            .pb_4()
            .flex()
            .justify_center()
            .child(self.slash_keys(field, cx).children(commands))
    }

    fn render_item(&mut self, ix: usize, direct: bool, cx: &mut Context<Self>) -> AnyElement {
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
        let c = colors(cx);
        let centered = |top: f32, bottom: f32, text: Div| {
            div()
                .pt(px(top))
                .pb(px(bottom))
                .flex()
                .justify_center()
                .child(text)
        };
        let content = match &item.kind {
            TimelineKind::Message(message) => {
                let place = Placement {
                    continues: timeline.is_continuation(ix),
                    continued: timeline.is_continuation(ix + 1),
                    below_reactions: ix.checked_sub(1).is_some_and(|previous| {
                        matches!(&timeline.items[previous].kind,
                            TimelineKind::Message(message) if !message.reactions.is_empty())
                    }),
                    direct,
                };
                self.render_message(item, message, place, cx)
            }
            TimelineKind::DayDivider { timestamp_ms } => centered(
                22.,
                6.,
                self.standalone(&c)
                    .type_scale(TEXT_CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.muted)
                    .child(format::day(*timestamp_ms)),
            )
            .into_any_element(),
            TimelineKind::ReadMarker => div()
                .pt(px(22.))
                .pb_1()
                .flex()
                .items_center()
                .gap_3()
                .type_scale(TEXT_CAPTION)
                .font_weight(FontWeight::BOLD)
                .text_color(c.signal)
                .child(self.standalone(&c).child("Neu"))
                .child(div().flex_1().h(px(1.)).bg(c.signal))
                .into_any_element(),
            TimelineKind::Notice { text } => centered(
                12.,
                0.,
                self.standalone(&c)
                    .max_w_full()
                    .type_scale(TEXT_SMALL)
                    .text_center()
                    .text_color(c.muted)
                    .child(text.clone()),
            )
            .into_any_element(),
        };
        // Mittig und auf Lesebreite begrenzt.
        div()
            .w_full()
            .flex()
            .justify_center()
            .child(div().w_full().max_w(CONTENT_WIDTH).px_5().child(content))
            .into_any_element()
    }

    fn render_message(
        &self,
        item: &TimelineItem,
        message: &Message,
        place: Placement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let own = message.is_own;
        let c = colors(cx);
        let gutter = (!own && !place.direct).then(|| {
            if place.continues {
                div().flex_none().w(px(32.))
            } else {
                let face = self.face(
                    message.sender_avatar.as_deref(),
                    &message.sender_id,
                    &message.sender_name,
                    px(32.),
                    Shape::Person,
                    cx,
                );
                div().flex_none().w(px(32.)).child(person_link(
                    SharedString::from(format!("face-{}", item.key)),
                    message,
                    face,
                    cx,
                ))
            }
        });
        let gap = match (place.continues, place.below_reactions) {
            (true, true) => px(6.),
            (true, false) => px(2.),
            _ => px(12.),
        };
        let column = div()
            .relative()
            .min_w_0()
            .max_w(BUBBLE_WIDTH)
            .flex()
            .flex_col()
            .map(|column| {
                if own {
                    column.items_end()
                } else {
                    column.items_start()
                }
            })
            .child(self.bubble(item, message, place, &c, cx))
            .children(
                (!message.reactions.is_empty()).then(|| self.reactions(item, message, &c, cx)),
            )
            .children(self.message_tools(item, message, cx))
            .children(self.reaction_picker(item, own, &c, cx));
        let row = div()
            .group("message")
            .w_full()
            .pt(gap)
            .flex()
            .when(own, |row| row.justify_end())
            .child(
                div()
                    .max_w(relative(if gutter.is_some() { 0.82 } else { 0.76 }))
                    .min_w_0()
                    .flex()
                    .gap_2()
                    .children(gutter)
                    .child(column),
            );
        let fresh = self.is_fresh(&item.key) && !cx.reduce_motion();
        if !fresh {
            return row.into_any_element();
        }
        // Nur versetzt gezeichnet: die Höhe der Zeile bleibt gleich.
        row.relative()
            .with_animation(
                SharedString::from(format!("neu-{}", item.key)),
                Animation::new(ENTRY_DURATION).with_easing(ease_out_quint()),
                |row, progress| row.top(px(10. * (1. - progress))),
            )
            .into_any_element()
    }

    fn bubble(
        &self,
        item: &TimelineItem,
        message: &Message,
        place: Placement,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        let own = message.is_own;
        let key = SharedString::from(item.key.clone());
        let attachment = message.attachment.as_ref();
        let picture = attachment
            .is_some_and(|a| matches!(a.kind, AttachmentKind::Image | AttachmentKind::Video));
        let show_body = attachment.is_none_or(|a| !is_only_file_name(&message.body, a));
        let sender = (!own && !place.continues && !place.direct).then(|| {
            let name = div()
                .max_w_full()
                .truncate()
                .type_scale(TEXT_SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tone(&message.sender_id, cx).ink)
                .child(message.sender_name.clone())
                .when(picture, |name| name.px_2().pt_0p5());
            person_link(
                SharedString::from(format!("name-{}", item.key)),
                message,
                name,
                cx,
            )
        });
        let quote = message
            .reply_to
            .as_ref()
            .map(|reply| self.quote(&reply.sender_name, &reply.body, own, c, cx));
        let attachment = attachment.map(|attachment| {
            self.attachment_part(&item.key, message, attachment, picture && !show_body, c, cx)
        });
        let body = show_body.then(|| {
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_end()
                .justify_end()
                .gap_x_3()
                .when(picture, |body| body.px_2().pb_1())
                .child(
                    div()
                        .flex_auto()
                        .min_w_0()
                        .child(message_body::render(&key, message, cx)),
                )
                .child(message_meta(message, own_or(own, c.meta_out, c.muted), c))
        });

        let joint = |joined: bool| if joined { RADIUS_JOINT } else { RADIUS_LARGE };
        let (top, bottom) = (joint(place.continues), joint(place.continued));
        div()
            .max_w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .map(|bubble| match (picture, message.attachment.is_some()) {
                (true, _) => bubble.p_1(),
                (false, true) => bubble.p_2(),
                _ => bubble.px_3().pt(px(7.)).pb_2(),
            })
            .map(|bubble| {
                if own {
                    bubble
                        .bg(c.out)
                        .rounded_l(RADIUS_LARGE)
                        .rounded_tr(top)
                        .rounded_br(bottom)
                } else {
                    bubble
                        .bg(c.incoming)
                        .rounded_r(RADIUS_LARGE)
                        .rounded_tl(top)
                        .rounded_bl(bottom)
                }
            })
            // Innen statt als Rahmen, damit die Bubble gleich groß bleibt.
            .when(message.mentioned, |bubble| {
                bubble.shadow(vec![BoxShadow {
                    color: c.signal,
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.5),
                    inset: true,
                }])
            })
            .children(sender)
            .children(message.emote.then(|| {
                div()
                    .type_scale(TEXT_SMALL)
                    .text_color(own_or(own, c.meta_out, c.muted))
                    .child(format!("* {}", message.sender_name))
            }))
            .children(quote)
            .children(attachment)
            .children(body)
    }

    fn quote(&self, name: &str, body: &str, own: bool, c: &Colors, cx: &App) -> Div {
        // Das Zitat nennt nur den Namen; die Farbe hängt aber an der ID.
        let author = self.open.active_timeline().and_then(|timeline| {
            timeline
                .items
                .iter()
                .rev()
                .take(QUOTE_LOOKBACK)
                .find_map(|item| match &item.kind {
                    TimelineKind::Message(m) if m.sender_name == name => {
                        Some((m.sender_id.as_str(), m.is_own))
                    }
                    _ => None,
                })
        });
        let ink = match author {
            Some((id, false)) => tone(id, cx).ink,
            _ => c.text,
        };
        div()
            .min_w_0()
            .mx(px(-4.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(10.))
            .bg(own_or(own, c.quote_out, c.field))
            .type_scale(TEXT_SMALL)
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink)
                    .child(name.to_owned()),
            )
            .child(
                div()
                    .truncate()
                    .text_color(own_or(own, c.meta_out, c.muted))
                    .child(format::first_line(body)),
            )
    }

    fn attachment_part(
        &self,
        key: &str,
        message: &Message,
        attachment: &Attachment,
        // Ohne Bildunterschrift steht die Zeit auf dem Bild.
        time_on_picture: bool,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        if matches!(
            attachment.kind,
            AttachmentKind::Image | AttachmentKind::Video
        ) {
            let time = time_on_picture.then(|| {
                div()
                    .absolute()
                    .right_2()
                    .bottom_2()
                    .h(px(20.))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(px(10.))
                    .bg(rgba(0x0C0E12C7))
                    .child(message_meta(message, white(), c).text_color(white()))
            });
            // Videos lassen sich nicht abspielen, nur speichern.
            let enlarge = (attachment.kind == AttachmentKind::Image).then(|| {
                let (key, name) = (key.to_owned(), attachment.filename.clone());
                div()
                    .id(SharedString::from(format!("enlarge-{key}")))
                    .role(Role::Button)
                    .aria_label("Bild groß anzeigen")
                    .tab_index(0)
                    .absolute()
                    .inset_0()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_lightbox(key.clone(), name.clone(), window, cx);
                    }))
            });
            return self
                .render_picture(key, attachment, c)
                .relative()
                .children(time)
                .children(enlarge);
        }
        let meta = own_or(message.is_own, c.meta_out, c.muted);
        // Steht Text darunter, trägt er schon Zeit und Zustand.
        let bare = is_only_file_name(&message.body, attachment);
        self.render_file(key, attachment, message.is_own, c, cx, |details| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .type_scale(TEXT_CAPTION)
                .text_color(meta)
                .child(if bare {
                    format!("{details} ·")
                } else {
                    details
                })
                .children(bare.then(|| message_meta(message, meta, c)))
        })
    }

    fn reactions(
        &self,
        item: &TimelineItem,
        message: &Message,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        // Der Rand trennt die Reaktion von der Bubble; auf Bildern in Grundfarbe.
        let rim = self.backdrop_color(cx);
        let fill = own_or(message.is_own, c.out, c.incoming);
        div().mt(px(-6.)).mx_2().flex().flex_wrap().children(
            message
                .reactions
                .iter()
                .enumerate()
                .map(|(index, reaction)| {
                    let (key, emoji) = (item.key.clone(), reaction.key.clone());
                    div()
                        .id(SharedString::from(format!("reaction-{}-{index}", item.key)))
                        .role(Role::Button)
                        .aria_label(format!("Reaktion {}, {}", reaction.key, reaction.count))
                        .p_0p5()
                        .rounded(px(14.))
                        .bg(rim)
                        .cursor_pointer()
                        .child(
                            div()
                                .h(px(24.))
                                .px(px(9.))
                                .flex()
                                .items_center()
                                .gap_1()
                                .rounded(px(12.))
                                .type_scale(TEXT_SMALL)
                                .font_weight(FontWeight::SEMIBOLD)
                                .map(|chip| {
                                    if reaction.mine {
                                        chip.bg(c.primary).text_color(c.on_primary)
                                    } else {
                                        chip.bg(fill)
                                    }
                                })
                                .child(reaction.key.clone())
                                .child(reaction.count.to_string()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_reaction(key.clone(), emoji.clone(), cx);
                        }))
                }),
        )
    }

    /// Werkzeuge neben der Bubble, sichtbar beim Überfahren der Zeile.
    fn message_tools(
        &self,
        item: &TimelineItem,
        message: &Message,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        // Während des Sendens lässt sich nichts tun.
        if message.send_state == SendState::Pending || self.picking.is_some() {
            return None;
        }
        // Eine gescheiterte Nachricht hat keine Ereignis-ID, nur verwerfen geht.
        let sent = message.send_state == SendState::Sent;
        let c = colors(cx);
        // Schmale Fenster und Bilder: eine Fläche hält die Symbole lesbar.
        let plate = self.has_image_backdrop();
        let tool = |name: &str, symbol, label: &'static str, cx: &App| {
            icon_button(
                SharedString::from(format!("{name}-{}", item.key)),
                symbol,
                px(32.),
                label,
                cx,
            )
        };
        let react_key = item.key.clone();
        let reply = ReplyTarget {
            key: item.key.clone(),
            sender_name: message.sender_name.clone(),
            body: message.body.clone(),
            is_own: message.is_own,
        };
        let mut tools = Vec::new();
        if sent {
            tools.push(
                tool("react", Glyph::React, "Reagieren", cx).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.picking = Some(react_key.clone());
                        this.focus_view(window, cx);
                    },
                )),
            );
            tools.push(tool("reply", Glyph::Reply, "Antworten", cx).on_click(
                cx.listener(move |this, _, window, cx| this.start_reply(reply.clone(), window, cx)),
            ));
        }
        if sent && message.editable {
            let (key, body) = (item.key.clone(), message.body.clone());
            tools.push(
                tool("edit", Glyph::Edit, "Bearbeiten", cx).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.start_edit(key.clone(), body.clone(), window, cx);
                    },
                )),
            );
        }
        if let Some(attachment) = message.attachment.as_ref().filter(|a| {
            // Dateien tragen den Knopf in der Bubble.
            sent && matches!(a.kind, AttachmentKind::Image | AttachmentKind::Video)
        }) {
            let (key, name) = (item.key.clone(), attachment.filename.clone());
            tools.push(
                tool("save", Glyph::Download, "Speichern unter…", cx).on_click(
                    cx.listener(move |this, _, _, cx| this.save_attachment(key.clone(), &name, cx)),
                ),
            );
        }
        let delete_others = self
            .open
            .active_timeline()
            .is_some_and(|timeline| timeline.delete_others);
        if message.is_own || delete_others {
            let key = item.key.clone();
            let sender_name = (!message.is_own).then(|| message.sender_name.clone());
            let label = if sent { "Löschen" } else { "Verwerfen" };
            tools.push(
                tool("delete", Glyph::Trash, label, cx).on_click(cx.listener(
                    move |this, _, window, cx| {
                        let Some(room_id) = this.open.active().map(str::to_owned) else {
                            return;
                        };
                        this.confirm_delete = Some(DeleteTarget {
                            room_id,
                            key: key.clone(),
                            sender_name: sender_name.clone(),
                            unsent: !sent,
                        });
                        this.focus_view(window, cx);
                        this.delete_reason.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                            if sent {
                                input.focus(window, cx);
                            }
                        });
                    },
                )),
            );
        }
        // Der Innenabstand schließt an die Bubble an, sonst flackert die Leiste.
        Some(
            div()
                .absolute()
                .top(px(2.))
                .map(|bar| {
                    if message.is_own {
                        bar.right(relative(1.))
                    } else {
                        bar.left(relative(1.))
                    }
                })
                .px(px(6.))
                .invisible()
                .group_hover("message", |bar| bar.visible())
                .child(
                    div()
                        .flex()
                        .rounded(px(16.))
                        .when(plate, |bar| bar.bg(c.chat))
                        .children(tools),
                ),
        )
    }

    /// Rückfrage vor dem Löschen: rückgängig machen lässt es sich nicht.
    pub(crate) fn delete_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let target = self.confirm_delete.as_ref()?;
        let (title, text, action) = if target.unsent {
            (
                "Nachricht verwerfen?",
                "Sie wurde nicht gesendet und geht verloren.".to_owned(),
                "Verwerfen",
            )
        } else {
            let which = match &target.sender_name {
                Some(name) => format!("Die Nachricht von {name}"),
                None => "Die Nachricht".to_owned(),
            };
            (
                "Nachricht löschen?",
                format!(
                    "{which} verschwindet für alle im Raum. Das lässt sich nicht rückgängig machen."
                ),
                "Löschen",
            )
        };
        let reason = (!target.unsent).then(|| {
            form_field(
                "Grund (optional)",
                &self.delete_reason,
                false,
                false,
                false,
                window,
                cx,
            )
        });
        Some(dialog_card(title, text, cx).children(reason).child(
            dialog_actions(
                [
                    pill("delete-confirm", action, Look::Danger, DIALOG_BUTTON, cx).on_click(
                        cx.listener(|this, _, window, cx| this.delete_message(window, cx)),
                    ),
                    pill("delete-cancel", "Abbrechen", Look::Quiet, DIALOG_BUTTON, cx).on_click(
                        cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx)),
                    ),
                ],
            ),
        ))
    }

    fn reaction_picker(
        &self,
        item: &TimelineItem,
        own: bool,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<Deferred> {
        if self.picking.as_deref() != Some(item.key.as_str()) {
            return None;
        }
        let card = div()
            .p_1()
            .flex()
            .rounded(px(24.))
            .bg(c.panel)
            .border_1()
            .border_color(c.line)
            .shadow(c.pop())
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.picking = None;
                cx.notify();
            }))
            .children(QUICK_REACTIONS.iter().enumerate().map(|(index, emoji)| {
                let key = item.key.clone();
                let hover = c.hover;
                div()
                    .id(("emoji", index))
                    .role(Role::Button)
                    .aria_label(format!("Mit {emoji} reagieren"))
                    .size(px(38.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .font_weight(EMOJI_WEIGHT)
                    .text_size(px(20.))
                    .cursor_pointer()
                    .hover(move |button| button.bg(hover))
                    .child(*emoji)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_reaction(key.clone(), (*emoji).to_owned(), cx);
                    }))
            }));
        // Bleibt auch bei der obersten Nachricht ganz im Fenster.
        let corner = if own {
            Anchor::BottomRight
        } else {
            Anchor::BottomLeft
        };
        Some(deferred(
            div()
                .absolute()
                .top_0()
                .map(|spot| if own { spot.right_0() } else { spot.left_0() })
                .child(
                    anchored()
                        .anchor(corner)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                ),
        ))
    }
}

/// Ein Klick auf Bild oder Name zeigt die Person.
fn person_link(
    id: SharedString,
    message: &Message,
    child: Div,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let user_id = message.sender_id.clone();
    let name = message.sender_name.clone();
    let avatar = message.sender_avatar.clone();
    div()
        .id(id)
        .max_w_full()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, window, cx| {
            this.show_person(user_id.clone(), name.clone(), avatar.clone(), window, cx);
        }))
        .child(child)
}

fn own_or(own: bool, mine: Hsla, theirs: Hsla) -> Hsla {
    if own { mine } else { theirs }
}

/// Zeit, „bearbeitet“ und Sendezustand.
fn message_meta(message: &Message, color: Hsla, c: &Colors) -> Div {
    let failed = message.send_state == SendState::Failed;
    let prefix = if failed {
        "Nicht gesendet · "
    } else if message.edited {
        "bearbeitet · "
    } else {
        ""
    };
    let state = message.is_own.then_some(match message.send_state {
        SendState::Sent => Glyph::Check,
        SendState::Pending => Glyph::Clock,
        SendState::Failed => Glyph::Warn,
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_1()
        .type_scale(TEXT_CAPTION)
        .whitespace_nowrap()
        .text_color(if failed { c.danger } else { color })
        .child(format!("{prefix}{}", format::time(message.timestamp_ms)))
        .children(state.map(|state| glyph(state, px(14.))))
}

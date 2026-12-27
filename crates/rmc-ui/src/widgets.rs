//! Gemeinsame Bausteine der Ansichten.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::*;

use crate::{
    format,
    theme::{TEXT_BODY, TEXT_CAPTION, TEXT_SMALL, TEXT_TITLE, tone},
};

/// Personen sind rund, Räume und Spaces abgerundete Quadrate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Person,
    Room,
}

impl Shape {
    pub fn of_room(is_direct: bool) -> Self {
        if is_direct { Self::Person } else { Self::Room }
    }
}

pub(crate) fn avatar(id: &str, name: &str, size: Pixels, shape: Shape, cx: &App) -> Div {
    let tone = tone(id, cx);
    div()
        .flex_none()
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .rounded(match shape {
            Shape::Person => size,
            Shape::Room => size * 0.28,
        })
        .bg(tone.fill)
        .text_color(tone.ink)
        .text_size(size * 0.44)
        .line_height(size)
        .font_weight(FontWeight::SEMIBOLD)
        .child(format::initial(name))
}

/// Symbol auf getönter Fläche, etwa für leere Ansichten.
pub(crate) fn emblem(icon: IconName, size: Pixels, cx: &App) -> Div {
    div()
        .flex_none()
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .rounded(size * 0.28)
        .bg(cx.theme().primary.opacity(0.14))
        .text_color(cx.theme().primary)
        .child(Icon::new(icon).with_size(size * 0.5))
}

/// Quadratische Schaltfläche nur mit Symbol; der Tooltip ist zugleich ihr Name.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    tooltip: impl Into<SharedString>,
) -> Button {
    Button::new(id).ghost().icon(icon).tooltip(tooltip)
}

/// Ungelesen-Zähler; Erwähnungen heben sich farblich ab.
pub(crate) fn unread_badge(unread: u64, mentions: u64, cx: &App) -> Option<Div> {
    if unread == 0 {
        return None;
    }
    let theme = cx.theme();
    let (fill, ink) = if mentions > 0 {
        (theme.primary, theme.primary_foreground)
    } else {
        (theme.switch, theme.foreground)
    };
    let count = if unread > 99 {
        "99+".to_owned()
    } else {
        unread.to_string()
    };
    Some(
        div()
            .flex_none()
            .h(px(18.))
            .min_w(px(18.))
            .px(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(fill)
            .text_color(ink)
            .text_size(px(11.))
            .line_height(px(18.))
            .font_weight(FontWeight::BOLD)
            .child(count),
    )
}

/// Zentrierter Hinweis mit Symbol, Überschrift und Erklärung.
pub(crate) fn placeholder(
    icon: IconName,
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .px_6()
        .child(emblem(icon, px(56.), cx))
        .child(
            div()
                .mt_4()
                .text_size(TEXT_TITLE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_center()
                .child(title.into()),
        )
        .child(
            div()
                .mt_1()
                .max_w(px(340.))
                .text_size(TEXT_SMALL)
                .line_height(px(20.))
                .text_center()
                .text_color(cx.theme().muted_foreground)
                .child(text.into()),
        )
}

/// Kleine Überschrift über einer Gruppe.
pub(crate) fn group_label(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(TEXT_CAPTION)
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Inhalt eines Dialogs, noch ohne Schaltflächen.
pub(crate) fn dialog_card(width: Pixels, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .w(width)
        .max_w_full()
        .max_h_full()
        .flex()
        .flex_col()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .text_size(TEXT_BODY)
        .shadow_xl()
}

/// Kopf eines Dialogs: Symbol, Überschrift und Erklärung.
pub(crate) fn dialog_heading(
    icon: IconName,
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(emblem(icon, px(44.), cx).mb_2())
        .child(
            div()
                .text_size(TEXT_TITLE)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(TEXT_SMALL)
                .line_height(px(20.))
                .text_color(cx.theme().muted_foreground)
                .child(text.into()),
        )
}

/// Schaltflächenzeile am Ende eines Dialogs, rechtsbündig.
pub(crate) fn dialog_actions() -> Div {
    div().flex().flex_wrap().justify_end().gap_2().pt_2()
}

/// Abdunkelnde Fläche über der ganzen App.
pub(crate) fn overlay(card: impl IntoElement, cx: &App) -> Div {
    div()
        .absolute()
        .inset_0()
        // Klicks dürfen nicht zur Ansicht darunter durchgehen.
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(cx.theme().overlay)
        .child(card)
}

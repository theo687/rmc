//! Gemeinsame Bausteine der Ansichten.

use gpui_kit::component::{
    Icon, Sizable as _,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::{
    format,
    theme::{
        Glyph, PANEL_GAP, RADIUS, RADIUS_LARGE, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL, TEXT_TITLE,
        TypeScale as _, colors, tone,
    },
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

    pub fn radius(self, size: Pixels) -> Pixels {
        match self {
            Self::Person => size * 0.5,
            Self::Room => size * 0.3,
        }
    }
}

pub(crate) fn glyph(glyph: Glyph, size: Pixels) -> Icon {
    Icon::empty().path(glyph.path()).with_size(size)
}

pub(crate) fn avatar(id: &str, name: &str, size: Pixels, shape: Shape, cx: &App) -> Div {
    let tone = tone(id, cx);
    div()
        .flex_none()
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .rounded(shape.radius(size))
        .bg(tone.fill)
        .text_color(tone.ink)
        .text_size(size * 0.39)
        .line_height(size)
        .font_weight(FontWeight::SEMIBOLD)
        .child(format::initial(name))
}

/// Rolle eines Knopfs. Farbig ist nur, was endgültig ist.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    /// Hauptaktion.
    Primary,
    /// Zweite Wahl, mit Rahmen.
    Edge,
    /// Ohne Fläche.
    Quiet,
    /// Endgültig, als Hauptaktion.
    Danger,
    /// Endgültig, ohne Fläche.
    Warn,
}

/// Knopf in Pillenform.
pub(crate) fn pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    look: Look,
    height: Pixels,
    cx: &App,
) -> Button {
    let c = colors(cx);
    let clear = transparent_black();
    let (fill, ink, hover, active) = match look {
        Look::Primary => (c.primary, c.on_primary, c.primary_hover, c.primary_hover),
        Look::Danger => (c.danger, c.panel, c.danger, c.danger),
        Look::Warn => (clear, c.danger, c.hover, c.active),
        Look::Edge | Look::Quiet => (clear, c.text, c.hover, c.active),
    };
    let label = label.into();
    let small = height < px(40.);
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(fill)
                .foreground(ink)
                .hover(hover)
                .active(active),
        )
        .rounded(height * 0.5)
        .h(height)
        .px(if small { px(16.) } else { px(20.) })
        .bg(fill)
        .when(look == Look::Edge, |button| {
            button.border_1().border_color(c.edge)
        })
        .accessibility_label(label.clone())
        .child(
            div()
                .type_scale(if small { TEXT_SMALL } else { TEXT_BODY })
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(label),
        )
}

/// Knopf nur mit Symbol; der Tooltip ist zugleich sein Name.
/// 44 px sind abgerundete Quadrate, kleinere Knöpfe sind rund.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    symbol: Glyph,
    size: Pixels,
    tooltip: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let c = colors(cx);
    let symbol_size = if size < px(40.) { px(18.) } else { px(20.) };
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(c.muted)
                .hover(c.hover)
                .active(c.active),
        )
        .rounded(if size >= px(44.) { RADIUS } else { size * 0.5 })
        .size(size)
        .p_0()
        .tooltip(tooltip)
        .child(glyph(symbol, symbol_size))
}

/// Filter und Bereichswahl: die gewählte Pille ist hinterlegt.
pub(crate) fn choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &App,
) -> Button {
    let c = colors(cx);
    let (fill, ink) = if selected {
        (c.active, c.text)
    } else {
        (transparent_black(), c.muted)
    };
    let label = label.into();
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(ink)
                .hover(if selected { c.active } else { c.hover })
                .active(c.active),
        )
        .toggled(selected)
        .rounded(px(16.))
        .h(px(32.))
        .px_3()
        .bg(fill)
        .accessibility_label(label.clone())
        .child(
            div()
                .type_scale(TEXT_SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(label),
        )
}

/// Ungelesen-Zähler.
pub(crate) fn unread_badge(unread: u64, cx: &App) -> Option<Div> {
    if unread == 0 {
        return None;
    }
    let c = colors(cx);
    let count = if unread > 99 {
        "99+".to_owned()
    } else {
        unread.to_string()
    };
    Some(
        div()
            .flex_none()
            .h(px(20.))
            .min_w(px(20.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(c.signal)
            .text_color(c.on_signal)
            .text_size(TEXT_CAPTION.0)
            .line_height(px(20.))
            .font_weight(FontWeight::BOLD)
            .child(count),
    )
}

/// Punkt für Neues an der Ecke eines Avatars.
pub(crate) fn corner_dot(cx: &App) -> Div {
    let c = colors(cx);
    div()
        .absolute()
        .top(px(-3.))
        .right(px(-3.))
        .p_0p5()
        .rounded_full()
        .bg(c.chat)
        .child(div().size(px(8.)).rounded_full().bg(c.signal))
}

/// Zentrierter Hinweis für leere Ansichten.
pub(crate) fn placeholder(
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    cx: &App,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p_6()
        .text_center()
        .child(
            div()
                .type_scale(crate::theme::TEXT_HEAD)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(320.))
                .text_color(colors(cx).muted)
                .child(text.into()),
        )
}

/// Feine Linie unter einer Kopfzeile. Sie endet vor dem Rand, damit an der
/// Rundung des Bereichs keine harte Ecke entsteht.
pub(crate) fn hairline(cx: &App) -> Div {
    div().flex_none().h(px(1.)).mx_5().bg(colors(cx).line)
}

/// Fläche eines Bereichs mit feinem Rahmen.
pub(crate) fn panel(cx: &App) -> Div {
    let c = colors(cx);
    div()
        .size_full()
        .overflow_hidden()
        .rounded(RADIUS_LARGE)
        .border_1()
        .border_color(c.line)
        .bg(c.chat)
}

/// GPUI schneidet nur rechteckig ab. Dieser Ring in der Grundfarbe verdeckt,
/// was an den Ecken eines Bereichs über die Rundung hinausragt.
pub(crate) fn panel_corners(cx: &App) -> Div {
    div()
        .absolute()
        .top(-PANEL_GAP)
        .bottom(-PANEL_GAP)
        .left(-PANEL_GAP)
        .right(-PANEL_GAP)
        .rounded(RADIUS_LARGE + PANEL_GAP)
        .border(PANEL_GAP)
        .border_color(colors(cx).chat)
}

/// Weicher Verlauf an der Kante eines Scrollbereichs.
/// `up`: oben deckend, nach unten durchsichtig.
pub(crate) fn edge_fade(color: Hsla, height: Pixels, up: bool) -> Div {
    let (first, last) = if up {
        (color, color.opacity(0.))
    } else {
        (color.opacity(0.), color)
    };
    div()
        .absolute()
        .left_0()
        .right_0()
        .h(height)
        .map(|fade| if up { fade.top_0() } else { fade.bottom_0() })
        .bg(linear_gradient(
            180.,
            linear_color_stop(first, 0.),
            linear_color_stop(last, 1.),
        ))
}

/// Dialog mit Überschrift und Erklärung; Inhalt und Knöpfe folgen als Kinder.
pub(crate) fn dialog_card(
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let c = colors(cx);
    div()
        .w(px(420.))
        .max_w_full()
        .p_6()
        .flex()
        .flex_col()
        .gap_5()
        .rounded(RADIUS_LARGE)
        .bg(c.panel)
        .shadow(c.pop())
        .child(
            div()
                .child(
                    div()
                        .mb_1p5()
                        .type_scale(TEXT_TITLE)
                        .font_weight(FontWeight::BOLD)
                        .child(title.into()),
                )
                .child(div().text_color(c.muted).child(text.into())),
        )
}

/// Knöpfe eines Dialogs, untereinander in voller Breite.
pub(crate) fn dialog_actions(actions: impl IntoIterator<Item = Button>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .children(actions.into_iter().map(Styled::w_full))
}

/// Höhe der Knöpfe in Dialogen.
pub(crate) const DIALOG_BUTTON: Pixels = px(44.);

/// Abdunkelnde Fläche über der ganzen App; bei niedrigen Fenstern scrollt sie.
pub(crate) fn overlay(card: impl IntoElement, cx: &App) -> Stateful<Div> {
    div()
        .id("dialog")
        .absolute()
        .inset_0()
        // Klicks dürfen nicht zur Ansicht darunter durchgehen.
        .occlude()
        .overflow_y_scroll()
        .bg(colors(cx).scrim)
        .child(
            div()
                .min_h_full()
                .flex()
                .items_center()
                .justify_center()
                .p_5()
                .child(card),
        )
}

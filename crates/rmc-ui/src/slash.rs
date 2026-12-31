//! Auswahl der `/`-Befehle über dem Eingabefeld.

use gpui_kit::component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, Position};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{SlashCommand, slash_suggestions};

use crate::{
    app::AppView,
    theme::{RADIUS, TEXT_SMALL, TypeScale as _, colors},
    timeline::CONTENT_WIDTH,
};

/// Höhe, ab der die Liste scrollt.
const MAX_HEIGHT: Pixels = px(264.);

#[derive(Default)]
pub(crate) struct SlashMenu {
    /// Eingabe, zu der Auswahl und Ausblenden gehören.
    text: String,
    selected: usize,
    /// Mit Esc geschlossen, bis sich die Eingabe ändert.
    dismissed: bool,
    scroll: ScrollHandle,
}

impl SlashMenu {
    /// Merkt sich die Eingabe. `true`, wenn sich die Auswahl ändern kann.
    pub fn typed(&mut self, value: &str) -> bool {
        if self.text == value {
            return false;
        }
        let relevant = self.text.starts_with('/') || value.starts_with('/');
        value.clone_into(&mut self.text);
        self.selected = 0;
        self.dismissed = false;
        self.scroll.scroll_to_item(0);
        relevant
    }
}

impl AppView {
    /// Die angebotenen Befehle. Beim Bearbeiten gelten keine.
    fn slash_matches(&self) -> Vec<&'static SlashCommand> {
        if self.slash.dismissed || self.editing.is_some() {
            return Vec::new();
        }
        slash_suggestions(&self.slash.text)
    }

    /// Solange noch der Name getippt wird, lässt sich aus der Liste wählen.
    fn slash_choosing(&self) -> bool {
        !self.slash.text.contains(char::is_whitespace) && !self.slash_matches().is_empty()
    }

    fn slash_move(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.slash_matches().len() as isize;
        if count > 0 {
            self.slash.selected = (self.slash.selected as isize + step).rem_euclid(count) as usize;
            self.slash.scroll.scroll_to_item(self.slash.selected);
            cx.notify();
        }
    }

    /// Schreibt den Befehl ins Eingabefeld, den Cursor dahinter.
    fn slash_complete(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = format!("/{name} ");
        let end = text.len() as u32;
        self.composer.update(cx, |composer, cx| {
            composer.set_value(text, window, cx);
            composer.set_cursor_position(Position::new(0, end), window, cx);
        });
        cx.notify();
    }

    /// Fängt die Tasten der Auswahl ab, bevor das Eingabefeld sie bekommt.
    pub(crate) fn slash_keys(&self, field: Div, cx: &mut Context<Self>) -> Div {
        div()
            .w_full()
            .max_w(CONTENT_WIDTH - px(40.))
            .relative()
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if this.slash_choosing() {
                    this.slash_move(1, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.slash_choosing() {
                    this.slash_move(-1, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.slash_choosing()
                    && let Some(command) = this.slash_matches().get(this.slash.selected)
                {
                    this.slash_complete(command.name, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, action: &Enter, window, cx| {
                if action.shift || !this.slash_choosing() {
                    return;
                }
                let Some(command) = this.slash_matches().get(this.slash.selected).copied() else {
                    return;
                };
                // Ausgeschrieben und ohne Pflichtangaben: Enter sendet gleich.
                if !command.needs_args && this.slash.text == format!("/{}", command.name) {
                    return;
                }
                this.slash_complete(command.name, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                if !this.slash_matches().is_empty() {
                    this.slash.dismissed = true;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(field)
    }

    pub(crate) fn slash_popup(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let commands = self.slash_matches();
        if commands.is_empty() {
            return None;
        }
        let c = colors(cx);
        let choosing = self.slash_choosing();
        let rows: Vec<_> = commands
            .into_iter()
            .enumerate()
            .map(|(ix, command)| {
                let name = command.name;
                div()
                    .id(name)
                    .flex_none()
                    .px_3()
                    .py(px(5.))
                    .rounded(px(8.))
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("/{name}")),
                    )
                    .child(div().flex_none().text_color(c.muted).child(command.args))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .text_color(c.muted)
                            .child(command.help),
                    )
                    .when(choosing, |row| {
                        row.role(Role::Button)
                            .cursor_pointer()
                            .when(ix == self.slash.selected, |row| row.bg(c.hover))
                            .hover(move |row| row.bg(c.hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.slash_complete(name, window, cx);
                                this.composer
                                    .update(cx, |composer, cx| composer.focus(window, cx));
                            }))
                    })
            })
            .collect();
        Some(deferred(
            div()
                .absolute()
                .bottom_full()
                .mb_1()
                .left_0()
                .right_0()
                .p_1()
                .rounded(RADIUS)
                .bg(c.panel)
                .border_1()
                .border_color(c.line)
                .shadow(c.pop())
                .occlude()
                .type_scale(TEXT_SMALL)
                .child(
                    div()
                        .id("slash-commands")
                        .max_h(MAX_HEIGHT)
                        .overflow_y_scroll()
                        .track_scroll(&self.slash.scroll)
                        .flex()
                        .flex_col()
                        .children(rows),
                ),
        ))
    }
}

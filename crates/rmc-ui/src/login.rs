//! Anmeldemaske.

use gpui_kit::component::{
    Disableable as _, Sizable as _,
    input::{Input, InputState},
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, SessionState};

use crate::{
    app::AppView,
    theme::{Colors, Glyph, RADIUS, TEXT_BODY, TEXT_DISPLAY, TEXT_SMALL, TypeScale as _, colors},
    widgets::{Look, pill},
};

/// Zeichen der App: zwei versetzte Sprechblasen, je Farbe eine Ebene.
fn logo(c: &Colors) -> Div {
    let layer = |part: Glyph, color: Hsla| {
        svg()
            .absolute()
            .top_0()
            .left_0()
            .w(px(56.))
            .h(px(42.))
            .path(part.path())
            .text_color(color)
    };
    div()
        .relative()
        .w(px(56.))
        .h(px(42.))
        .child(layer(Glyph::LogoBack, c.text))
        .child(layer(Glyph::LogoEdge, c.chat))
        .child(layer(Glyph::LogoFront, c.signal))
}

/// Beschriftetes Eingabefeld, auch in Dialogen.
pub(crate) fn form_field(
    label: &'static str,
    state: &Entity<InputState>,
    masked: bool,
    disabled: bool,
    invalid: bool,
    window: &Window,
    cx: &App,
) -> Div {
    let c = colors(cx);
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .type_scale(TEXT_SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .child(label),
        )
        .child(
            div()
                .h(px(46.))
                .flex()
                .items_center()
                .rounded(RADIUS)
                .border_1()
                .border_color(if invalid { c.danger } else { c.edge })
                .bg(c.panel)
                .when(focused, |field| field.shadow(c.focus_ring()))
                .child(
                    Input::new(state)
                        .large()
                        .appearance(false)
                        .px(px(14.))
                        .text_size(TEXT_BODY.0)
                        .when(masked, Input::mask_toggle)
                        .disabled(disabled),
                ),
        )
}

impl AppView {
    pub(crate) fn render_login(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.session == SessionState::LoggingIn;
        let c = colors(cx);
        let missing =
            |state: &Entity<InputState>| self.login_incomplete && state.read(cx).value().is_empty();
        let error = self.error.clone().map(|message| {
            // Fehlertexte des Kerns können lang sein.
            div()
                .id("login-error")
                .max_h(px(100.))
                .overflow_y_scroll()
                .type_scale(TEXT_SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.danger)
                .child(message)
        });
        let submit = pill(
            "login",
            if busy {
                "Anmeldung läuft…"
            } else {
                "Anmelden"
            },
            Look::Primary,
            px(44.),
            cx,
        )
        .w_full();
        let submit = if busy {
            submit.bg(c.active).text_color(c.muted).disabled(true)
        } else {
            submit.on_click(cx.listener(|this, _, window, cx| this.login(window, cx)))
        };
        let form = div()
            .w(px(320.))
            .flex()
            .flex_col()
            .gap_4()
            .child(logo(&c))
            .child(
                div()
                    .mt_1()
                    .mb_2()
                    .child(
                        div()
                            .type_scale(TEXT_DISPLAY)
                            .font_weight(FontWeight::BOLD)
                            .child("Anmelden"),
                    )
                    .child(
                        div()
                            .mt_0p5()
                            .text_color(c.muted)
                            .child("Mit dem Konto auf deinem Matrix-Server"),
                    ),
            )
            .child(form_field(
                "Server",
                &self.homeserver,
                false,
                busy,
                missing(&self.homeserver),
                window,
                cx,
            ))
            .child(form_field(
                "Benutzername",
                &self.username,
                false,
                busy,
                missing(&self.username),
                window,
                cx,
            ))
            .child(form_field(
                "Passwort",
                &self.password,
                true,
                busy,
                missing(&self.password),
                window,
                cx,
            ))
            .children(error)
            .child(
                div()
                    .mt_2()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(submit)
                    // Etwa wenn der Server beim Start nicht erreichbar war.
                    .child(
                        pill(
                            "restore",
                            "Gespeicherte Sitzung laden",
                            Look::Quiet,
                            px(44.),
                            cx,
                        )
                        .w_full()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.error = None;
                            this.login_incomplete = false;
                            (this.send)(Command::RestoreSession);
                            cx.notify();
                        })),
                    ),
            );
        // Bei niedrigen Fenstern muss die Maske scrollen können.
        div().id("login").size_full().overflow_y_scroll().child(
            div()
                .min_h_full()
                .flex()
                .items_center()
                .justify_center()
                .px_5()
                .py_6()
                .child(form),
        )
    }
}

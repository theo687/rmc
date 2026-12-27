//! Anmeldemaske.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::*;
use rmc_core::{Command, SessionState};

use crate::{
    app::AppView,
    theme::{TEXT_DISPLAY, TEXT_LABEL, TEXT_SMALL},
    widgets::emblem,
};

/// Beschriftetes Eingabefeld mit Symbol.
fn field(label: &'static str, icon: IconName, input: Input, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_size(TEXT_SMALL)
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .child(
            input
                .large()
                .text_size(TEXT_LABEL)
                .bg(cx.theme().background)
                .prefix(
                    Icon::new(icon)
                        .with_size(px(16.))
                        .text_color(cx.theme().muted_foreground),
                ),
        )
}

impl AppView {
    pub(crate) fn render_login(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.session == SessionState::LoggingIn;
        let theme = cx.theme();
        let error = self.error.clone().map(|message| {
            div()
                .flex()
                .items_start()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(theme.radius)
                .bg(theme.danger.opacity(0.12))
                .text_size(TEXT_SMALL)
                .line_height(px(20.))
                .child(
                    Icon::new(IconName::CircleAlert)
                        .with_size(px(16.))
                        .text_color(theme.danger)
                        .mt(px(2.)),
                )
                // Fehlertexte des Kerns können lang sein.
                .child(
                    div()
                        .id("login-error")
                        .flex_1()
                        .min_w_0()
                        .max_h(px(100.))
                        .overflow_y_scroll()
                        .child(message),
                )
        });
        let card = div()
            .w(px(400.))
            .flex()
            .flex_col()
            .gap_4()
            .p_8()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .child(
                div()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(emblem(IconName::MessagesSquare, px(52.), cx))
                    .child(
                        div()
                            .mt_4()
                            .text_size(TEXT_DISPLAY)
                            .line_height(px(30.))
                            .font_weight(FontWeight::BOLD)
                            .child("Anmelden"),
                    )
                    .child(
                        div()
                            .mt_1()
                            .text_size(TEXT_LABEL)
                            .text_color(theme.muted_foreground)
                            .child("Mit deinem Matrix-Konto"),
                    ),
            )
            .children(error)
            .child(field(
                "Server",
                IconName::Server,
                Input::new(&self.homeserver).disabled(busy),
                cx,
            ))
            .child(field(
                "Benutzername",
                IconName::User,
                Input::new(&self.username).disabled(busy),
                cx,
            ))
            .child(field(
                "Passwort",
                IconName::Lock,
                Input::new(&self.password).mask_toggle().disabled(busy),
                cx,
            ))
            .child(
                Button::new("login")
                    .primary()
                    .large()
                    .h(px(44.))
                    .mt_2()
                    .label(if busy {
                        "Anmeldung läuft…"
                    } else {
                        "Anmelden"
                    })
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.login(window, cx))),
            )
            // Etwa wenn der Server beim Start nicht erreichbar war.
            .child(
                Button::new("restore")
                    .ghost()
                    .label("Gespeicherte Sitzung laden")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.error = None;
                        (this.send)(Command::RestoreSession);
                        cx.notify();
                    })),
            );
        // Bei niedrigen Fenstern muss die Maske scrollen können.
        div()
            .id("login")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.sidebar)
            .child(
                div()
                    .min_h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .child(card),
            )
    }
}

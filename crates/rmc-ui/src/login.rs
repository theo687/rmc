//! Anmeldemaske.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::*;
use rmc_core::{Command, SessionState};

use crate::app::AppView;

impl AppView {
    pub(crate) fn render_login(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.session == SessionState::LoggingIn;
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(360.))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_6()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Anmelden"),
                    )
                    .child(Input::new(&self.homeserver))
                    .child(Input::new(&self.username))
                    .child(Input::new(&self.password))
                    .child(
                        Button::new("login")
                            .primary()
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
                    ),
            )
    }
}

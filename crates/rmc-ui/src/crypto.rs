//! Geräteverifizierung und Schlüssel-Backup.

use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, RecoveryState, VerificationState};

use crate::app::AppView;

#[derive(Default)]
pub(crate) struct CryptoState {
    pub device_verified: bool,
    pub recovery: Option<RecoveryState>,
    pub verification: Option<VerificationState>,
    /// Wird nur angezeigt, bis der Nutzer das Speichern bestätigt.
    pub recovery_key: Option<String>,
    pub entering_key: bool,
    pub banner_dismissed: bool,
}

impl AppView {
    fn command_button(
        &self,
        id: &'static str,
        label: &'static str,
        command: Command,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .small()
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                (this.send)(command.clone());
                cx.notify();
            }))
    }

    /// Hinweisleiste, solange Verifizierung oder Backup fehlen.
    pub(crate) fn crypto_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let crypto = &self.crypto;
        let recovery = crypto.recovery?;
        let unverified = !crypto.device_verified && recovery != RecoveryState::Disabled;
        let no_backup = recovery == RecoveryState::Disabled;
        let incomplete = recovery == RecoveryState::Incomplete;
        if crypto.banner_dismissed || !(unverified || no_backup || incomplete) {
            return None;
        }

        let bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().accent);
        let bar = if no_backup {
            bar.child(div().flex_1().child(
                "Ohne Schlüssel-Backup gehen verschlüsselte Nachrichten beim Abmelden verloren.",
            ))
            .child(self.command_button(
                "enable-backup",
                "Backup einrichten",
                Command::EnableRecovery,
                cx,
            ))
        } else if crypto.entering_key {
            bar.child(
                div()
                    .flex_1()
                    .child(Input::new(&self.recovery_input).small()),
            )
            .child(
                Button::new("recover")
                    .small()
                    .primary()
                    .label("Wiederherstellen")
                    .on_click(cx.listener(|this, _, window, cx| this.recover(window, cx))),
            )
        } else {
            bar.child(
                div()
                    .flex_1()
                    .child("Dieses Gerät ist noch nicht verifiziert."),
            )
            .child(self.command_button(
                "verify",
                "Mit anderem Gerät verifizieren",
                Command::RequestVerification,
                cx,
            ))
            .child(
                Button::new("enter-key")
                    .small()
                    .label("Schlüssel eingeben")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.crypto.entering_key = true;
                        cx.notify();
                    })),
            )
        };
        Some(
            bar.child(
                Button::new("dismiss-crypto")
                    .ghost()
                    .small()
                    .icon(IconName::Close)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.crypto.banner_dismissed = true;
                        this.crypto.entering_key = false;
                        cx.notify();
                    })),
            ),
        )
    }

    pub(crate) fn recover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let secret = self.recovery_input.read(cx).value().trim().to_owned();
        if secret.is_empty() {
            return;
        }
        (self.send)(Command::Recover { secret });
        self.recovery_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.crypto.entering_key = false;
        cx.notify();
    }

    /// Überlagerung für laufende Verifizierung oder neuen Wiederherstellungsschlüssel.
    pub(crate) fn crypto_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let card = if let Some(key) = &self.crypto.recovery_key {
            self.recovery_key_card(key.clone(), cx)
        } else {
            self.verification_card(self.crypto.verification.as_ref()?, cx)
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., 0.6))
                // Klicks dürfen nicht zur Ansicht darunter durchgehen.
                .occlude()
                .child(
                    card.w(px(440.))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_6()
                        .rounded_lg()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background),
                ),
        )
    }

    fn recovery_key_card(&self, key: String, cx: &mut Context<Self>) -> Div {
        let copy = key.clone();
        div()
            .child(title("Wiederherstellungsschlüssel"))
            .child("Speichere ihn jetzt, etwa in deinem Passwortmanager. Er wird nur einmal angezeigt.")
            .child(div().font_family("monospace").child(key))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("copy-key")
                            .label("Kopieren")
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            }),
                    )
                    .child(
                        Button::new("key-saved")
                            .primary()
                            .label("Ich habe ihn gespeichert")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.crypto.recovery_key = None;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn verification_card(&self, state: &VerificationState, cx: &mut Context<Self>) -> Div {
        let close = |label: &'static str, cx: &mut Context<Self>| {
            Button::new("close-verification")
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.crypto.verification = None;
                    cx.notify();
                }))
        };
        let card = div().child(title("Geräteverifizierung"));
        match state {
            VerificationState::Requested {
                user_id, incoming, ..
            } => card
                .child(if *incoming {
                    format!("{user_id} bittet um Verifizierung.")
                } else {
                    "Bestätige die Anfrage auf deinem anderen Gerät.".to_owned()
                })
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .when(*incoming, |row| {
                            row.child(
                                self.command_button(
                                    "accept",
                                    "Annehmen",
                                    Command::AcceptVerification,
                                    cx,
                                )
                                .primary(),
                            )
                        })
                        .child(self.command_button(
                            "cancel",
                            "Abbrechen",
                            Command::CancelVerification,
                            cx,
                        )),
                ),
            VerificationState::Emojis(emojis) => card
                .child("Zeigen beide Geräte dieselben Symbole in derselben Reihenfolge?")
                .child(div().flex().flex_wrap().justify_center().gap_3().children(
                    emojis.iter().map(|emoji| {
                        div()
                            .w(px(80.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(div().text_2xl().child(emoji.symbol.clone()))
                            .child(div().text_xs().child(emoji.description.clone()))
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            self.command_button(
                                "match",
                                "Stimmen überein",
                                Command::ConfirmVerification,
                                cx,
                            )
                            .primary(),
                        )
                        .child(self.command_button(
                            "mismatch",
                            "Stimmen nicht überein",
                            Command::CancelVerification,
                            cx,
                        )),
                ),
            VerificationState::Done => card
                .child("Das Gerät ist verifiziert.")
                .child(close("Schließen", cx)),
            VerificationState::Cancelled { reason } => card
                .child(format!("Abgebrochen: {reason}"))
                .child(close("Schließen", cx)),
        }
    }
}

fn title(text: &'static str) -> Div {
    div()
        .text_lg()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}
